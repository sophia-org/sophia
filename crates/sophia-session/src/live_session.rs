use super::prelude::*;
use sophia_protocol::AuthorityClientSurfaceRoutes;
pub(crate) mod assistant;
#[path = "../tests/support/authenticated_shell_peer.rs"]
pub(crate) mod authenticated_shell_peer;
#[path = "../tests/support/c_sdk_process.rs"]
pub(crate) mod c_sdk_fixture_process;
mod content_mapping_evidence;
pub(crate) mod login;
mod native_owner_retirement;
#[cfg(any(test, feature = "operator-trial"))]
#[path = "../tests/support/operator_clipboard_policy.rs"]
mod operator_clipboard_policy;
mod operator_launch;
#[cfg(feature = "remote-login")]
pub(crate) mod remote_login;
#[cfg(any(feature = "operator-trial", feature = "remote-login"))]
pub(crate) use operator_launch::send_stream_with_flags;
#[cfg(any(test, feature = "operator-trial"))]
#[path = "../tests/support/operator_process.rs"]
mod operator_process;
#[cfg(feature = "operator-trial")]
#[path = "../tests/support/operator_desktop.rs"]
pub(crate) mod operator_trial;
#[cfg(any(test, feature = "operator-trial"))]
#[path = "../tests/support/operator_trial_display.rs"]
mod operator_trial_display;
mod renderer_handoff_custody;
use native_owner_retirement::{NativeRetirement, RetirementMode};

