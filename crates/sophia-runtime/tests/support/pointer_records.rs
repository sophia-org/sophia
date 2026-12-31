//! Pointer records from their credit to the client's journal.
use super::*;
use crate::{ContentPointerCount as Count, ContentPointerMessage as Message, ContentPointerPlace};
use sophia_protocol::shell_r20::{TARGET_POINTER, pointer::*};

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
const OVER: Message = Message::Hover {
    over: Some(PLACE),
    reason: 0,
};
const NONE: Message = Message::Hover {
    over: None,
    reason: 1,
};

fn tx(raw: u64) -> TransactionId {
    TransactionId::from_raw(raw)
}

fn fixture(records: u32) -> Fixture {
    let mut fixture = Fixture::new(records);
    fixture.transport.state.capabilities = 0x3004_0783 | TARGET_POINTER;
    fixture.transport.state.pointer.permissions = crate::ContentPointerPermissions {
        hover: true,
        press: true,
        drag: true,
    };
    fixture
}

#[test]
fn each_record_reaches_the_journal_in_order_with_its_own_sequence() {
    let mut fixture = fixture(12);
    let (state, epochs) = (
        &mut fixture.transport.state,
        &fixture.transport.content_epochs,
    );
    let mut peer = Peer::attach_r20(state);
    let press_id = 40;
    let messages = [
        OVER,
        Message::Press {
            place: PLACE,
            press_id,
        },
        Message::Drag {
            press_id,
            x: 1,
            y: 0,
            last: false,
        },
        NONE,
        Message::Drag {
            press_id,
            x: 256,
            y: 0,
            last: true,
        },
        Message::PressEnd {
            press_id,
            outcome: 2,
            reason: 0,
        },
        Message::Steps {
            place: PLACE,
            vertical: -16,
            horizontal: 1,
        },
    ];
    assert!(state.reserve_pointer(epochs, messages.len(), false));
    let sent: Vec<_> = (1..)
        .zip(messages)
        .map(|(id, message)| state.send_pointer(epochs, tx(id), id, message).unwrap())
        .collect();
    assert_eq!(
        sent,
        [Some(1), None, Some(1), Some(2), Some(2), None, Some(1)]
    );
    let progress = state.pointer_progress();
    let count = |sent| Count { sent, acked: 0 };
    assert_eq!(
        (progress.hover, progress.drag, progress.steps),
        (count(2), count(2), count(1))
    );
    assert!(Peer::drain(state));
    let events = peer.read(state, messages.len());
    let mut journal = 0;
    for (id, bytes) in (1..).zip(&events) {
        let event = PointerEvent::decode(bytes).unwrap();
        assert_eq!((event.transaction, event.event_id), (tx(id), id));
        assert_eq!(Some(event.grant), state.content_grant);
        assert!(event.journal_sequence > journal);
        journal = event.journal_sequence;
    }
    assert!(matches!(
        PointerEvent::decode(&events[4]).unwrap().value,
        PointerValue::Drag {
            x: 256,
            last: true,
            sequence: 2,
            ..
        }
    ));
}

#[test]
fn room_is_held_whole_and_a_refusal_changes_nothing() {
    // The most one press may owe: six of its own, a required over, and the
    // standing none.
    let mut fixture = fixture(8);
    let (state, epochs) = (
        &mut fixture.transport.state,
        &fixture.transport.content_epochs,
    );
    let send = |state: &mut ShellComponentTransport, message| {
        state.send_pointer(epochs, tx(1), 1, message)
    };
    assert!(send(state, OVER).is_err(), "no credit is held");
    assert!(!state.reserve_pointer(epochs, 9, true));
    assert_eq!((state.pointer.credits, state.pointer.action_places), (0, 0));
    assert!(state.reserve_pointer(epochs, 8, true));
    assert!(!state.reserve_pointer(epochs, 1, false));
    assert!(!state.content_action_capacity_available(epochs));

    // An invalid record spends no credit and no sequence.
    let invalid = Message::Hover {
        over: None,
        reason: 0,
    };
    assert!(send(state, invalid).is_err());
    assert_eq!(state.pointer.credits, 8);
    assert_eq!(state.pointer_progress(), Default::default());

    // Held credits work with every other credit taken, and a queued record
    // still counts.
    for sequence in 1..=8 {
        assert_eq!(send(state, NONE).unwrap(), Some(sequence));
        assert!(!state.reserve_pointer(epochs, 1, false));
    }
    assert!(send(state, NONE).is_err());
    let _peer = Peer::attach_r20(state);
    assert!(Peer::drain(state));
    assert!(state.reserve_pointer(epochs, 8, false));

    assert!(state.release_pointer(9, false).is_err());
    assert!(state.release_pointer(8, true).is_ok());
    assert!(
        state.release_pointer(0, true).is_err(),
        "one place was held"
    );
    assert_eq!((state.pointer.credits, state.pointer.action_places), (0, 0));
}

