//! Approved cause codes for shell-component startup and service failures.
//!
//! A start failure reports `reason={error}`, which is free text that evidence
//! reduction drops -- correctly, since arbitrary error text must not be
//! retained. The consequence was a session holding 841 identical records that
//! named neither the component nor why it refused, and a cause that had to be
//! recovered by changing the configuration and restarting rather than by
//! reading the log.
//!
//! These codes close that gap without retaining free text. They classify the
//! bounded set of refusals the start path can raise, so the retained record
//! distinguishes a GPU identity change from a missing protection domain from a
//! launch specification a profile got wrong.
//!
//! Negotiation retains typed errors. Earlier launch failures are classified
//! by message because the errors arrive as `Box<dyn Error>`
//! from several layers, and a typed cause would have to be threaded through
//! every one of them. The accompanying test pins every literal the start path
//! can produce, so an error added without a code fails rather than silently
//! reporting `other`.

/// Why a component start was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StartCause {
    /// A fresh content grant cannot fit its useful floor or epoch capacity.
    ContentBudget,
    /// Presentation is unavailable, or a previous attempt's cleanup is still
    /// retained. The slot is not startable yet.
    Presentation,
    /// A prior attempt on this slot is still owned and was not revoked.
    AttemptOwned,
    /// The selection itself is unusable -- an unknown slot, or a role set the
    /// session cannot hold.
    Selection,
    /// The launch specification a profile produced is invalid: a relative
    /// executable, an absent allowance, a zero grant.
    LaunchSpec,
    /// The GPU grant could not be constituted: no admitted render device, a
    /// zero epoch, or a device carried against a denied policy.
    GpuGrant,
    /// The render node's identity did not survive revalidation between
    /// admission and launch.
    GpuIdentity,
    /// The protected domain or its bounded sysfs projection could not be built.
    GpuDomain,
    /// Launch evidence was missing, stale, or unconnected.
    Evidence,
    /// The process layer refused the attempt: a slot still owned by a previous
    /// process, an unknown component, or a launch that could not be protected.
    ///
    /// Distinct from `Presentation`, which is the session declining to start
    /// anything, and from `LaunchSpec`, which is a specification a profile got
    /// wrong. This is the layer that owns the child refusing to make one.
    Process,
    AcceptTimeout,
    AttachTimeout,
    HelloTimeout,
    RefusalAckTimeout,
    PeerIdentity,
    WireIo,
    /// Anything the codes above do not name. A record carrying this is a gap
    /// in this table, not a kind of failure.
    Other,
}

impl StartCause {
    /// The retained token. Reduction admits exactly these values.
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::ContentBudget => "content_budget",
            Self::Presentation => "presentation",
            Self::AttemptOwned => "attempt_owned",
            Self::Selection => "selection",
            Self::LaunchSpec => "launch_spec",
            Self::GpuGrant => "gpu_grant",
            Self::GpuIdentity => "gpu_identity",
            Self::GpuDomain => "gpu_domain",
            Self::Evidence => "evidence",
            Self::Process => "process",
            Self::AcceptTimeout => "accept_timeout",
            Self::AttachTimeout => "attach_timeout",
            Self::HelloTimeout => "hello_timeout",
            Self::RefusalAckTimeout => "refusal_ack_timeout",
            Self::PeerIdentity => "peer_identity",
            Self::WireIo => "wire_io",
            Self::Other => "other",
        }
    }

    /// Every admitted token, for the reduction allowlist and its test.
    pub(crate) const ALL: [&'static str; 17] = [
        "content_budget",
        "presentation",
        "attempt_owned",
        "selection",
        "launch_spec",
        "gpu_grant",
        "gpu_identity",
        "gpu_domain",
        "evidence",
        "process",
        "accept_timeout",
        "attach_timeout",
        "hello_timeout",
        "refusal_ack_timeout",
        "peer_identity",
        "wire_io",
        "other",
    ];
}