use self::x_frontend::keyboard::{FrontendKeyMapper, FrontendKeyRepeat};
use crate::desktop_output_activation::{
    NativeOutputActivationFailure, NativeOutputActivationSettlement,
    NativeOutputRollbackSettlement, UnavailableNativeOutputExecutor, run_native_output_activation,
};
use crate::desktop_output_commit::NativeOutputTopologyValidationExecutor;
use crate::desktop_output_heads::{
    LiveNativeOutputTopologyHardware, resolve_native_output_topology_heads,
};
use crate::desktop_output_topology::{
    NativeOutputActivationPlan, prepare_native_output_activation_plan,
    prepare_native_output_authority_candidate, project_native_output_topology,
};
use crate::emergency_input::{EmergencyChordAction, EmergencyChordState};
use crate::input_delivery::FrontendInput;
use crate::input_proof::{PhysicalTextProof, PhysicalTextProofEvent};
use crate::native_output_completion::{
    NativeOutputContentEvidence, NativeOutputContentEvidenceError,
    validate_native_output_content_evidence,
};
use crate::resize_transaction::{
    AdmissionRecoveryExtentDecision, PendingLayoutGeometryAuthority, ResizeVisualCommit,
    ResizeVisualCommitTracker, decide_admission_recovery_extent,
    merge_unrequested_layout_observation, project_authority_batch_onto_layout,
};
use crate::session_actions::{SessionLaunchIntent, SessionLaunchQueue, SessionLaunchQueueOutcome};
use crate::session_control::{SESSION_CONTROL_CAPACITY, SessionControlQueue};
use crate::session_keyboard::{
    PhysicalKeyboardCoverage, RuntimeDeadlineKeyDrain, RuntimeDeadlineKeyDrainDecision,
    SESSION_CLIENT_PRESSED_KEY_CAPACITY, SessionClientKeyState, SessionClientPressedKey,
    VirtualTerminalChordAction, VirtualTerminalChordState,
};
use crate::session_shutdown::{
    SessionLogoutDrainDecision, SessionLogoutDrainState, SessionQuiescence,
    SessionQuiescenceDecision, SessionQuiescenceSnapshot, session_logout_drain_decision,
};
use crate::session_startup::{
    SessionStartupEvent, SessionStartupReadiness, reduce_session_startup,
};
use sophia_backend_live::{
    ClassicHardwareCursorUpdate, LiveProductionAuthorityBatch, LiveProductionCpuScene,
    LiveProductionCursorPresentation, LiveProductionCycleRequest, LiveProductionDmaBufRegistration,
    LiveProductionFenceRegistration, LiveProductionNativeScanout, LiveProductionNativeSuspendError,
    LiveProductionRetiredPresent, LiveProductionVisualRuntime,
};
use sophia_engine::{
    ApplicationRouteLeaseCandidate, ApplicationRouteLeasePhase, ApplicationRouteLeaseState,
    ApplicationRouteScope, FocusedInputRoute, InputFocusDecision, InputFocusState, KeyRepeatConfig,
    KeyRepeatState, KeyRepeatTarget, KeyboardFocusHandoffState, LayoutEpochCoordinator,
    NonBlockingInputPoller, OutputFrameServiceRequest, OutputNativeFramePhase,
    PointerFocusHandoffState, WmShortcutRouter,
};
use sophia_protocol::AuthorityPresentCompletionMode;
use sophia_protocol::{
    AuthorityClientControlAck, AuthorityClientControlCommand, AuthorityClientInputDelivery,
    AuthorityControlCommand, AuthorityControlKind, AuthorityInputDeliveryOutcome,
    AuthorityServiceCommand,
};
use sophia_protocol::{
    AuthorityInputDeliveryId, AuthorityRouteLeaseRelease, AuthorityRouteLeaseUpdate,
    AuthorityRouteLeaseUpdateKind, AuthorityRoutedInput, AuthorityRoutedInputMode,
};
use sophia_protocol::{
    ClientAdmissionContext, DeviceId, NamespaceCapabilities, NamespaceId, NamespaceProfile, Point,
    SeatId, SessionApplicationId, WmActionId, WmSessionAction,
};
use sophia_runtime::NamespaceRegistry;
use sophia_x_authority::{
    XServerFrontendAdmissionError, XServerFrontendAdmissionPolicy, XServerFrontendAdmissionRequest,
    XServerFrontendAllocatedPixmap, XServerFrontendConfig, XServerFrontendPixmapAllocation,
    XServerFrontendPixmapAllocationError, XServerFrontendPixmapAllocator,
    XServerFrontendRenderDeviceError, XServerFrontendRenderDeviceProvider,
    XServerFrontendRouteBroker, XServerFrontendRouteCapacities, XServerFrontendSetupAuthorization,
    run_x_server_frontend_routed_until_stopped,
};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::io::{Read, Write};
use std::num::NonZeroUsize;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::os::unix::process::CommandExt;
use std::process::{Child, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

mod agent_access;
mod application_cursor;
mod application_launches;
mod background;
mod developer_launches;
mod passphrase;
mod profile_watch;
use developer_launches::LiveDeveloperLaunches;
mod authority_file;
mod component_catalog;
use application_launches::{ApplicationLaunchTurn, LiveApplicationLaunches};
mod component_lifecycle;
mod component_service;
mod cpu_visual_progress;
pub(crate) mod direct_cursor_proof;
pub(crate) mod direct_overlay_proof;
pub(super) mod input_guard;
mod metadata_broker;
pub(crate) mod metadata_shell;
mod socket_directories;
mod startup_barrier;
use cpu_visual_progress::{CpuVisualProgress, presented_logical_checksum};
use metadata_shell::live_shell_activation_surfaces;
mod held_command;
mod lock_activity_proof;
mod lock_authenticator;
mod lock_focus;
mod lock_provider;
mod locked_commands;
mod native_retirement;
mod native_session_evidence;
mod open_question;
mod output_realization;
mod output_replacement;
mod output_startup_activation;
mod owner_wake;
mod present_clock;
mod service_content;
mod service_provider;
mod service_wait_components;
mod supervisor_exit_wait;
use owner_wake::OwnerWake;
mod session_sender;
use session_sender::SessionSender;
mod visual_progress;
use native_session_evidence::{NativeEvidenceSnapshot, NativeSessionEvidence};
mod policy_transport_worker;
#[path = "../tests/headless-wm/linux.rs"]
mod private_linux_wm;
mod process_supervision;
mod proof_artifacts;
mod render_devices;
mod shutdown;
mod startup_readiness;
mod x_frontend;
#[cfg(all(test, unix))]
pub(crate) use x_frontend::portal::LiveSelectionPolicy;

use authority_file::{LiveXAuthorityFile, fill_session_random};
use metadata_broker::LiveMetadataBroker;
use metadata_shell::{LiveMetadataShell, LiveMetadataShellPoll};
use native_retirement::{
    NativePresentEvidence, NativePresentRecording, NativePresentRetirementObservation,
    correlate_physical_input_page_flip, record_discarded_presents,
    record_native_present_retirement, record_native_software_present_retirement,
};
use policy_transport_worker::{
    PolicyTransportCommand, PolicyTransportEvent, PolicyTransportWorker,
};
use process_supervision::{
    ManagedSessionChild, SessionProcessGuard, managed_child_exit_is_nonfatal, spawn_catalog_child,
};
use proof_artifacts::{LiveClientStdoutCapture, LiveInputProofResult};
use shutdown::{
    AuthorityIngressState, AuthorityWorkWait, coordinator_transaction,
    drain_queued_authority_batches, observe_authority_ingress, stop_frontend_intake,
    take_authority_work,
};
use startup_readiness::{
    StartupHeadRequirement, StartupSurfacePresentationEvidence, all_startup_outputs_presented,
    independent_native_output_presented, logical_startup_output_progress,
    logical_synchronous_modeset_records, native_session_exported_pixels, rects_intersect,
    startup_native_recovery_reason, startup_output_evidence, startup_submission_requirement,
    startup_surface_visual_detail,
};
use x_frontend::LiveXAdmissionPolicy;
use x_frontend::service::FrontendService;
include!("live_session/config.rs");
include!("live_session/input.rs");
include!("live_session/input_capacity.rs");
include!("live_session/client_keys.rs");
include!("live_session/policy.rs");
include!("live_session/input_regions.rs");
mod demo_window;
mod window_allocation;
mod window_images;
include!("live_session/presentation.rs");
include!("live_session/startup.rs");
include!("live_session/wm.rs");
include!("live_session/control.rs");
include!("live_session/inspection.rs");

const SESSION_AUTHORITY_CAPACITY: usize = 256;
const SESSION_KEY_CAPACITY: usize = 64;
// One accepted Present can emit independent Complete and Idle records. Size
// protocol transport from authority work, not from the smaller input queue.
const SESSION_PRESENT_PROTOCOL_CAPACITY: usize = SESSION_AUTHORITY_CAPACITY * 2;
const SESSION_INPUT_QUIET_MSEC: u64 = 500;
const SESSION_PHYSICAL_SEQUENCE_TIMEOUT_MSEC: u64 = 15_000;
const SESSION_PHYSICAL_PIXEL_TIMEOUT_MSEC: u64 = 5_000;
const SESSION_COMPLETION_TIMEOUT_MSEC: u64 = 5_000;
const SESSION_POLICY_RESPONSE_TIMEOUT_MSEC: u64 = 4_000;
const SESSION_APP_ADMISSION_TIMEOUT_MSEC: u64 = 12_000;
const SESSION_INPUT_DELIVERY_TIMEOUT_MSEC: u64 = 1_000;
const SESSION_QUIESCENCE_TIMEOUT_MSEC: u64 = 2_000;
const SESSION_SEAT_RAW: u64 = 1;
const SESSION_KEYBOARD_DEVICE_RAW: u64 = 1;
const SESSION_POINTER_DEVICE_RAW: u64 = 2;
/// The device synthetic XTEST input is attributed to. Never the keyboard or
/// pointer above: evidence must be able to say which events a hand produced.
const SESSION_XTEST_DEVICE_RAW: u64 = 3;
/// The approved steps of an agent in a demo window.
const SESSION_DEMO_DEVICE_RAW: u64 = 4;
const PRIMARY_INPUT_PROOF_SCRIPT: &str = r#"printf 'type %s then Return: ' "$1"; IFS= read -r line; umask 077; printf '%s' "$line" > "$2"; printf '\nreceived:%s\n' "$line"; sleep 300"#;
const SECONDARY_POINTER_WITNESS_SCRIPT: &str = r#"saved=$(stty -g); stty raw -echo; printf '\033[?1000h\033[?1006hPointer witness: click here\r\n'; dd bs=1 count=1 >/dev/null 2>&1; printf '\033[?1000l\033[?1006l'; stty "$saved"; printf 'Pointer input received\n'; sleep 300"#;
static NEXT_SESSION_GENERATION: AtomicU64 = AtomicU64::new(1);
static NEXT_POLICY_OPERATION_ISSUER: AtomicU64 = AtomicU64::new(1);

enum SessionPhysicalInput {
    Threaded(sophia_backend_live::ThreadedNativeLibinputEventPoller),
}

impl NonBlockingInputPoller for SessionPhysicalInput {
    fn poll_ready(&mut self) -> std::io::Result<Vec<sophia_protocol::InputEventPacket>> {
        match self {
            Self::Threaded(poller) => poller.poll_ready(),
        }
    }
}

impl SessionPhysicalInput {
    /// The devices that no program made, as far as the host can tell.
    fn hardware(&self) -> BTreeSet<DeviceId> {
        let Self::Threaded(poller) = self;
        let hardware = sophia_protocol::DeviceOrigin::Hardware;
        let devices = poller.device_inventory().into_iter();
        devices
            .filter(|record| record.origin == hardware)
            .map(|record| record.device)
            .collect()
    }

    fn stats(&self) -> sophia_backend_live::ThreadedNativeInputStats {
        match self {
            Self::Threaded(poller) => poller.stats(),
        }
    }

    fn policy_report(&self) -> sophia_backend_live::NativeLibinputPolicyReport {
        match self {
            Self::Threaded(poller) => poller.policy_report(),
        }
    }

    fn drain_event_timings(&mut self) -> Vec<sophia_backend_live::ThreadedNativeInputEventTiming> {
        match self {
            Self::Threaded(poller) => poller.drain_event_timings(),
        }
    }

    fn take_acquisition_saturation(&mut self) -> Option<sophia_protocol::CapacitySaturationReport> {
        match self {
            Self::Threaded(poller) => poller.take_acquisition_saturation(),
        }
    }
}

/// The one DRM device every enabled output in a plan is driven by, if there is one.
///
/// An atomic request reaches exactly one device, so a topology spanning two cards
/// cannot be validated as a unit. Returning `None` for that case keeps startup from
/// validating a fragment and reporting the answer as if it covered the desktop.
pub(super) fn plan_validation_device<'a>(
    scanout: &'a LiveProductionNativeScanout,
    plan: &NativeOutputActivationPlan,
) -> Option<&'a sophia_backend_live::RealAtomicScanoutCard> {
    let mut device: Option<&sophia_backend_live::RealAtomicScanoutCard> = None;
    for target in plan.targets() {
        if !target.requested().enabled {
            continue;
        }
        let card = scanout.card(scanout.primary_head_index(target.output())?);
        match device {
            Some(existing) if !std::ptr::eq(existing, card) => return None,
            Some(_) => {}
            None => device = Some(card),
        }
    }
    device
}

