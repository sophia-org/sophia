//! `Action`, the pointer records and their acks with a bar on each output.
use super::*;
use sophia_shell_client::PointerInput;
use sophia_shell_protocol::shell_r20::pointer::{
    AckKind, HOVER, Place, PointerAck, PointerEvent, PointerValue, encode_action,
};

const ACK_KIND: u16 = 283;

/// The first target of the bar on this binding, in the candidate `candidate`.
fn place(binding: u64, candidate: u64) -> Place {
    Place {
        output: ContentOutputId {
            id: binding,
            generation: 1,
        },
        candidate_generation: candidate,
        presentation_epoch: 5,
        interaction_generation: 1,
        allocation: ContentAllocationId {
            id: 20 + binding,
            generation: 1,
        },
        target_id: 1,
        target_generation: 1,
        action_id: 1,
    }
}

impl Desk {
    /// Both bars are presented, as the candidates 1 and 2.
    fn presented(pointer: bool) -> Self {
        let mut desk = Self::with(pointer, false);
        for binding in [1, 2] {
            let stream = desk.opened(binding);
            desk.picture(20 + binding);
            let commit = desk.committed(binding, Change::Bar);
            desk.outcome(&stream, &commit, 2);
        }
        desk
    }

    fn act(&mut self, event_id: u64, kind: u16, at: Place) -> ContentAction {
        let action = ContentAction {
            grant: GRANT,
            output: at.output,
            candidate_generation: at.candidate_generation,
            presentation_epoch: at.presentation_epoch,
            interaction_generation: at.interaction_generation,
            allocation: at.allocation,
            target_id: at.target_id,
            target_generation: at.target_generation,
            action_id: at.action_id,
            event_id,
            kind,
            reason: if kind == 3 { 1 } else { 0 },
        };
        let header = ShellFileHeader {
            kind: ShellFileKind::Action,
            connection_epoch: EPOCH,
            submission_id: 0,
            sequence: self.peer.take_sequence(),
        };
        let limits = shared_limits(false).base;
        let event = encode_action(header, &limits, tx(3), &action).unwrap();
        self.peer.push(event);
        action
    }

    fn point(&mut self, event_id: u64, value: PointerValue) {
        let event = PointerEvent {
            journal_sequence: self.peer.take_sequence(),
            transaction: tx(3),
            grant: GRANT,
            event_id,
            value,
        };
        self.peer.push(event.encode().unwrap());
    }

    fn hover(&mut self, event_id: u64, sequence: u64, over: Option<Place>) {
        let reason = u16::from(over.is_none());
        self.point(
            event_id,
            PointerValue::Hover {
                over,
                reason,
                sequence,
            },
        );
    }

    fn hears(&mut self) -> Option<PointerInput> {
        self.pass();
        self.connection.take_pointer().unwrap()
    }

    /// Session takes this `PointerAck`.
    fn pointer_ack(&mut self, ticket: Ticket) -> PointerAck {
        let held = submit(&mut self.connection, &mut self.peer);
        let ack = PointerAck::decode(self.peer.transactions.last().unwrap()).unwrap();
        let size = SHELL_FILE_SUBMIT_BYTES as u32;
        self.peer.answer_write(held.tag, size);
        // The older codec does not know the kind that this receipt names.
        let mut event = self
            .peer
            .submitted(ack.submission_id, ShellFileKind::ActionAck);
        event[40..42].copy_from_slice(&ACK_KIND.to_le_bytes());
        self.peer.push(event);
        self.pass();
        assert_eq!(self.connection.custody(ticket), Some(Custody::Submitted));
        ack
    }
}

pub(super) fn answer_in(record: &[u8]) -> (u64, ContentActionAck) {
    let value = decode_shell_file_transaction(record, ShellFileKind::ActionAck).unwrap();
    let ShellContentRecord::ActionAck(ack) = value.record else {
        panic!()
    };
    (value.transaction.raw(), ack)
}

