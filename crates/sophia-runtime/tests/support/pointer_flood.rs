//! Pointer input at a bar that reads nothing, beside another component. Each
//! has its own connection and client. They share one content registry.
use super::*;
use crate::{ContentPointerMessage as Message, ContentPointerPlace};
use sophia_protocol::shell_r20::{TARGET_POINTER, pointer::*};

const ATTEMPTS: usize = 10_000;
/// Records the bar may have queued behind its journal.
const BAR_RECORDS: usize = 12;
/// One action and its possible cancellation, so one foreign charge refuses it.
const NEIGHBOUR_RECORDS: u32 = 2;

const PLACE: ContentPointerPlace = ContentPointerPlace {
    output: ContentOutputId {
        id: 1,
        generation: 2,
    },
    candidate_generation: 3,
    presentation_epoch: 4,
    interaction_generation: 5,
    allocation: ContentAllocationId {
        id: 6,
        generation: 7,
    },
    target_id: 8,
    target_generation: 9,
    action_id: 10,
};

fn message(attempt: usize) -> Message {
    match attempt % 3 {
        0 => Message::Hover {
            over: Some(PLACE),
            reason: 0,
        },
        1 => Message::Drag {
            press_id: 1,
            x: (attempt % 257) as u32,
            y: 0,
            last: false,
        },
        _ => Message::Steps {
            place: PLACE,
            vertical: 1,
            horizontal: 0,
        },
    }
}

/// A second component admitted to the registry that the bar already uses.
fn neighbour(
    directory: &std::path::Path,
    epochs: &mut crate::ContentEpochRegistry,
) -> ShellComponentTransport {
    let mut state = ShellComponentTransport::bind_for_supervised_uid(
        directory,
        rustix::process::getuid().as_raw(),
    )
    .unwrap();
    let grant = ContentGrant {
        connection_epoch: 2,
        content_grant_epoch: 2,
    };
    let mut limits = ContentLimits::prototype(grant);
    limits.max_control_records = NEIGHBOUR_RECORDS;
    // The bar's reservation leaves 24 MiB of the registry.
    limits.max_staging_bytes = 4 << 20;
    limits.max_resident_bytes = 8 << 20;
    limits.max_retiring_bytes = 8 << 20;
    epochs.admit(limits.clone()).unwrap();
    state.store_grant = grant;
    state.content_grant = Some(grant);
    state.connection_epoch = grant.connection_epoch;
    state.capabilities = SOPHIA_SHELL_CAPABILITY_CONTENT_SURFACE;
    state.content_limits = Some(limits);
    state
}

#[test]
fn a_pointer_flood_at_an_unread_bar_leaves_its_neighbour_every_credit() {
    let mut fixture = Fixture::new(BAR_RECORDS as u32);
    let directory = fixture.directory.join("neighbour");
    let (bar, epochs) = (
        &mut fixture.transport.state,
        &mut fixture.transport.content_epochs,
    );
    bar.capabilities = 0x3004_0783 | TARGET_POINTER;
    bar.pointer.permissions = crate::ContentPointerPermissions {
        hover: true,
        press: true,
        drag: true,
    };
    let mut bar_peer = Peer::attach_r20(bar);
    let mut other = neighbour(&directory, epochs);
    let mut other_peer = Peer::attach(&mut other, Some(crate::ContentStoreProfile::Legacy));
    let idle = other.content_accounting(epochs);

    // One action goes the whole way to the neighbour's client and back.
    let mut event_id = 0;
    let mut serve_neighbour =
        |other: &mut ShellComponentTransport, epochs: &mut crate::ContentEpochRegistry| {
            event_id += 1;
            let action = ContentAction {
                grant: other.content_grant.unwrap(),
                output: PLACE.output,
                candidate_generation: PLACE.candidate_generation,
                presentation_epoch: PLACE.presentation_epoch,
                interaction_generation: PLACE.interaction_generation,
                allocation: PLACE.allocation,
                target_id: PLACE.target_id,
                target_generation: PLACE.target_generation,
                action_id: PLACE.action_id,
                event_id,
                kind: 1,
                reason: 0,
            };
            let transaction = TransactionId::from_raw(event_id);
            other
                .send_content_action(epochs, transaction, &action)
                .unwrap();
            assert!(!other.control_capacity_available(epochs, 1));
            other.poll_io(epochs).unwrap();
            assert_eq!(other.fifo_records(), 0, "the same pass publishes it");
            other_peer.expect(
                other,
                &OutboundRecord::Content(transaction, ShellContentRecord::Action(action)),
            );
            other.retain_content_action_reservations(|_| false);
            assert_eq!(other.content_accounting(epochs), idle);
        };

    let mut accepted = Vec::new();
    for attempt in 0..ATTEMPTS {
        if bar.reserve_pointer(epochs, 1, false) {
            accepted.push(attempt);
            let id = accepted.len() as u64;
            bar.send_pointer(epochs, TransactionId::from_raw(id), id, message(attempt))
                .unwrap();
        }
        bar.poll_io(epochs).unwrap();
        assert!(bar.fifo_records() <= BAR_RECORDS);
        if attempt % 100 == 0 {
            serve_neighbour(&mut other, epochs);
        }
    }

    // The bar holds a full journal and a full queue, and no more.
    let journal = usize::from(SHELL_FILE_MAX_JOURNAL_RECORDS);
    assert_eq!(accepted.len(), journal + BAR_RECORDS);
    let held = bar.content_accounting(epochs);
    assert_eq!(
        (held.response_records, held.response_bytes),
        (BAR_RECORDS, BAR_RECORDS * CONTROL_RECORD_BYTES)
    );
    serve_neighbour(&mut other, epochs);

    // Once the bar's client reads, it gets each accepted record once, in order.
    let mut events = bar_peer.read(bar, journal);
    bar_peer.ack(bar, events.last().unwrap());
    bar.poll_io(epochs).unwrap();
    events.extend(bar_peer.read(bar, BAR_RECORDS));
    bar_peer.ack(bar, events.last().unwrap());
    bar_peer.quiet(bar);
    for (index, (bytes, attempt)) in events.iter().zip(accepted).enumerate() {
        let event = PointerEvent::decode(bytes).unwrap();
        assert_eq!(event.event_id, index as u64 + 1);
        let sent = match event.value {
            PointerValue::Hover { over, reason, .. } => Message::Hover { over, reason },
            PointerValue::Drag {
                press_id,
                x,
                y,
                last,
                ..
            } => Message::Drag {
                press_id,
                x,
                y,
                last,
            },
            PointerValue::Steps {
                place,
                vertical,
                horizontal,
                ..
            } => Message::Steps {
                place,
                vertical,
                horizontal,
            },
            other => panic!("never sent: {other:?}"),
        };
        assert_eq!(sent, message(attempt));
    }
    assert_eq!(bar.content_accounting(epochs).response_records, 0);
    assert!(bar.reserve_pointer(epochs, BAR_RECORDS, false));
}