/// Opens physical input and attaches the owner's wake. Every opening goes
/// through here, replacements included, so no poller can publish into a
/// queue the owner sleeps past.
/// The owner turn's cursor from one pointer reading: the cursor plane when a
/// native scanout owns the outputs, else the software cursor at `position`.
/// The combined row's turn snapshot takes the same rule and reading (G3-5b).
pub(crate) fn turn_cursor_presentation(
    native: bool,
    position: Option<sophia_protocol::Point>,
) -> LiveProductionCursorPresentation {
    if native {
        LiveProductionCursorPresentation::HardwarePlane
    } else {
        LiveProductionCursorPresentation::Software(position)
    }
}

fn open_session_physical_input(
    config: &PersistentXtermSessionConfig,
    device_map: sophia_backend_live::NativeLibinputDeviceMap,
    seat_opener: Option<sophia_backend_live::LiveSeatDeviceOpener>,
    owner_wake: &sophia_wake::Notifier,
) -> Result<Option<SessionPhysicalInput>, Box<dyn std::error::Error>> {
    let input = open_unattached_session_physical_input(config, device_map, seat_opener)?;
    if let Some(SessionPhysicalInput::Threaded(poller)) = input.as_ref() {
        poller.set_owner_wake(owner_wake.clone());
    }
    Ok(input)
}

