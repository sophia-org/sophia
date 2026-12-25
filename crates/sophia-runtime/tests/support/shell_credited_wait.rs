//! What happens today to a credited record behind an unacknowledged journal
//! (t405). These tests record behaviour. They do not decide whether the code
//! or the contract should change.
//!
//! Three separate steps, each asserted on its own:
//! - admission: the send returned `Ok` and the output queue owns the record;
//! - publication: the record is in the journal, where the peer can read it;
//! - acknowledgement: the peer released it, which alone frees journal room.
//!
//! `docs/sophia-shell-files.md`, "Events, snapshots and acknowledgement":
//!
//! | Contract text | Observed here |
//! | --- | --- |
//! | "Credited records never wait." | An admitted Action stays unpublished until an acknowledgement (both tests) |
//! | "every promised response always has space" | There is room the queue head blocks (`Outputs` test), or no room at all (history test) |
use super::*;

fn action(transport: &ShellSessionTransport, event_id: u64) -> ContentAction {
    ContentAction {
        grant: transport.state.content_grant.unwrap(),
        output: ContentOutputId {
            id: 1,
            generation: 1,
        },
        candidate_generation: 1,
        presentation_epoch: 1,
        interaction_generation: 1,
        allocation: ContentAllocationId {
            id: 1,
            generation: 1,
        },
        target_id: 1,
        target_generation: 1,
        action_id: 1,
        event_id,
        kind: 1,
        reason: 0,
    }
}

/// Records published and not yet acknowledged, whether or not they were read.
fn published(transport: &mut ShellSessionTransport) -> usize {
    let files = transport.state.files_mut().unwrap();
    files.export().journal().records()
}

/// Whether the journal alone would take one more record of this size.
fn journal_fits(transport: &mut ShellSessionTransport, size: usize, credited: bool) -> bool {
    let files = transport.state.files_mut().unwrap();
    files.export().journal().fits(size, credited)
}

/// The size of `action` as one whole journal record.
fn record_bytes(transaction: u64, action: &ContentAction) -> usize {
    let (_, body) = native(transaction, action);
    SHELL_FILE_HEADER_BYTES + body.len()
}

fn native(transaction: u64, action: &ContentAction) -> (ShellFileKind, Vec<u8>) {
    OutboundRecord::Content(
        TransactionId::from_raw(transaction),
        ShellContentRecord::Action(action.clone()),
    )
    .native()
    .unwrap()
}

fn assert_action(event: &[u8], sequence: u64, transaction: u64, action: &ContentAction) {
    let record = decode_shell_file_record_at_revision(event, ShellFileClass::Event, 8).unwrap();
    let (kind, body) = native(transaction, action);
    assert_eq!(record.header.kind, kind);
    assert_eq!(record.header.sequence, sequence);
    assert_eq!(record.body, body);
}