#[test]
fn a_held_press_keeps_its_action_place_and_a_lost_peer_returns_everything() {
    let mut fixture = fixture(12);
    fixture
        .transport
        .state
        .content_limits
        .as_mut()
        .unwrap()
        .max_pending_actions = 1;
    let (state, epochs) = (
        &mut fixture.transport.state,
        &mut fixture.transport.content_epochs,
    );
    assert!(state.content_action_capacity_available(epochs));
    assert!(state.reserve_pointer(epochs, 6, true));
    assert!(!state.content_action_capacity_available(epochs));
    assert!(
        !state.reserve_pointer(epochs, 1, true),
        "the only place is held"
    );
    assert_eq!(state.pointer.credits, 6);
    state
        .send_pointer(
            epochs,
            tx(1),
            1,
            Message::Press {
                place: PLACE,
                press_id: 1,
            },
        )
        .unwrap();
    state.disconnect(epochs).unwrap();
    assert_eq!((state.pointer.credits, state.pointer.action_places), (0, 0));
    assert_eq!(state.fifo_records(), 0);
}

#[test]
fn without_the_capability_no_room_is_held_and_nothing_is_sent() {
    let mut fixture = fixture(12);
    let (state, epochs) = (
        &mut fixture.transport.state,
        &fixture.transport.content_epochs,
    );
    state.capabilities = 0x3004_0783;
    assert!(!state.reserve_pointer(epochs, 1, false));
    state.pointer.credits = 1;
    assert!(matches!(
        state.send_pointer(epochs, tx(1), 1, OVER),
        Err(ShellTransportError::MissingCapability)
    ));
}

#[test]
fn a_full_journal_keeps_records_queued_and_charged() {
    let mut fixture = fixture(12);
    let (state, epochs) = (
        &mut fixture.transport.state,
        &fixture.transport.content_epochs,
    );
    let mut peer = Peer::attach_r20(state);
    let mut id = 0;
    let mut fill = |state: &mut ShellComponentTransport| {
        id += 1;
        assert!(state.reserve_pointer(epochs, 1, false));
        state.send_pointer(epochs, tx(id), id, NONE).unwrap();
    };
    let mut queued = 0;
    while Peer::drain(state) {
        fill(state);
        queued += 1;
        assert!(queued < 1024, "the journal never filled");
    }
    assert_eq!(state.output.records(), 1);
    let first = peer.read(state, 1).remove(0);
    peer.ack(state, &first);
    assert!(Peer::drain(state));
    assert_eq!(state.output.records(), 0);
    assert_eq!(state.pointer_progress().hover.sent, queued);
}

/// Writes one ack and returns the reply, reading its receipt when taken.
fn ack(
    peer: &mut Peer,
    state: &mut ShellComponentTransport,
    ack: PointerAck,
    edit: impl FnOnce(&mut Vec<u8>),
) -> Result<(), u32> {
    let mut bytes = ack.encode().unwrap();
    edit(&mut bytes);
    peer.submit_raw(state, bytes, |receipt| {
        let word = |at: usize| u64::from_le_bytes(receipt[at..at + 8].try_into().unwrap());
        assert_eq!((receipt.len(), receipt[6]), (48, 18), "Submitted");
        assert_eq!((word(32), word(40)), (ack.submission_id, 283));
    })
}

