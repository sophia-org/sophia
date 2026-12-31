mod output;
// Endpoint demand has no production ingress caller; GPU admission remains disabled.
#[cfg(feature = "experimental-shell-capture")]
#[allow(dead_code)]
mod shell_capture_owner;
// Shared supplied verdicts for authenticated image transport fixtures.
#[cfg(all(test, feature = "native-session"))]
#[allow(clippy::duplicate_mod)]
#[path = "../../sophia-runtime/tests/support/image_test_authority.rs"]
mod test_image_authority;
// In-crate tests reuse the integration harnesses, which name this crate.
extern crate self as sophia_session;
#[cfg(all(test, feature = "native-session"))]
#[allow(dead_code)]
#[path = "../../sophia-runtime/tests/support/shell_sdk_image.rs"]
pub(crate) mod test_sdk_image;
pub use output::{SessionOutput, install as install_session_output};

// Only the live session prints, so a default build compiles the macro without a
// caller. Allowed exactly where that is true: under native-session the macro
// has callers, and a warning there would mean something.
#[cfg_attr(not(feature = "native-session"), allow(unused_macros))]
macro_rules! session_println {
    ($($argument:tt)*) => {{
        crate::output::stdout(format_args!($($argument)*));
    }};
}
#[cfg_attr(not(feature = "native-session"), allow(unused_imports))]
pub(crate) use session_println;

macro_rules! session_eprintln {
    ($($argument:tt)*) => {{
        crate::output::stderr(format_args!($($argument)*));
    }};
}
pub(crate) use session_eprintln;

// Gate 4 C3b: statements of the diagnostic combined witness (W = the three
// combined gates plus `diagnostic-combined-witness`). Without W the
// invocation expands to nothing, so every other build compiles today's text.
// Every caller is inside `live_session` or the combined row, which compile
// only with `native-session`; the macros exist exactly there.
#[cfg(all(
    feature = "experimental-combined-frame-job",
    feature = "experimental-native-frame-transaction",
    feature = "native-session",
    feature = "diagnostic-combined-witness"
))]
macro_rules! combined_witness {
    ($($statement:tt)*) => {
        $($statement)*
    };
}
#[cfg(all(
    feature = "native-session",
    not(all(
        feature = "experimental-combined-frame-job",
        feature = "experimental-native-frame-transaction",
        feature = "diagnostic-combined-witness"
    ))
))]
macro_rules! combined_witness {
    ($($statement:tt)*) => {};
}
#[cfg(feature = "native-session")]
pub(crate) use combined_witness;

// Gate 4 C3b: a fallible outer exit of the component pass, labelled only
// when its result is an error (spec 04 R3). Without W it is the expression.
#[cfg(all(
    feature = "experimental-combined-frame-job",
    feature = "experimental-native-frame-transaction",
    feature = "native-session",
    feature = "diagnostic-combined-witness"
))]
macro_rules! combined_witness_check {
    ($exit:ident, $label:literal, $result:expr) => {
        $exit.check($label, $result)
    };
}
#[cfg(all(
    feature = "native-session",
    not(all(
        feature = "experimental-combined-frame-job",
        feature = "experimental-native-frame-transaction",
        feature = "diagnostic-combined-witness"
    ))
))]
macro_rules! combined_witness_check {
    ($exit:ident, $label:literal, $result:expr) => {
        $result
    };
}
#[cfg(feature = "native-session")]
pub(crate) use combined_witness_check;

pub mod agent_chord;
pub mod application_catalog;
pub mod backend_args;
pub mod backend_evidence;
pub mod broker_file_driver;
pub mod broker_file_owner;
pub mod broker_responses;
// The start-cause vocabulary is shared by the emitter, which needs the native
// session, and by evidence reduction, which does not. It lives outside the
// gated module so the reducer builds in every configuration.
#[cfg_attr(not(feature = "native-session"), allow(dead_code))]
pub(crate) mod component_start_cause;
#[cfg(feature = "native-session")]
pub mod desktop_output_activation;
#[cfg(feature = "native-session")]
pub mod desktop_output_commit;
#[cfg(feature = "native-session")]
pub mod desktop_output_frames;
#[cfg(feature = "native-session")]
pub mod desktop_output_heads;
#[cfg(feature = "native-session")]
pub mod desktop_output_publication;
#[cfg(feature = "native-session")]
pub mod desktop_output_topology;
pub mod desktop_profile_activation;
pub mod diagnostics;
pub mod emergency_input;
// No caller until the shell wire has a record for it (t043).
#[allow(dead_code)]
pub(crate) mod focused_label_projection;
pub mod input_delivery;
pub mod input_latency_samples;
pub mod input_proof;
#[cfg(feature = "native-session")]
pub mod launch_authentication;
#[cfg(feature = "native-session")]
pub mod live_output_authority;
#[cfg(feature = "native-session")]
pub mod namespace_launch;
pub mod namespace_views;
pub mod native_output_completion;
#[cfg(feature = "native-session")]
pub mod native_text;
#[cfg(target_os = "linux")]
pub mod operator;
pub mod private_input;
pub mod resize_transaction;
pub mod resource_sampling;
pub mod session_actions;
pub mod session_control;
pub mod session_keyboard;
pub mod session_lock;
pub mod session_lock_coverage;
pub mod session_lock_frames;
pub mod session_lock_input;
pub mod session_lock_object;
pub mod session_lock_succession;
#[cfg(feature = "native-session")]
pub mod session_question;
pub mod session_shutdown;
pub mod session_startup;
#[cfg(feature = "native-session")]
pub mod session_unlock_supervisor;
pub mod shell_component_connections;
pub mod shell_component_processes;
pub(crate) mod shell_indicator_projection;