#[test]
fn a_click_is_answered_while_a_loan_is_held() {
    let mut desk = Desk::presented(false);
    // Session holds the source of the first bar.
    let lent = desk.lend(21, 9);
    desk.request(&lent.offer);
    let action = desk.act(4, 1, place(1, 1));
    assert_eq!(desk.hears(), Some(PointerInput::Action(tx(3), action)));
    while let Some((_, record)) = desk.connection.take_content().unwrap() {
        assert!(!matches!(record, ShellContentRecord::Action(_)));
    }
    assert!(desk.connection.answer_input(4, 3).is_err());
    assert!(desk.connection.answer_input(5, 3).is_err());
    assert_eq!(desk.connection.answer_input(5, 1), Ok(None));
    let ticket = desk.connection.answer_input(4, 1).unwrap().unwrap();
    let (transaction, ack) = answer_in(&desk.taken(ticket));
    assert_eq!((ack.event_id, ack.disposition), (4, 1));
    assert_eq!((ack.allocation.id, ack.candidate_generation), (21, 1));
    assert_eq!(desk.connection.answer_input(4, 1), Ok(None));
    // The other bar goes on, with the next number of the same series.
    desk.picture(22);
    let commit = desk.committed(2, Change::Bar);
    assert_eq!(commit.commit.transaction.raw(), transaction + 1);
}

#[test]
fn a_click_on_an_indicator_asks_for_its_action() {
    let mut desk = Desk::presented(false);
    publish(
        &mut desk.peer,
        "indicators",
        90,
        indicators_object(EPOCH, 4),
        4096,
    );
    let event = desk.peer.published(ShellFileKind::Indicators, 4, 90);
    desk.peer.push(event);
    desk.pass();
    let (_, set) = desk.connection.take_indicators().unwrap().unwrap();
    let shown = &set.indicators[0];
    let mut at = place(shown.output.raw(), 2);
    (at.target_id, at.action_id) = (shown.indicator, shown.action);
    desk.act(4, 1, at);
    desk.hears();
    // Only after the answer.
    assert_eq!(desk.connection.activate_indicator(4, 4), Ok(None));
    let ticket = desk.connection.answer_input(4, 1).unwrap().unwrap();
    let (transaction, ack) = answer_in(&desk.taken(ticket));
    assert_eq!((ack.event_id, ack.disposition), (4, 1));
    assert!(desk.connection.activate_indicator(4, 0).is_err());
    let ticket = desk.connection.activate_indicator(4, set.generation);
    let record = desk.taken(ticket.unwrap().unwrap());
    let sent = decode_shell_file_indicator_activate(&record).unwrap();
    let activation = ShellIndicatorActivation {
        connection_epoch: EPOCH,
        snapshot_generation: 4,
        output: OutputId::from_raw(2),
        indicator: 3,
        action: 5,
        event_id: 4,
    };
    assert_eq!(sent.activation, activation);
    assert_eq!(sent.transaction.raw(), transaction + 1);
    assert_eq!(desk.connection.activate_indicator(4, 4), Ok(None));

    let outcome = ShellIndicatorActivationOutcome {
        connection_epoch: EPOCH,
        snapshot_generation: 4,
        event_id: 4,
        status: ShellIndicatorActivationStatus::Accepted,
        reason: 0,
    };
    let header = ShellFileHeader {
        sequence: desk.peer.take_sequence(),
        ..object_header(ShellFileKind::IndicatorActivationOutcome, EPOCH)
    };
    let value = ShellFileIndicatorActivationOutcome {
        transaction: sent.transaction,
        outcome,
    };
    let event = encode_shell_file_indicator_activation_outcome(header, &value).unwrap();
    desk.peer.push(event);
    desk.pass();
    assert_eq!(
        desk.connection.take_indicator_activation_outcome(),
        Ok(Some((sent.transaction, outcome)))
    );
    // A stale answer activates nothing.
    desk.act(5, 1, at);
    desk.hears();
    let ticket = desk.connection.answer_input(5, 2).unwrap().unwrap();
    desk.taken(ticket);
    assert_eq!(desk.connection.activate_indicator(5, 4), Ok(None));
}

#[test]
fn an_answer_waits_its_turn_and_new_work_waits_for_it() {
    let mut desk = Desk::presented(false);
    desk.act(4, 1, place(1, 1));
    desk.hears();
    let commit = desk.connection.commit_scene(&scene(1, Change::Nothing));
    let answer = desk.connection.answer_input(4, 2).unwrap().unwrap();
    assert_eq!(desk.try_commit(2, Change::Nothing), Err(BUSY));
    desk.taken(commit.unwrap());
    let (_, ack) = answer_in(&desk.taken(answer));
    assert_eq!(ack.disposition, 2);
    desk.committed(2, Change::Nothing);
}

