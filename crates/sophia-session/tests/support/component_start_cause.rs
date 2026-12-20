#![cfg(test)]

//! Every refusal the component start path can raise must carry a code.
//!
//! These are the literals as the source states them. When one changes, this
//! fails rather than the field quietly degrading to `other` in a session
//! nobody is watching -- which is the failure this whole field exists to end.

use super::{StartCause, classify};

#[cfg(feature = "native-session")]
#[test]
fn service_failures_keep_the_transport_category_without_parsing_error_text() {
    use sophia_runtime::ShellTransportError;
    let io = ShellTransportError::Io("private cause=disconnected slot=3".into());
    assert_eq!(super::service("wire", Some(&io)), "wire_io");
    assert_eq!(
        super::service("bar", Some(&ShellTransportError::NotConnected)),
        "disconnected"
    );
    assert_eq!(super::service("gpu_binding", None), "evidence");
    assert_eq!(super::service("bar", None), "other");
}

/// The exact messages the start path raises, paired with the code each must
/// receive. Taken from component_session.rs, component_launch.rs, gpu.rs and
/// component_lifecycle.rs.
const REFUSALS: &[(&str, StartCause)] = &[
    ("Transport(ContentStore(Budget))", StartCause::ContentBudget),
    // component_session.rs
    (
        "component presentation unavailable or cleanup retained",
        StartCause::Presentation,
    ),
    ("component attempt still owned", StartCause::AttemptOwned),
    ("unknown component selection", StartCause::Selection),
    (
        "component session requires one through three selected roles",
        StartCause::Selection,
    ),
    ("component launch evidence missing", StartCause::Evidence),
    (
        "component launch evidence requires a connected attempt",
        StartCause::Evidence,
    ),
    ("stale component launch evidence", StartCause::Evidence),
    // component_launch.rs
    (
        "component executable must be absolute",
        StartCause::LaunchSpec,
    ),
    (
        "bar component requires a positive panel allowance",
        StartCause::LaunchSpec,
    ),
    (
        "component launch requires a reserved nonzero grant",
        StartCause::LaunchSpec,
    ),
    (
        "dock requires an explicit positive reservation",
        StartCause::LaunchSpec,
    ),
    (
        "metadata shell socket requires an absolute parent",
        StartCause::LaunchSpec,
    ),
    ("bar allowance absent", StartCause::LaunchSpec),
    // gpu.rs
    (
        "a denied shell GPU policy carried a device",
        StartCause::GpuGrant,
    ),
    (
        "direct shell GPU access has no admitted render device",
        StartCause::GpuGrant,
    ),
    (
        "shell GPU grant epoch must be nonzero",
        StartCause::GpuGrant,
    ),
    (
        "shell GPU access requires a protection domain",
        StartCause::GpuDomain,
    ),
    (
        "shell render node identity changed before launch",
        StartCause::GpuIdentity,
    ),
    (
        "shell render node identity changed during discovery",
        StartCause::GpuIdentity,
    ),
    (
        "shell render node physical device changed before launch",
        StartCause::GpuIdentity,
    ),
    // component_lifecycle.rs
    (
        "component GPU access requires native client rendering",
        StartCause::GpuGrant,
    ),
    // render_devices.rs -- shell_gpu_device's three refusals. A component
    // declaring direct access is refused at prepare on any of them, so all
    // three are start-path messages now.
    (
        "the active render device is unavailable",
        StartCause::GpuGrant,
    ),
    (
        "the active render device is absent from the admitted inventory",
        StartCause::GpuGrant,
    ),
    (
        "the admitted inventory contains an ambiguous active render device",
        StartCause::GpuGrant,
    ),
    // shell_component_processes.rs -- the layer that owns the child. These
    // were absent from this table, and the first live run reported
    // cause=other from one of them.
    ("component process busy or unknown", StartCause::Process),
    ("component requires protected launch", StartCause::Process),
    ("missing component protection evidence", StartCause::Process),
    ("stale component process", StartCause::Process),
    ("unknown component", StartCause::Process),
];