#[test]
fn acks_are_cumulative_for_their_own_kind_and_get_a_receipt() {
    let mut fixture = fixture(12);
    let (state, epochs) = (
        &mut fixture.transport.state,
        &mut fixture.transport.content_epochs,
    );
    let mut peer = Peer::attach_r20(state);
    let grant = state.content_grant.unwrap();
    let steps = Message::Steps {
        place: PLACE,
        vertical: 1,
        horizontal: 0,
    };
    for (id, message) in (1..).zip([OVER, NONE, OVER, steps]) {
        assert!(state.reserve_pointer(epochs, 1, false));
        state.send_pointer(epochs, tx(id), id, message).unwrap();
    }
    assert!(Peer::drain(state));
    for event in peer.read(state, 4) {
        peer.ack(state, &event);
    }
    let mut submission_id = 0;
    let mut send = |state: &mut ShellComponentTransport, kind, sequence| {
        submission_id += 1;
        let value = PointerAck {
            submission_id,
            transaction: tx(90),
            grant,
            kind,
            sequence,
        };
        ack(&mut peer, state, value, |_| {}).unwrap();
        state.apply_pointer_acks()
    };
    let acked = |state: &ShellComponentTransport| {
        let progress = state.pointer_progress();
        [progress.hover, progress.drag, progress.steps].map(|count| count.acked)
    };
    // Two at once, then the same again, an older one, and the last.
    for (sequence, expected) in [(2, 2), (2, 2), (1, 2), (3, 3)] {
        send(state, AckKind::Hover, sequence).unwrap();
        assert_eq!(acked(state), [expected, 0, 0]);
    }
    send(state, AckKind::Steps, 1).unwrap();
    assert_eq!(acked(state), [3, 0, 1]);
    assert_eq!(state.pointer_progress().hover.outstanding(), 0);
    // No drag was ever sent.
    assert!(matches!(
        send(state, AckKind::Drag, 1),
        Err(ShellTransportError::WrongActivation)
    ));
}

#[test]
fn a_queued_record_is_outstanding_but_cannot_be_acknowledged_yet() {
    // Whether the record reaches the journal before the ack, or only between
    // the ack and its judgement.
    for early in [false, true] {
        let mut fixture = fixture(12);
        let state = &mut fixture.transport.state;
        let epochs = &fixture.transport.content_epochs;
        let mut peer = Peer::attach_r20(state);
        let grant = state.content_grant.unwrap();
        assert!(state.reserve_pointer(epochs, 1, false));
        state.send_pointer(epochs, tx(1), 1, NONE).unwrap();
        assert_eq!(state.pointer_progress().hover.outstanding(), 1);
        if !early {
            assert!(Peer::drain(state));
            let event = peer.read(state, 1).remove(0);
            peer.ack(state, &event);
        }
        let value = PointerAck {
            submission_id: 1,
            transaction: tx(90),
            grant,
            kind: AckKind::Hover,
            sequence: 1,
        };
        ack(&mut peer, state, value, |_| {}).unwrap();
        assert!(Peer::drain(state));
        let applied = state.apply_pointer_acks();
        let count = state.pointer_progress().hover;
        if early {
            assert!(matches!(applied, Err(ShellTransportError::WrongActivation)));
            assert_eq!(count, Count { sent: 1, acked: 0 });
        } else {
            applied.unwrap();
            assert_eq!(count, Count { sent: 1, acked: 1 });
        }
    }
}

#[test]
fn an_ack_that_is_wrong_is_refused_or_ends_the_connection() {
    let mut fixture = fixture(12);
    let state = &mut fixture.transport.state;
    let mut peer = Peer::attach_r20(state);
    let good = PointerAck {
        submission_id: 1,
        transaction: tx(1),
        grant: state.content_grant.unwrap(),
        kind: AckKind::Hover,
        sequence: 1,
    };
    // The kind is malformed whatever else is wrong, and changes nothing.
    for kind in [0u8, 4] {
        let kind_at = |bytes: &mut Vec<u8>| bytes[32 + 32] = kind;
        assert_eq!(ack(&mut peer, state, good, kind_at), Err(22));
    }
    // The grant is judged before the sequence, which was never sent either.
    let mut other = good;
    other.grant.content_grant_epoch += 1;
    ack(&mut peer, state, other, |_| {}).unwrap();
    assert!(matches!(
        state.apply_pointer_acks(),
        Err(ShellTransportError::WrongContentGrant)
    ));
}

#[test]
fn a_base_connection_takes_no_ack() {
    let mut fixture = fixture(12);
    let state = &mut fixture.transport.state;
    state.capabilities = 0x3004_0783;
    state.pointer.permissions = Default::default();
    let mut peer = Peer::attach_r20(state);
    let value = PointerAck {
        submission_id: 1,
        transaction: tx(1),
        grant: state.content_grant.unwrap(),
        kind: AckKind::Hover,
        sequence: 1,
    };
    assert_eq!(ack(&mut peer, state, value, |_| {}), Err(13));
}

fn action(grant: ContentGrant, kind: u16, event_id: u64) -> ContentAction {
    ContentAction {
        grant,
        output: PLACE.output,
        candidate_generation: PLACE.candidate_generation,
        presentation_epoch: PLACE.presentation_epoch,
        interaction_generation: PLACE.interaction_generation,
        allocation: PLACE.allocation,
        target_id: PLACE.target_id,
        target_generation: PLACE.target_generation,
        action_id: PLACE.action_id,
        event_id,
        kind,
        reason: 0,
    }
}