#[test]
fn a_cancelled_click_gets_no_answer() {
    let mut desk = Desk::presented(false);
    desk.act(4, 1, place(2, 2));
    desk.act(4, 3, place(2, 2));
    assert!(desk.hears().is_some());
    assert_eq!(desk.connection.answer_input(4, 1), Ok(None));
    assert!(desk.hears().is_some());
    assert!(desk.hears().is_none());
}

#[test]
fn a_refused_answer_ends_the_connection() {
    let mut desk = Desk::presented(false);
    desk.act(4, 1, place(1, 1));
    desk.hears();
    desk.connection.answer_input(4, 1).unwrap().unwrap();
    let held = submit(&mut desk.connection, &mut desk.peer);
    desk.peer.answer_error(held.tag, EINVAL);
    fail(&mut desk.connection, &mut desk.peer);
}

#[test]
fn input_that_names_what_was_never_shown_ends_the_connection() {
    let bar = place(1, 1);
    let wrong = [
        place(1, 3),
        Place {
            output: place(2, 1).output,
            ..bar
        },
        Place {
            allocation: ContentAllocationId {
                id: 99,
                generation: 1,
            },
            ..bar
        },
    ];
    for wrong in wrong {
        let mut desk = Desk::presented(false);
        desk.act(4, 1, wrong);
        fail(&mut desk.connection, &mut desk.peer);
    }
    // At the base mask no record of the pointer may come.
    let mut desk = Desk::presented(false);
    desk.hover(4, 1, Some(bar));
    fail(&mut desk.connection, &mut desk.peer);
    // Nothing was lent yet.
    let (connection, peer) = two_bindings();
    let mut desk = Desk {
        connection,
        peer,
        files: vec![],
    };
    desk.act(4, 1, bar);
    let error = fail(&mut desk.connection, &mut desk.peer);
    let early = ShellClientError::Protocol("input before the pixel sources");
    assert_eq!(error, early);
}

#[test]
fn hover_goes_from_bar_to_bar_with_one_series_of_acks() {
    let mut desk = Desk::presented(true);
    desk.hover(4, 1, Some(place(1, 1)));
    desk.hover(5, 2, None);
    desk.hover(6, 3, Some(place(2, 2)));
    desk.pass();
    let ticket = desk.connection.acknowledge_pointer().unwrap().unwrap();
    let ack = desk.pointer_ack(ticket);
    assert_eq!((ack.kind, ack.sequence), (AckKind::Hover, 3));
    assert_eq!(desk.connection.acknowledge_pointer(), Ok(None));
    for _ in 0..3 {
        assert!(matches!(desk.hears(), Some(PointerInput::Event(_))));
    }
    // A click needs its answer here too.
    desk.act(7, 1, place(2, 2));
    desk.hears();
    let ticket = desk.connection.answer_input(7, 1).unwrap().unwrap();
    desk.taken(ticket);
    desk.hover(8, 4, Some(place(1, 1)));
    fail(&mut desk.connection, &mut desk.peer);
}

#[test]
fn a_target_has_flags_only_where_they_are_granted() {
    for pointer in [true, false] {
        let mut desk = Desk::presented(pointer);
        let target = ContentTarget {
            surface_index: 0,
            action_kind: 1,
            target_id: 1,
            target_generation: 1,
            action_id: 1,
            bounds_px: ContentPixelRect {
                x: 0,
                y: 0,
                width: 160,
                height: 24,
            },
        };
        let mut scene = scene(1, Change::Nothing);
        scene.targets = vec![(target, HOVER)];
        assert_eq!(desk.connection.commit_scene(&scene).is_ok(), pointer);
    }
}

/// The calls of revision 20 take numbers that this connection picks itself.
#[test]
fn the_older_answers_are_refused() {
    let mut desk = Desk::presented(true);
    desk.act(4, 1, place(1, 1));
    desk.hears();
    let refused = Err(ShellClientError::UnsupportedOnWire);
    let answer = desk.connection.enqueue_pointer_answer(tx(1), 4, 1);
    assert_eq!(answer.map(|_| ()), refused);
    let ack = desk.connection.enqueue_pointer_ack(tx(1));
    assert_eq!(ack.map(|_| ()), refused);
    assert!(desk.connection.answer_input(4, 1).unwrap().is_some());
}
