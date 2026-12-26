//! The workspace wheel (Sophia t040): delivered and answered only at
//! revision 10 with bit 21, the step before its acknowledgement.
use super::*;

fn wheel_bar(revision: u16, extra: u64) -> Profile {
    Profile {
        revision,
        ..bar(SOPHIA_SHELL_CAPABILITY_CONTENT_DISCRETE_INPUT
            | SOPHIA_SHELL_CAPABILITY_VIEW_INDICATORS
            | SOPHIA_SHELL_CAPABILITY_INDICATOR_ACTIVATION
            | extra)
    }
}

fn wheel_event(event_id: u64, steps: i16) -> ShellWheelSteps {
    ShellWheelSteps {
        grant: grant(),
        output: output(),
        candidate_generation: 1,
        presentation_epoch: 2,
        interaction_generation: 3,
        allocation: ContentAllocationId {
            id: 4,
            generation: 5,
        },
        target_id: 6,
        target_generation: 7,
        action_id: 8,
        event_id,
        steps,
    }
}

fn send(peer: &mut Peer, steps: ShellWheelSteps) -> u64 {
    let sequence = peer.take_sequence();
    let header = ShellFileHeader {
        kind: ShellFileKind::WheelSteps,
        connection_epoch: EPOCH,
        submission_id: 0,
        sequence,
    };
    let value = ShellFileWheelSteps {
        transaction: tx(70),
        steps,
    };
    peer.push(encode_shell_file_wheel_steps(header, &value).unwrap());
    sequence
}

fn acknowledgement(record: &[u8]) -> ContentActionAck {
    let value = decode_shell_file_transaction(record, ShellFileKind::ActionAck).unwrap();
    let ShellContentRecord::ActionAck(ack) = value.record else {
        panic!("not an acknowledgement");
    };
    ack
}

#[test]
fn a_step_is_written_before_its_acknowledgement_and_its_outcome_returns() {
    let (mut connection, mut peer) =
        connect(wheel_bar(10, SOPHIA_SHELL_CAPABILITY_WORKSPACE_WHEEL));
    let event = wheel_event(9, -2);
    let sequence = send(&mut peer, event);
    let delivered = next(
        &mut connection,
        &mut peer,
        ShellConnection::take_wheel_steps,
    );
    assert_eq!(delivered, (tx(70), event));
    drive(&mut connection, &mut peer, |_, peer| {
        peer.acks.iter().any(|ack| ack.sequence == sequence)
    })
    .unwrap();

    assert_eq!(
        connection.enqueue_wheel_response(tx(80), &event, 2, Some((tx(81), 5))),
        Err(ShellClientError::WrongDirection),
        "a stale event allows no step"
    );
    let admission = connection
        .enqueue_wheel_response(tx(80), &event, 1, Some((tx(81), 5)))
        .unwrap();
    assert_eq!(admission.count, 2);
    let tickets: Vec<_> = admission.tickets().collect();
    let step = commit(&mut connection, &mut peer, tickets[0]);
    assert_eq!(
        decode_shell_file_indicator_step(&step).unwrap(),
        ShellFileIndicatorStep {
            transaction: tx(81),
            step: ShellIndicatorStep {
                grant: grant(),
                event_id: 9,
                snapshot_generation: 5,
            },
        }
    );
    let ack = commit(&mut connection, &mut peer, tickets[1]);
    assert_eq!(acknowledgement(&ack), event.acknowledge(1));

    let outcome = ShellIndicatorActivationOutcome {
        connection_epoch: EPOCH,
        snapshot_generation: 5,
        event_id: 9,
        status: ShellIndicatorActivationStatus::Unauthorized,
        reason: 0,
    };
    let body =
        encode_shell_file_indicator_activation_outcome_body(&ShellFileIndicatorActivationOutcome {
            transaction: tx(81),
            outcome,
        })
        .unwrap();
    let record = peer.event(ShellFileKind::IndicatorActivationOutcome, &body);
    peer.push(record);
    assert_eq!(
        next(
            &mut connection,
            &mut peer,
            ShellConnection::take_indicator_activation_outcome
        ),
        (tx(81), outcome)
    );
}

#[test]
fn an_event_can_be_acknowledged_without_a_step() {
    let (mut connection, mut peer) =
        connect(wheel_bar(10, SOPHIA_SHELL_CAPABILITY_WORKSPACE_WHEEL));
    for (event_id, disposition) in [(9, 1), (10, 2)] {
        let event = wheel_event(event_id, 1);
        send(&mut peer, event);
        next(
            &mut connection,
            &mut peer,
            ShellConnection::take_wheel_steps,
        );
        let admission = connection
            .enqueue_wheel_response(tx(80), &event, disposition, None)
            .unwrap();
        assert_eq!(admission.count, 1);
        let ack = commit(&mut connection, &mut peer, admission.first);
        assert_eq!(acknowledgement(&ack), event.acknowledge(disposition));
    }
}

#[test]
fn a_host_reading_the_journal_itself_sees_the_event() {
    let (mut connection, mut peer) =
        connect(wheel_bar(10, SOPHIA_SHELL_CAPABILITY_WORKSPACE_WHEEL));
    connection.set_automatic_event_delivery(false).unwrap();
    let event = wheel_event(9, 3);
    let sequence = send(&mut peer, event);
    drive(&mut connection, &mut peer, |connection, _| {
        connection.journal_event().is_some()
    })
    .unwrap();
    let head = connection.journal_event().unwrap();
    assert_eq!(head.sequence, sequence);
    assert!(matches!(
        head.record,
        JournalRecord::WheelSteps(transaction, steps) if transaction == tx(70) && *steps == event
    ));
}

#[test]
fn without_the_bit_or_at_another_revision_nothing_is_read_or_written() {
    for (revision, extra) in [
        (10, 0),
        (9, SOPHIA_SHELL_CAPABILITY_WORKSPACE_WHEEL),
        (6, SOPHIA_SHELL_CAPABILITY_WORKSPACE_WHEEL),
    ] {
        let (mut connection, mut peer) = connect(wheel_bar(revision, extra));
        let event = wheel_event(9, 1);
        assert_eq!(
            connection.enqueue_wheel_response(tx(80), &event, 1, Some((tx(81), 5))),
            Err(ShellClientError::MissingCapability),
            "revision {revision}"
        );
        send(&mut peer, event);
        fail(&mut connection, &mut peer);
        assert!(peer.acks.is_empty(), "revision {revision}: acknowledged");
        assert!(peer.transactions.is_empty(), "revision {revision}: written");
    }
}