#[cfg(target_os = "linux")]
pub(crate) fn negotiation(error: &sophia_runtime::ShellTransportError) -> StartCause {
    use sophia_runtime::{RoleEndpointError as Endpoint, ShellTransportError as Transport};
    match error {
        Transport::Endpoint(Endpoint::AcceptTimedOut) => StartCause::AcceptTimeout,
        Transport::AttachTimedOut => StartCause::AttachTimeout,
        Transport::HelloTimedOut => StartCause::HelloTimeout,
        Transport::RefusalAckTimedOut => StartCause::RefusalAckTimeout,
        Transport::Endpoint(Endpoint::UnauthorizedPeer { .. }) => StartCause::PeerIdentity,
        Transport::Io(_) | Transport::Endpoint(Endpoint::Io(_)) => StartCause::WireIo,
        _ => StartCause::Other,
    }
}

/// Codes a connected component's failure can carry beyond `StartCause::ALL`.
pub(crate) const SERVICE_CAUSES: [&str; 24] = [
    "disconnected",
    "candidate_stale",
    "candidate",
    "allocation",
    "store",
    "queue_full",
    "codec",
    "transport",
    "capability",
    "admission",
    "wrong_epoch",
    "wrong_transaction",
    "wrong_candidate",
    "wrong_activation",
    "wrong_record",
    "wrong_grant",
    "output_unpublished",
    "output_removed",
    "close_unfinished",
    "layout",
    "exhausted",
    "catalog",
    "role",
    "paused",
];

/// Classify a boxed service failure. The text only selects a code; it is
/// never returned.
#[cfg(feature = "native-session")]
pub(crate) fn service_error(
    source: &str,
    error: &(dyn std::error::Error + 'static),
) -> &'static str {
    use crate::shell_component_connections::ComponentConnectionError;
    let transport = error.downcast_ref().or_else(|| {
        error
            .downcast_ref::<ComponentConnectionError>()
            .and_then(|error| match error {
                ComponentConnectionError::Transport(error) => Some(error),
                _ => None,
            })
    });
    if transport.is_some() {
        return service(source, transport);
    }
    match service_message(&error.to_string()) {
        "other" => service(source, None),
        code => code,
    }
}

/// The fixed messages a component service raises itself.
pub(crate) fn service_message(message: &str) -> &'static str {
    const PHRASES: &[(&str, &str)] = &[
        ("launcher output is not published", "output_unpublished"),
        ("bar output is not published", "output_unpublished"),
        ("bar output connector is ambiguous", "layout"),
        ("targets a removed output", "output_removed"),
        ("did not release a closed opening", "close_unfinished"),
        ("targets stale output facts", "output_removed"),
        ("submission output disappeared", "output_removed"),
        ("exhausted", "exhausted"),
        ("overflow", "exhausted"),
        ("component role mismatch", "role"),
        ("panel service role mismatch", "role"),
        ("component service paused", "paused"),
        ("no connected grant", "wrong_grant"),
        ("current connected inventory", "wrong_grant"),
        ("content grant vanished", "wrong_grant"),
        ("native catalog", "catalog"),
        ("catalog publication absent", "catalog"),
        ("catalog FIFO incomplete", "catalog"),
        ("content placement", "layout"),
        ("content target", "layout"),
        ("content popout", "layout"),
        ("content reservation", "layout"),
        ("content candidate has no visible placements", "layout"),
        ("no exact integer logical extent", "layout"),
    ];
    PHRASES
        .iter()
        .find(|(phrase, _)| message.contains(phrase))
        .map_or_else(|| classify(message).as_str(), |(_, code)| *code)
}

/// The operating system's reason a catalog application did not start.
#[cfg(feature = "native-session")]
pub(crate) fn spawn(error: &std::io::Error) -> &'static str {
    match error.kind() {
        std::io::ErrorKind::NotFound => "not_found",
        std::io::ErrorKind::PermissionDenied => "denied",
        _ => "other",
    }
}

