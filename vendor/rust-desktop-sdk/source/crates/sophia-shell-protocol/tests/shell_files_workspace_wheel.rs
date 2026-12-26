//! The workspace wheel records (t040): exact bytes, every refusal, and that
//! only revision 10 knows the kinds.
use sophia_shell_protocol::shell_files::*;
use sophia_shell_protocol::*;

const EVENT: ShellFileHeader = ShellFileHeader {
    kind: ShellFileKind::WheelSteps,
    connection_epoch: 3,
    submission_id: 0,
    sequence: 6,
};
const REQUEST: ShellFileHeader = ShellFileHeader {
    kind: ShellFileKind::IndicatorStep,
    connection_epoch: 3,
    submission_id: 5,
    sequence: 0,
};
const GRANT: ContentGrant = ContentGrant {
    connection_epoch: 3,
    content_grant_epoch: 8,
};

fn steps(steps: i16) -> ShellFileWheelSteps {
    ShellFileWheelSteps {
        transaction: TransactionId::from_raw(7),
        steps: ShellWheelSteps {
            grant: GRANT,
            output: ContentOutputId {
                id: 9,
                generation: 10,
            },
            candidate_generation: 11,
            presentation_epoch: 12,
            interaction_generation: 13,
            allocation: ContentAllocationId {
                id: 14,
                generation: 15,
            },
            target_id: 16,
            target_generation: 17,
            action_id: 18,
            event_id: 19,
            steps,
        },
    }
}

fn step() -> ShellFileIndicatorStep {
    ShellFileIndicatorStep {
        transaction: TransactionId::from_raw(20),
        step: ShellIndicatorStep {
            grant: GRANT,
            event_id: 19,
            snapshot_generation: 21,
        },
    }
}

/// Written out by hand from the KDL, so neither codec half vouches for the other.
fn record(head: &[u8], words: &[u8], size: usize) -> Vec<u8> {
    let mut bytes = vec![0; size];
    bytes[..head.len()].copy_from_slice(head);
    for (index, word) in words.iter().enumerate() {
        bytes[32 + 8 * index] = *word;
    }
    bytes
}

fn steps_bytes() -> Vec<u8> {
    let mut head = [0; 25];
    head[..9].copy_from_slice(&[152, 0, 0, 0, 1, 0, 59, 0, 3]);
    head[24] = 6;
    let words = [7, 3, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19];
    let mut bytes = record(&head, &words, 152);
    bytes[144..146].copy_from_slice(&[0xfe, 0xff]); // steps -2
    bytes
}

fn step_bytes() -> Vec<u8> {
    let mut head = [0; 17];
    head[..9].copy_from_slice(&[72, 0, 0, 0, 1, 0, 0x1a, 1, 3]);
    head[16] = 5;
    record(&head, &[20, 3, 8, 19, 21], 72)
}

#[test]
fn both_records_have_exact_bytes() {
    assert_eq!(
        encode_shell_file_wheel_steps(EVENT, &steps(-2)).unwrap(),
        steps_bytes()
    );
    assert_eq!(
        decode_shell_file_wheel_steps(&steps_bytes()).unwrap(),
        steps(-2)
    );
    assert_eq!(
        encode_shell_file_indicator_step(REQUEST, &step()).unwrap(),
        step_bytes()
    );
    assert_eq!(
        decode_shell_file_indicator_step(&step_bytes()).unwrap(),
        step()
    );
}

#[test]
fn the_count_is_signed_bounded_and_never_zero() {
    for (count, ok) in [
        (-16, true),
        (-1, true),
        (1, true),
        (16, true),
        (0, false),
        (17, false),
        (-17, false),
        (i16::MIN, false),
        (i16::MAX, false),
    ] {
        let value = steps(count);
        let encoded = encode_shell_file_wheel_steps(EVENT, &value);
        assert_eq!(encoded.is_ok(), ok, "{count}");
        let mut bytes = steps_bytes();
        bytes[144..146].copy_from_slice(&count.to_le_bytes());
        assert_eq!(
            decode_shell_file_wheel_steps(&bytes).ok(),
            ok.then_some(value),
            "{count}"
        );
    }
}