#[cfg(feature = "native-session")]
pub mod shell_panel_service {
    pub use crate::live_session::metadata_shell::PanelComponentService;
}

#[cfg(feature = "native-session")]
pub mod shell_catalog_service {
    pub use crate::live_session::metadata_shell::CatalogComponentService;
}

#[cfg(feature = "native-session")]
pub mod shell_native_launcher {
    pub use crate::live_session::metadata_shell::{
        NativeLauncherActionService, NativeLauncherContentService,
    };
}
pub mod support;

#[cfg(feature = "native-session")]
mod live_session;
#[cfg(feature = "native-session")]
pub use live_session::assistant::run_assistant_session;
#[cfg(feature = "operator-trial")]
#[doc(hidden)]
pub use live_session::operator_trial::run_operator_trial;
#[cfg(feature = "remote-login")]
#[doc(hidden)]
pub use live_session::remote_login::run_remote_session;
mod owner_wait_causes;

/// The one published seam a conformance host needs: the projection from a
/// policy indicator publication onto the `sophia_shell_v1` wire snapshot.
///
/// Exported as a single named item rather than by opening `metadata_shell`, so
/// a host shares the production mapping without gaining the transport.
pub mod shell_indicator_publication {
    pub use crate::shell_indicator_projection::indicator_snapshot;
}
/// Cadence of the bounded native-session resource evidence population.
#[cfg(feature = "native-session")]
pub const LIVE_RESOURCE_SAMPLE_INTERVAL: std::time::Duration =
    live_session::RESOURCE_SAMPLE_INTERVAL;

/// Maximum native-session resource samples retained before saturation.
#[cfg(feature = "native-session")]
pub const LIVE_RESOURCE_SAMPLE_CAPACITY: u64 = live_session::RESOURCE_SAMPLE_CAPACITY;

#[cfg(feature = "native-session")]
pub fn run_from_args(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let mut stage = diagnostics::SessionRunStage::Startup;
    let result = live_session::run_persistent_xterm_session(args, &mut stage);
    if let Err(error) = &result
        && let Some(record) = diagnostics::unrecorded_session_failure(stage, error.as_ref())
    {
        session_eprintln!("{record}");
    }
    result
}

#[cfg(feature = "native-session")]
pub fn run_input_guard(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    live_session::input_guard::run(args)
}

/// Typed parameters of the shell GPU content proof.
#[cfg(feature = "native-session")]
pub use live_session::metadata_shell::gpu_content_proof::{
    SHELL_GPU_PROOF_BYTES_PER_PIXEL, SHELL_GPU_PROOF_DEFAULT_TIMEOUT,
    SHELL_GPU_PROOF_MAX_OUTPUT_EXTENT, SHELL_GPU_PROOF_MAX_RENDERS, SHELL_GPU_PROOF_MAX_TIMEOUT,
    SHELL_GPU_PROOF_MIN_TIMEOUT, ShellGpuContentProof, ShellGpuProofEnd, ShellGpuProofError,
    ShellGpuProofExtent, ShellGpuProofOutcome, ShellGpuProofPixels, ShellGpuProofSurface,
    shell_gpu_proof_content_limits,
};

/// Run a shell client through the protected GPU grant and the content path
/// without acquiring DRM master or claiming native presentation. The
/// parameters are validated before any device access. The pixel checks show
/// what crossed the content path, not that a GPU drew it; GPU execution and
/// other client-specific expectations belong to that client's external
/// verifier. An end state whose final render is
/// PresentedSynthetic has not run on hardware and stays unclaimed until the
/// manual gate exercises it.
#[cfg(feature = "native-session")]
pub fn run_shell_gpu_content_proof(
    proof: &ShellGpuContentProof,
) -> Result<(), Box<dyn std::error::Error>> {
    live_session::metadata_shell::gpu_content_proof::run(proof)
}