/// The peer reads but does not acknowledge. `Outputs` may not use the terminal
/// reserve, so it waits at the queue head and holds back an Action that may.
#[test]
fn an_admitted_action_waits_behind_queued_outputs_while_the_reserve_is_free() {
    let general = usize::from(SHELL_FILE_MAX_JOURNAL_RECORDS - SHELL_FILE_TERMINAL_RESERVE_RECORDS);
    let mut fixture = Fixture::new(64);
    let t = &mut fixture.transport;
    let mut peer = attach_files(t);
    let publish = |t: &mut ShellSessionTransport, generation: u64| {
        // Session skips unchanged facts. Repeating them here fills the
        // journal; it does not claim that Session would.
        t.publish_content_output_facts(
            TransactionId::from_raw(generation),
            generation,
            vec![ContentOutputFactsEntry {
                output: ContentOutputId {
                    id: 1,
                    generation: 1,
                },
                local_width: 100,
                local_height: 100,
                scale_numerator: 1,
                scale_denominator: 1,
                scale_generation: 1,
            }],
        )
        .unwrap();
    };
    for generation in 1..=general as u64 {
        publish(t, generation);
        assert!(Peer::drain(&mut t.state));
    }
    assert_eq!(published(t), general);

    // Admission: both sends succeed and the queue owns both records.
    let last = general as u64 + 1;
    publish(t, last);
    let action = action(t, 1);
    t.send_content_action(TransactionId::from_raw(500), &action)
        .unwrap();
    assert_eq!(t.state.output.records(), 2);

    // Publication: neither happens, though the journal has room for the Action.
    let size = record_bytes(500, &action);
    assert!(journal_fits(t, size, true));
    assert!(!journal_fits(t, size, false));
    assert!(!Peer::drain(&mut t.state));
    assert_eq!((published(t), t.state.output.records()), (general, 2));

    // Reading is not acknowledgement, and frees nothing.
    let first = peer.read(&mut t.state, 1);
    assert!(!Peer::drain(&mut t.state));
    assert_eq!((published(t), t.state.output.records()), (general, 2));

    // One acknowledgement lets both be published, in admission order.
    peer.ack(&mut t.state, &first[0]);
    assert_eq!((published(t), t.state.output.records()), (general - 1, 2));
    assert!(Peer::drain(&mut t.state));
    assert_eq!((published(t), t.state.output.records()), (general + 1, 0));
    let rest = peer.read(&mut t.state, general + 1);
    let outputs = decode_shell_file_object_published(&rest[general - 1]).unwrap();
    assert_eq!(outputs.object, ShellFileKind::Outputs);
    assert_eq!(outputs.generation, last);
    assert_action(&rest[general], last + 1, 500, &action);

    // Published and read, but retained until the peer acknowledges.
    assert_eq!(published(t), general + 1);
    peer.ack(&mut t.state, &rest[general]);
    assert_eq!(published(t), 0);
    peer.quiet(&mut t.state);
}

/// Publishing a record ends its charge against the 64 control credits, but it
/// keeps its journal place until acknowledged. Actions and their cancellations
/// alone can therefore fill the journal, with no ordinary record in it.
#[test]
fn an_admitted_action_waits_when_unacknowledged_actions_fill_the_journal() {
    let all = usize::from(SHELL_FILE_MAX_JOURNAL_RECORDS);
    let mut fixture = Fixture::new(64);
    let t = &mut fixture.transport;
    let mut peer = attach_files(t);
    // Session sends each cancellation when its Action's deadline passes. Here
    // it follows at once, so the fill makes no claim about time.
    for event_id in 1..=all as u64 / 2 {
        let mut value = action(t, event_id);
        for kind in [1, 3] {
            value.kind = kind;
            t.send_content_action(TransactionId::from_raw(event_id), &value)
                .unwrap();
            assert!(Peer::drain(&mut t.state));
        }
    }
    assert_eq!((published(t), t.state.output.records()), (all, 0));

    // Admission: all 64 credits are free, and the next Action is accepted.
    assert!(t.state.control_capacity_available(&t.content_epochs, 64));
    let next = all as u64 / 2 + 1;
    let action = action(t, next);
    t.send_content_action(TransactionId::from_raw(next), &action)
        .unwrap();
    assert_eq!(t.state.output.records(), 1);

    // Publication: the record count refuses it, not the byte bound.
    let size = record_bytes(next, &action);
    let (_, bounds) =
        super::super::super::files::role_bounds(Some(crate::ContentStoreProfile::Legacy));
    assert!((all + 1) * size <= bounds.bytes);
    assert!(!journal_fits(t, size, true));
    assert!(!Peer::drain(&mut t.state));
    assert_eq!((published(t), t.state.output.records()), (all, 1));

    // Reading is not acknowledgement, and frees nothing.
    let first = peer.read(&mut t.state, 1);
    assert!(!Peer::drain(&mut t.state));
    assert_eq!((published(t), t.state.output.records()), (all, 1));

    // One acknowledgement frees one place, which the waiting Action takes.
    peer.ack(&mut t.state, &first[0]);
    assert_eq!((published(t), t.state.output.records()), (all - 1, 1));
    assert!(Peer::drain(&mut t.state));
    assert_eq!((published(t), t.state.output.records()), (all, 0));
    let rest = peer.read(&mut t.state, all);
    assert_action(&rest[all - 1], all as u64 + 1, next, &action);

    // Published and read, but retained until the peer acknowledges.
    assert_eq!(published(t), all);
    peer.ack(&mut t.state, &rest[all - 1]);
    assert_eq!(published(t), 0);
    peer.quiet(&mut t.state);
}