#[test]
fn every_identity_is_required_and_every_reserved_byte_is_zero() {
    for at in (32..144).step_by(8) {
        let mut bytes = steps_bytes();
        bytes[at] = 0;
        assert!(decode_shell_file_wheel_steps(&bytes).is_err(), "byte {at}");
    }
    for at in 146..152 {
        let mut bytes = steps_bytes();
        bytes[at] = 1;
        assert!(decode_shell_file_wheel_steps(&bytes).is_err(), "byte {at}");
    }
    for at in (32..72).step_by(8) {
        let mut bytes = step_bytes();
        bytes[at] = 0;
        assert!(
            decode_shell_file_indicator_step(&bytes).is_err(),
            "byte {at}"
        );
    }
    // The grant's connection is the header's.
    let mut bytes = steps_bytes();
    bytes[40] = 4;
    assert!(decode_shell_file_wheel_steps(&bytes).is_err());
    let mut bytes = step_bytes();
    bytes[40] = 4;
    assert!(decode_shell_file_indicator_step(&bytes).is_err());

    let mut value = steps(1);
    value.steps.target_id = 0;
    assert!(encode_shell_file_wheel_steps(EVENT, &value).is_err());
    let mut value = step();
    value.step.snapshot_generation = 0;
    assert!(encode_shell_file_indicator_step(REQUEST, &value).is_err());
}

#[test]
fn only_the_exact_size_is_read() {
    let resized = |bytes: &[u8], size: usize| {
        let mut bytes = bytes.to_vec();
        bytes.resize(size, 0);
        if size >= 4 {
            bytes[..4].copy_from_slice(&(size as u32).to_le_bytes());
        }
        bytes
    };
    for size in (0..=160).filter(|size| *size != 152) {
        let bytes = resized(&steps_bytes(), size);
        assert!(decode_shell_file_wheel_steps(&bytes).is_err(), "{size}");
    }
    for size in (0..=80).filter(|size| *size != 72) {
        let bytes = resized(&step_bytes(), size);
        assert!(decode_shell_file_indicator_step(&bytes).is_err(), "{size}");
    }
}

#[test]
fn only_revision_10_carries_or_receipts_them() {
    let receipt = ShellFileSubmitted {
        submission_id: 5,
        candidate_kind: ShellFileKind::IndicatorStep,
    };
    for revision in (1..=10).chain([13]) {
        let known = revision == 10;
        for (header, class, bytes) in [
            (EVENT, ShellFileClass::Event, steps_bytes()),
            (REQUEST, ShellFileClass::Candidate, step_bytes()),
        ] {
            assert_eq!(
                decode_shell_file_record_at_revision(&bytes, class, revision).is_ok(),
                known,
                "{:?} at {revision}",
                header.kind
            );
            assert_eq!(
                encode_shell_file_record_at_revision(header, &bytes[32..], revision).is_ok(),
                known,
                "{:?} at {revision}",
                header.kind
            );
        }
        assert_eq!(
            encode_shell_file_submitted_body_at_revision(receipt, revision).is_ok(),
            known,
            "receipt at {revision}"
        );
    }
}

#[test]
fn an_acknowledgement_repeats_the_whole_event() {
    let event = steps(2).steps;
    let header = ShellFileHeader {
        kind: ShellFileKind::ActionAck,
        ..REQUEST
    };
    let bytes = encode_shell_file_transaction(
        header,
        &ShellFileTransactionRecord {
            transaction: TransactionId::from_raw(7),
            record: ShellContentRecord::ActionAck(event.acknowledge(2)),
        },
    )
    .unwrap();
    // The two bodies share every byte up to the count.
    assert_eq!(bytes[32..144], steps_bytes()[32..144]);
    assert_eq!(bytes[144..146], [2, 0]);
}