#[test]
fn an_action_from_held_room_needs_no_new_room_and_can_still_be_cancelled() {
    // Room for a press and the two records of its action, and no more.
    let mut fixture = fixture(3);
    let (state, epochs) = (
        &mut fixture.transport.state,
        &mut fixture.transport.content_epochs,
    );
    let grant = state.content_grant.unwrap();
    let mut click = action(grant, 1, 2);
    assert!(
        state.send_reserved_action(epochs, tx(2), &click).is_err(),
        "nothing is held"
    );
    assert!(state.reserve_pointer(epochs, 3, true));
    assert!(state.send_content_action(epochs, tx(2), &click).is_err());
    let press = Message::Press {
        place: PLACE,
        press_id: 1,
    };
    state.send_pointer(epochs, tx(1), 1, press).unwrap();
    // A dismissal is not an activation.
    assert!(
        state
            .send_reserved_action(epochs, tx(2), &action(grant, 2, 2))
            .is_err()
    );
    assert_eq!((state.pointer.credits, state.pointer.action_places), (2, 1));
    state.send_reserved_action(epochs, tx(2), &click).unwrap();
    assert_eq!((state.pointer.credits, state.pointer.action_places), (0, 0));
    assert_eq!(state.action_cancellations.len(), 1);
    assert!(!state.reserve_pointer(epochs, 1, false));
    click.kind = 3;
    click.reason = ContentReason::Revoked as u16;
    state.send_content_action(epochs, tx(3), &click).unwrap();
    assert_eq!(state.output.records(), 3);
    assert!(state.action_cancellations.is_empty());
}

#[test]
fn a_secondary_action_reaches_a_client_with_the_capability_only() {
    let mut fixture = fixture(12);
    let (state, epochs) = (
        &mut fixture.transport.state,
        &mut fixture.transport.content_epochs,
    );
    let mut peer = Peer::attach_r20(state);
    let grant = state.content_grant.unwrap();
    let secondary = action(grant, ACTION_SECONDARY, 7);
    let mut other = secondary.clone();
    other.event_id = 8;
    state
        .send_content_action(epochs, tx(1), &secondary)
        .unwrap();
    assert!(state.reserve_pointer(epochs, 2, true));
    state.send_reserved_action(epochs, tx(2), &other).unwrap();
    assert_eq!(state.action_cancellations.len(), 2);
    assert!(Peer::drain(state));
    let bytes = crate::panel_r20::encode_limits(
        1,
        state.content_limits.as_ref().unwrap(),
        state.capabilities,
        state.pointer_permissions(),
    )
    .unwrap();
    let limits = sophia_protocol::shell_r20::Limits::decode(&bytes, TARGET_POINTER).unwrap();
    let events = peer.read(state, 2);
    for (event, sent) in events
        .iter()
        .zip([(tx(1), secondary.clone()), (tx(2), other)])
    {
        assert_eq!(decode_action(&limits, event).unwrap(), sent);
    }
    state.pointer.permissions.press = false;
    let refused = state.send_content_action(epochs, tx(3), &action(grant, ACTION_SECONDARY, 9));
    assert!(matches!(
        refused,
        Err(ShellTransportError::WrongContentRecord)
    ));
    assert_eq!(state.output.records(), 0);
}

#[test]
fn a_record_needs_its_own_permission_and_a_drag_stays_in_its_steps() {
    let mut fixture = fixture(12);
    let (state, epochs) = (
        &mut fixture.transport.state,
        &fixture.transport.content_epochs,
    );
    assert!(state.reserve_pointer(epochs, 3, false));
    let press = Message::Press {
        place: PLACE,
        press_id: 1,
    };
    let drag = |x| Message::Drag {
        press_id: 1,
        x,
        y: 0,
        last: false,
    };
    assert!(state.send_pointer(epochs, tx(1), 1, drag(257)).is_err());
    state.pointer.permissions = Default::default();
    for message in [OVER, press, drag(1)] {
        assert!(state.send_pointer(epochs, tx(1), 1, message).is_err());
    }
    assert_eq!((state.pointer.credits, state.output.records()), (3, 0));
    state.pointer.permissions.press = true;
    state.send_pointer(epochs, tx(1), 1, press).unwrap();
    assert!(state.send_pointer(epochs, tx(1), 1, OVER).is_err());
    assert!(state.send_pointer(epochs, tx(1), 1, drag(1)).is_err());
}
