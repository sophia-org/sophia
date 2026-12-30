use super::*;
use sophia_shell_protocol::{shell_files::*, *};

const GRANT: ContentGrant = ContentGrant {
    connection_epoch: 41,
    content_grant_epoch: 42,
};
const BINDING: Binding = Binding {
    prefix: *b"SP1",
    grant: GRANT,
    channel: 43,
    allocation: ContentAllocationId {
        id: 7,
        generation: 1,
    },
    output: ContentOutputId {
        id: 43,
        generation: 42,
    },
    width: 540,
    height: 352,
};
const RESOURCE: ContentResourceId = ContentResourceId {
    id: 1,
    generation: 6,
};

fn status(cancelled: bool) -> Vec<u8> {
    encode_shell_file_resource_status(
        ShellFileHeader {
            kind: ShellFileKind::ResourceStatus,
            connection_epoch: 41,
            submission_id: 0,
            sequence: 104,
        },
        &ShellFileTransactionRecord {
            transaction: TransactionId::from_raw(6),
            record: ShellContentRecord::ResourceStatus(ContentResourceStatus {
                grant: GRANT,
                resource: RESOURCE,
                status: if cancelled { 4 } else { 2 },
                reason: if cancelled { 11 } else { 0 },
                next_ordinal: 0,
                admitted_bytes: if cancelled { 0 } else { 540 * 352 * 4 },
            }),
        },
    )
    .unwrap()
}

#[test]
fn window_cancellation_returns_credit_only_after_matching_release() {
    let frame = BINDING.frame(6, RESOURCE);
    for requested in [false, true] {
        let mut phase = Phase::Request(frame);
        if requested {
            assert_eq!(
                phase.receipt(103, &frame.request(103)).unwrap(),
                Receipt::Requested
            );
        }
        assert_eq!(
            phase.receipt(104, &status(true)).unwrap(),
            Receipt::Outcome { cancelled: true }
        );
        assert!(matches!(phase, Phase::Release(_, true)));
        assert_eq!(
            phase.receipt(105, &frame.return_loan(105, true)).unwrap(),
            Receipt::Released
        );
        assert!(matches!(phase, Phase::Free));
    }
}

#[test]
fn window_rejects_early_acceptance_wrong_identity_and_wrong_return() {
    let frame = BINDING.frame(6, RESOURCE);
    for bad in [status(false), frame.return_loan(104, true)] {
        assert!(Phase::Request(frame).receipt(104, &bad).is_err());
    }
    let wrong = BINDING.frame(
        6,
        ContentResourceId {
            generation: 7,
            ..RESOURCE
        },
    );
    assert!(Phase::Request(wrong).receipt(104, &status(true)).is_err());
    assert!(Phase::Request(frame).receipt(103, &status(true)).is_err());
    for bad in [
        frame.release(105),
        wrong.return_loan(105, true),
        frame.return_loan(106, true),
    ] {
        let mut phase = Phase::Request(frame);
        phase.receipt(104, &status(true)).unwrap();
        assert!(phase.receipt(105, &bad).is_err());
        assert!(matches!(phase, Phase::Abandoned));
    }
}