/// Pre-exec observation inside a direct component or proof domain.
/// on success the process becomes `client` with exactly `args`.
#[cfg(feature = "native-session")]
pub fn exec_shell_gpu_proof_client(
    client: &std::path::Path,
    args: &[std::ffi::OsString],
) -> Result<(), Box<dyn std::error::Error>> {
    live_session::metadata_shell::gpu_content_proof::exec_client(client, args)
}

#[cfg(feature = "native-session")]
pub fn plan_validation_device<'a>(
    scanout: &'a sophia_backend_live::LiveProductionNativeScanout,
    plan: &desktop_output_topology::NativeOutputActivationPlan,
) -> Option<&'a sophia_backend_live::RealAtomicScanoutCard> {
    live_session::plan_validation_device(scanout, plan)
}

#[allow(unused_imports)]
mod prelude {
    pub(crate) use crate::support::*;

    pub(crate) use sophia_engine::{
        AuthorityTransactionInbox, AuthorityTransactionIntake, CompositorBackendTickInput,
        FrameClockTick, FrameScheduleDecision, HeadlessCompositorBackendAssembly, HeadlessEngine,
        HeadlessSessionDriver, HeadlessSessionDriverTick, LayoutEpochState,
        LiveRuntimeDriverAdapter, LiveRuntimeDriverIntake, WmTransactionUpdate,
        schedule_frame_from_damage,
    };
    pub(crate) use sophia_portal::PortalCommand;
    pub(crate) use sophia_protocol::AuthorityObservedTransactionBatch;
    pub(crate) use sophia_protocol::{AuthorityCpuBufferSnapshot, AuthorityCpuBufferUpdate};
    pub(crate) use sophia_protocol::{
        BrokerHealthPacket, BrokerHealthState, BrokerKind, BufferSource, CommittedSurfaceState,
        DamageFrame, LayerSnapshot, LayoutNodeCapabilities, LayoutNodeKind, LayoutNodeSnapshot,
        LayoutNodeState, NamespaceId, PortalTransferId, Rect, Region, ResizeSyncCapability, Size,
        SurfaceConstraints, SurfaceId, SurfaceTransaction, TransactionCommit, TransactionId,
        TransactionOutcome, Transform, WorkspaceId, decode_broker_health_frame,
        encode_broker_health_frame,
    };
    pub(crate) use sophia_runtime::{
        ProcessLaunchSpec, ProcessSupervisor, RestartPolicy, RuntimeBrokerSupervisors,
        SessionRuntimeCommand, SessionRuntimeLoop, SessionRuntimeObservation,
        SupervisedProcessKind, SupervisorEvent, update_supervisor,
    };
    pub(crate) use sophia_x_authority::{
        X_SOPHIA_PRESENT_EXTENSION_NAME, X_SOPHIA_PRESENT_MAJOR_OPCODE,
        X_SOPHIA_PRESENT_PIXMAP_MINOR_OPCODE, XAuthorityKeyEvent, XAuthorityRequestKind,
        XAuthorityRequestPacket, XByteOrder, XClientOutput, XResourceId,
        XSelectionChangeKind as XAuthoritySelectionChangeKind, read_x_authority_response,
        run_x_authority_socket_server_once, run_x11_core_socket_server_once,
        run_x11_core_socket_server_once_channel, run_x11_core_socket_server_once_channels,
        run_x11_core_socket_server_once_observed,
        run_x11_core_socket_server_once_traced_with_idle_timeout, write_x_authority_request,
        x_fixed_glyph_rows,
    };
    pub(crate) use std::os::unix::net::UnixStream;
    pub(crate) use std::sync::mpsc::{channel, sync_channel};
    pub(crate) use std::time::{Duration, SystemTime, UNIX_EPOCH};
    pub(crate) use x11rb::protocol::Event;
}

pub mod launch_origin;

/// Operator launch policy sharing the live protected-shell construction path.
#[cfg(feature = "native-session")]
pub mod shell_component_launch {
    pub use crate::live_session::metadata_shell::component_launch::{
        ComponentGpuLaunchEvidence, ShellComponentLaunch,
    };
}

/// Retained Session owner joining selected component processes and services.
#[cfg(feature = "native-session")]
pub mod shell_component_session {
    pub use crate::live_session::metadata_shell::component_session::{
        ShellComponentService, ShellComponentSession,
    };
}

#[cfg(all(test, feature = "experimental-shell-capture"))]
#[path = "../../sophia-runtime/tests/support/captured_resource_fixture.rs"]
mod captured_resource_fixture;
