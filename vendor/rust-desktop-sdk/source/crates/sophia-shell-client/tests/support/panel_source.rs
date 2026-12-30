use super::*;
use crate::ShellClientOptions;
use sophia_shell_protocol::{shell_files::*, *};

const GRANT: ContentGrant = ContentGrant {
    connection_epoch: 41,
    content_grant_epoch: 9,
};
const BINDING: Binding = Binding {
    prefix: *b"SP1",
    grant: GRANT,
    channel: 9,
    allocation: ContentAllocationId {
        id: 7,
        generation: 2,
    },
    output: ContentOutputId {
        id: 4,
        generation: 3,
    },
    width: 1366,
    height: 38,
};
const RESOURCE: ContentResourceId = ContentResourceId {
    id: 2,
    generation: 3,
};

#[test]
fn exact_bar_only() {
    let mut options = ShellClientOptions {
        minimum_revision: 19,
        maximum_revision: 19,
        required_capabilities: REQUIRED,
        handshake_timeout: std::time::Duration::from_secs(5),
    };
    let mut negotiated = ShellFileNegotiated {
        welcome: ShellV1ServerWelcome {
            selected_revision: 19,
            connection_epoch: 41,
            capabilities: REQUIRED | 2,
            max_descriptors: 1,
            max_label_bytes: 1,
            max_pending_activations: 1,
        },
        limits_published: true,
    };
    assert!(options.validate_role("bar").is_ok());
    assert!(options.validate_role("launcher").is_err());
    options.validate_welcome(false, false, &negotiated).unwrap();
    for bit in [
        1,
        2,
        1 << 18,
        1 << 19,
        1 << 20,
        1 << 28,
        crate::IMAGE_CAPABILITY_OWNED_RING,
    ] {
        negotiated.welcome.capabilities ^= bit;
        assert!(options.validate_welcome(false, false, &negotiated).is_err());
        negotiated.welcome.capabilities ^= bit;
    }
    negotiated.limits_published = false;
    assert!(options.validate_welcome(false, false, &negotiated).is_err());
    negotiated.limits_published = true;
    options.minimum_revision = 13;
    assert!(options.validate_welcome(false, false, &negotiated).is_err());
}

#[test]
fn status_and_release_are_distinct_ordered_receipts() {
    let frame = BINDING.frame(6, RESOURCE);
    let status = status(false);
    let mut phase = Phase::Request(frame);
    assert!(phase.status(104, &status, false).is_err());
    let q = frame.request(101);
    for at in [0, 8, 16, 24, 40, 48, 56, 64, 72, 80, 95] {
        let mut wrong = q.clone();
        wrong[at] ^= 1;
        assert!(phase.notice(100, &wrong).is_err());
    }
    assert!(phase.notice(101, &q).is_err());
    assert!(phase.notice(99, &q).is_err());
    assert_eq!(phase.notice(100, &q).unwrap(), 101);
    assert!(phase.notice(101, &frame.release(102)).is_err());
    assert!(phase.status(103, &status, false).is_err());
    phase.status(104, &status, false).unwrap();
    assert!(phase.notice(104, &frame.return_loan(105, true)).is_err());
    phase.notice(104, &frame.release(105)).unwrap();
    assert!(matches!(phase, Phase::Released));
    assert!(phase.notice(105, &frame.release(106)).is_err());
}

#[test]
fn stream_cannot_rebind_the_grant() {
    let key = ShellFrameStreamKey {
        grant: GRANT,
        allocation: BINDING.allocation,
        output: BINDING.output,
        facts_generation: 7,
        stream_id: 18,
    };
    let open = |key| ShellFrameRecord::Open {
        transaction: TransactionId::from_raw(18),
        key,
    };
    assert!(matches_binding(BINDING, 7, &open(key)));
    assert!(!matches_binding(BINDING, 8, &open(key)));
    let mut other = key;
    other.allocation.generation += 1;
    assert!(!matches_binding(BINDING, 7, &open(other)));
    let mut other = key;
    other.grant.connection_epoch += 1;
    assert!(!matches_binding(BINDING, 7, &open(other)));
}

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
                admitted_bytes: if cancelled { 0 } else { 1366 * 38 * 4 },
            }),
        },
    )
    .unwrap()
}

#[test]
fn before_request_only_matching_cancellation_then_return_settles() {
    let frame = BINDING.frame(6, RESOURCE);
    let cancel = status(true);
    let mut phase = Phase::Request(frame);
    assert!(phase.status(103, &cancel, false).is_err());
    assert!(
        Phase::Request(BINDING.frame(7, RESOURCE))
            .status(104, &cancel, false)
            .is_err()
    );
    phase.status(104, &cancel, false).unwrap();
    assert!(phase.status(104, &cancel, false).is_err());
    assert!(phase.notice(104, &frame.request(105)).is_err());
    assert!(phase.notice(104, &frame.release(105)).is_err());
    assert!(phase.notice(104, &frame.return_loan(106, true)).is_err());
    phase.notice(104, &frame.return_loan(105, true)).unwrap();
    assert!(matches!(phase, Phase::Released));
}

#[test]
fn pair_requires_exact_login_and_never_downgrades() {
    let mut options = ShellClientOptions {
        minimum_revision: 19,
        maximum_revision: 19,
        required_capabilities: PAIR,
        handshake_timeout: std::time::Duration::from_secs(5),
    };
    let mut negotiated = ShellFileNegotiated {
        welcome: ShellV1ServerWelcome {
            selected_revision: 19,
            connection_epoch: 41,
            capabilities: PAIR | 2,
            max_descriptors: 1,
            max_label_bytes: 1,
            max_pending_activations: 1,
        },
        limits_published: true,
    };
    options.validate_role("bar").unwrap();
    assert!(options.validate_role("launcher").is_err());
    options.validate_welcome(false, false, &negotiated).unwrap();
    for bit in 0..64 {
        negotiated.welcome.capabilities ^= 1 << bit;
        assert!(options.validate_welcome(false, false, &negotiated).is_err());
        negotiated.welcome.capabilities ^= 1 << bit;
    }
    options.required_capabilities = REQUIRED;
    assert!(options.validate_welcome(false, false, &negotiated).is_err());
    options.required_capabilities = PAIR ^ (1 << 28);
    assert!(options.validate_role("bar").is_err());
}

#[test]
fn pair_cancel_on_either_side_of_request_still_owes_the_exact_return() {
    let frame = BINDING.frame(6, RESOURCE);
    let cancel = status(true);
    for requested in [false, true] {
        let mut phase = Phase::Request(frame);
        if requested {
            phase.notice(102, &frame.request(103)).unwrap();
            assert!(phase.status(104, &cancel, false).is_err());
        }
        let mut wrong = cancel.clone();
        *wrong.last_mut().unwrap() = 1;
        assert!(phase.status(104, &wrong, true).is_err());
        phase.status(104, &cancel, true).unwrap();
        assert!(phase.notice(104, &frame.release(105)).is_err());
        assert!(phase.notice(104, &frame.return_loan(106, true)).is_err());
        phase.notice(104, &frame.return_loan(105, true)).unwrap();
        assert!(matches!(phase, Phase::Released));
    }
}