/// Keep the classification independent of the error's display text.
#[cfg(feature = "native-session")]
pub(crate) fn service(
    source: &str,
    error: Option<&sophia_runtime::ShellTransportError>,
) -> &'static str {
    use sophia_runtime::ShellTransportError as Transport;
    match error {
        Some(Transport::NotConnected) => "disconnected",
        Some(Transport::Io(_)) => "wire_io",
        Some(Transport::ContentCandidate(sophia_runtime::ContentCandidateError::Stale)) => {
            "candidate_stale"
        }
        Some(Transport::ContentCandidate(_)) => "candidate",
        Some(Transport::ContentAllocation(_)) => "allocation",
        Some(Transport::ContentStore(_)) => "store",
        Some(Transport::ContentQueueSaturated | Transport::ActivationQueueSaturated) => {
            "queue_full"
        }
        Some(Transport::Codec(_)) => "codec",
        Some(Transport::UnsupportedRevision | Transport::MissingCapability) => "capability",
        Some(Transport::ContentAdmissionRefused(_)) => "admission",
        Some(Transport::InvalidConnectionEpoch) => "wrong_epoch",
        Some(Transport::WrongTransaction) => "wrong_transaction",
        Some(Transport::WrongCandidate) => "wrong_candidate",
        Some(Transport::WrongActivation) => "wrong_activation",
        Some(Transport::WrongContentRecord) => "wrong_record",
        Some(Transport::WrongContentGrant) => "wrong_grant",
        Some(_) => "transport",
        None if source == "gpu_binding" => "evidence",
        None => "other",
    }
}

/// Classify a refusal the component start path raised.
///
/// Matching is on the distinctive part of each message rather than the whole,
/// so a message that gains a trailing detail keeps its code.
pub(crate) fn classify(message: &str) -> StartCause {
    if message.contains("ContentStore(Budget)") {
        return StartCause::ContentBudget;
    }
    // Identity is checked before the domain is built, so its more specific
    // phrases are tested first.
    if message.contains("render node identity changed")
        || message.contains("render node physical device changed")
        || message.contains("render node physical identity")
    {
        return StartCause::GpuIdentity;
    }
    if message.contains("requires a protection domain")
        || message.contains("protected filesystem")
        || message.contains("sysfs")
    {
        return StartCause::GpuDomain;
    }
    if message.contains("has no admitted render device")
        || message.contains("GPU grant epoch")
        || message.contains("denied shell GPU policy carried a device")
        || message.contains("requires native client rendering")
        // The three the coordinator itself raises when it cannot name one
        // device for a direct grant. These reach the record now that a
        // component declaring direct access is refused at prepare rather
        // than failing session start.
        || message.contains("active render device is unavailable")
        || message.contains("absent from the admitted inventory")
        || message.contains("ambiguous active render device")
    {
        return StartCause::GpuGrant;
    }
    if message.contains("launch evidence") {
        return StartCause::Evidence;
    }
    if message.contains("must be absolute")
        || message.contains("positive panel allowance")
        || message.contains("reserved nonzero grant")
        || message.contains("explicit positive reservation")
        || message.contains("absolute parent")
        || message.contains("allowance absent")
    {
        return StartCause::LaunchSpec;
    }
    if message.contains("presentation unavailable") {
        return StartCause::Presentation;
    }
    if message.contains("attempt still owned") {
        return StartCause::AttemptOwned;
    }
    if message.contains("unknown component selection") || message.contains("selected roles") {
        return StartCause::Selection;
    }
    // After the selection test, deliberately. "unknown component selection" is
    // a selection the session cannot hold; the bare "unknown component" here is
    // the process layer not recognising a slot. The longer phrase contains the
    // shorter one, so testing this first would swallow it.
    if message.contains("component process busy or unknown")
        || message.contains("requires protected launch")
        || message.contains("component protection evidence")
        || message.contains("stale component process")
        || message.contains("unknown component")
        // The supervisor's own failures to start, isolate or reap the child.
        || message.contains("failed to spawn")
        || message.contains("failed to isolate")
        || message.contains("failed to wait for")
    {
        return StartCause::Process;
    }
    StartCause::Other
}

#[path = "../tests/support/component_start_cause.rs"]
mod tests;