fn open_unattached_session_physical_input(
    config: &PersistentXtermSessionConfig,
    device_map: sophia_backend_live::NativeLibinputDeviceMap,
    seat_opener: Option<sophia_backend_live::LiveSeatDeviceOpener>,
) -> Result<Option<SessionPhysicalInput>, Box<dyn std::error::Error>> {
    if !config.input_devices.is_empty() {
        return Ok(Some(SessionPhysicalInput::Threaded(
            sophia_backend_live::open_threaded_native_libinput_path_poller_with_pointer_policy(
                &config.input_devices,
                device_map,
                64,
                256,
                config.native_pointer_policy(),
            )?,
        )));
    }
    config
        .input_seat
        .as_deref()
        .map(|seat_name| {
            if let Some(opener) = seat_opener {
                sophia_backend_live::open_threaded_native_libinput_udev_poller_with_seat_and_pointer_policy(
                    seat_name,
                    device_map,
                    64,
                    256,
                    opener,
                    config.native_pointer_policy(),
                )
            } else {
                sophia_backend_live::open_threaded_native_libinput_udev_poller_with_pointer_policy(
                    seat_name,
                    device_map,
                    64,
                    256,
                    config.native_pointer_policy(),
                )
            }
            .map(SessionPhysicalInput::Threaded)
            .map_err(|error| error.into())
        })
        .transpose()
}

include!("live_session/run.rs");
include!("live_session/startup_profiles.rs");

include!("live_session/owner_loop/pointer_evidence.rs");
include!("live_session/owner_loop/resource_samples.rs");
include!("live_session/owner_loop_state.rs");
include!("live_session/output_topology_owner.rs");
include!("live_session/owner_loop.rs");

#[path = "../tests/support/live_session.rs"]
pub(crate) mod tests;

include!("live_session/cpu_surface_sample.rs");