#[test]
fn every_refusal_the_start_path_raises_carries_a_code() {
    for (message, expected) in REFUSALS {
        let observed = classify(message);
        assert_eq!(
            observed, *expected,
            "{message:?} classified as {:?}, not {expected:?}",
            observed
        );
        assert_ne!(
            observed,
            StartCause::Other,
            "{message:?} reached the table without a code"
        );
    }
}

#[test]
fn a_message_that_gains_a_trailing_detail_keeps_its_code() {
    // Several of these interpolate an io error after the phrase. The code must
    // survive that, or a real failure reports `other` precisely when the extra
    // detail would have been most useful.
    assert_eq!(
        classify("shell render node physical identity: No such file or directory"),
        StartCause::GpuIdentity
    );
    assert_eq!(
        classify("component executable must be absolute: lom"),
        StartCause::LaunchSpec
    );
}

#[test]
fn overlapping_phrases_keep_their_own_codes() {
    // "unknown component selection" contains "unknown component", and the two
    // belong to different layers: the session cannot hold that selection,
    // versus the process layer not recognising a slot. Order in `classify`
    // is what separates them, so a reordering must fail here.
    assert_eq!(
        classify("unknown component selection"),
        StartCause::Selection
    );
    assert_eq!(classify("unknown component"), StartCause::Process);

    // Likewise "stale component launch evidence" against "stale component
    // process", and "missing component protection evidence" against the
    // launch-evidence family.
    assert_eq!(
        classify("stale component launch evidence"),
        StartCause::Evidence
    );
    assert_eq!(classify("stale component process"), StartCause::Process);
    assert_eq!(
        classify("missing component protection evidence"),
        StartCause::Process
    );
}

#[test]
fn an_unrecognised_refusal_is_other_rather_than_a_wrong_code() {
    assert_eq!(
        classify("something nobody has written yet"),
        StartCause::Other
    );
    assert_eq!(classify(""), StartCause::Other);
}

#[cfg(target_os = "linux")]
#[test]
fn negotiation_keeps_the_failed_step_without_peer_details() {
    use sophia_runtime::{PolicyPeerIdentity, RoleEndpointError, ShellTransportError as Error};
    let peer = PolicyPeerIdentity { uid: 1, pid: 2 };
    for (error, code) in [
        (
            Error::Endpoint(RoleEndpointError::AcceptTimedOut),
            "accept_timeout",
        ),
        (Error::AttachTimedOut, "attach_timeout"),
        (Error::HelloTimedOut, "hello_timeout"),
        (Error::RefusalAckTimedOut, "refusal_ack_timeout"),
        (
            Error::Endpoint(RoleEndpointError::UnauthorizedPeer {
                expected: peer,
                actual: PolicyPeerIdentity { pid: 3, ..peer },
            }),
            "peer_identity",
        ),
        (Error::Io("private AcceptTimedOut".into()), "wire_io"),
        (
            Error::Endpoint(RoleEndpointError::Io("private".into())),
            "wire_io",
        ),
        (Error::WrongTransaction, "other"),
    ] {
        assert_eq!(super::negotiation(&error).as_str(), code);
    }
}

#[test]
fn every_variant_appears_in_the_admitted_token_list() {
    let variants = [
        StartCause::ContentBudget,
        StartCause::Presentation,
        StartCause::AttemptOwned,
        StartCause::Selection,
        StartCause::LaunchSpec,
        StartCause::GpuGrant,
        StartCause::GpuIdentity,
        StartCause::GpuDomain,
        StartCause::Evidence,
        StartCause::Process,
        StartCause::AcceptTimeout,
        StartCause::AttachTimeout,
        StartCause::HelloTimeout,
        StartCause::RefusalAckTimeout,
        StartCause::PeerIdentity,
        StartCause::WireIo,
        StartCause::Other,
    ];
    assert_eq!(
        variants.len(),
        StartCause::ALL.len(),
        "a variant was added without admitting its token"
    );
    for variant in variants {
        assert!(
            StartCause::ALL.contains(&variant.as_str()),
            "{variant:?} emits a token reduction does not admit"
        );
    }
}
