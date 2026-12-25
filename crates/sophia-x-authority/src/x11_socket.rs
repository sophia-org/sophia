#[cfg(all(unix, not(target_os = "macos")))]
use std::io::IoSliceMut;
#[cfg(unix)]
use std::net::Shutdown;
#[cfg(unix)]
use std::os::unix::fs::{FileTypeExt, PermissionsExt};
#[cfg(unix)]
use std::os::unix::net::{UnixListener, UnixStream};
#[cfg(all(unix, test))]
use std::sync::mpsc::channel;
#[cfg(unix)]
use std::sync::mpsc::{
    Receiver, RecvTimeoutError, Sender, SyncSender, TryRecvError, TrySendError, sync_channel,
};
#[cfg(unix)]
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    io::{ErrorKind, IoSlice, Read, Write},
    mem::MaybeUninit,
    num::NonZeroUsize,
    os::fd::{AsFd, OwnedFd},
    panic::{AssertUnwindSafe, catch_unwind},
    path::Path,
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, AtomicU16, AtomicU64, AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

#[cfg(unix)]
use crate::connection_wait::{ConnectionNotifier, ConnectionWait, ConnectionWake};
#[cfg(unix)]
use crate::{
    AuthorityClientControlAck, AuthorityClientControlCommand, AuthorityClientId,
    AuthorityClientInputDelivery, AuthorityClientMetadataCandidate, AuthorityControlAck,
    AuthorityControlCommand, AuthorityControlKind, AuthorityControlOutcome,
    AuthorityInputDeliveryId, AuthorityInputDeliveryOutcome, AuthorityObservedTransactionBatch,
    AuthorityPresentCompletionMode, AuthorityPresentSubmission, AuthorityRouteLeaseRelease,
    AuthorityRouteLeaseUpdate, AuthorityRouteLeaseUpdateKind, AuthorityRoutedInput,
    AuthorityRoutedInputMode, AuthorityRoutedInputOrigin, AuthoritySurfaceRouteObservation,
    ControlDependentRefusal, X_ATOM_NAME_NET_WM_STRUT, X_ATOM_NAME_NET_WM_STRUT_PARTIAL,
    X_ATOM_NAME_WM_DELETE_WINDOW, X_ATOM_NAME_WM_PROTOCOLS, X_SETUP_CLIENT_PREFIX_LEN,
    X_SETUP_DEFAULT_RESOURCE_ID_MASK, X_SETUP_DEFAULT_ROOT, X11DispatchObservation,
    X11ObservedDispatchFailure, X11ObservedRequestStage, XAtomTable, XAuthorityBackpressureFailure,
    XAuthorityBackpressureTelemetry, XAuthorityBackpressureTelemetryKind,
    XAuthorityClientInputEvent, XAuthorityDri3FenceImport, XAuthorityDri3PixmapImport,
    XAuthorityInputEvent, XAuthorityKeyEvent, XAuthorityOrderedDelivery, XAuthorityPointerEvent,
    XAuthorityPointerEventKind, XAuthorityResponsePacket, XAuthorityRuntime,
    XAuthorityServedConnection, XByteOrder, XClientEvent, XDispatchContext, XDispatchResult,
    XPropertyTable, XRasterFallbackCause, XResourceId, XServerFrontendAdmissionError,
    XServerFrontendAdmissionPolicy, XServerFrontendAdmissionRequest, XServerFrontendConfig,
    XServerFrontendPeerCredentials, XServerFrontendPixmapAllocator,
    XServerFrontendRenderDeviceError, XServerFrontendRenderDeviceProvider,
    XServerFrontendRouteError, XServerFrontendServiceCommand, XServerFrontendSetupAuthorization,
    XSetupFailure, XSetupRequest, XSetupSuccess, XWireClientContext,
    apply_engine_presentation_state, decode_x11_core_request, dispatch_x11_parse_error,
    encode_x_client_event, encode_x11_setup_failure, encode_x11_setup_success,
    parse_x11_setup_request, try_emit_x_authority_observation, x_output_reservations_for_window,
    x11_setup_request_total_len,
};
#[cfg(all(unix, test))]
use sophia_protocol::RoutedInputRequest;
#[cfg(unix)]
use sophia_protocol::{
    ClientAdmissionContext, ClientAdmissionId, InputEventKind, MetadataDisclosureRule, NamespaceId,
    Rect, SeatId, Size, SurfaceId, SurfaceOutputReservations, TransactionId,
};

include!("x11_socket/routing/broker.rs");
#[cfg(unix)]
#[path = "x11_socket/routing/window_input.rs"]
mod window_input;
#[cfg(unix)]
pub use window_input::{
    XOffscreenWindows, XWindowIngress, XWindowInput, XWindowRefusal, XWindowTicket,
};
#[cfg(unix)]
include!("x11_socket/routing/present_clock.rs");
include!("x11_socket/routing/private_admission.rs");
include!("x11_socket/routing/control_transition.rs");
include!("x11_socket/routing/private_producer_surface.rs");
include!("x11_socket/routing/private_shutdown.rs");
include!("x11_socket/routing/private_authority.rs");
include!("x11_socket/routing/private_item_credit.rs");
include!("x11_socket/routing/private_participant.rs");
include!("x11_socket/routing/private_lifecycle.rs");
include!("x11_socket/routing/private_records.rs");
include!("x11_socket/routing/private_execution.rs");
include!("x11_socket/routing/private_execution_pointer.rs");
include!("x11_socket/routing/private_execution_key.rs");
include!("x11_socket/routing/private_execution_transient.rs");
include!("x11_socket/routing/private_execution_notes.rs");
include!("x11_socket/routing/private_runner.rs");
include!("x11_socket/routing/private_runner_accounting.rs");
include!("x11_socket/routing/private_execution_lifetime.rs");
include!("x11_socket/routing/private_custody_snapshot.rs");
include!("x11_socket/routing/private_request_barrier.rs");
include!("x11_socket/routing/routed_xtest_injector.rs");
include!("x11_socket/routing/routed_completion.rs");
include!("x11_socket/routing/private_terminal_departed.rs");
include!("x11_socket/routing/private_delivery_observer.rs");
include!("x11_socket/routing/private_native_cleanup_receipt.rs");
include!("x11_socket/routing/private_applied_state.rs");
include!("x11_socket/routing/private_applied_keyboard.rs");
include!("x11_socket/routing/private_applied_registry.rs");
include!("x11_socket/routing/private_endpoint.rs");
include!("x11_socket/routing/private_handover_gate.rs");
include!("x11_socket/routing/private_attention.rs");
include!("x11_socket/routing/private_startup.rs");
include!("x11_socket/routing/private_worker_body.rs");
include!("x11_socket/routing/private_evidence_custody.rs");
include!("x11_socket/routing/private_service_owner.rs");
include!("x11_socket/routing/private_producer_port.rs");
include!("x11_socket/routing/private_control_context.rs");
include!("x11_socket/routing/private_cleanup_record.rs");
include!("x11_socket/routing/private_departure_arbitration.rs");
include!("x11_socket/routing/private_destruction.rs");
include!("x11_socket/routing/private_worker_attachment.rs");
include!("x11_socket/routing/private_deferred_cleanup.rs");
include!("x11_socket/routing/private_number_custody.rs");
include!("x11_socket/routing/private_worker_join.rs");
include!("x11_socket/routing/private_fence_record.rs");
include!("x11_socket/routing/private_maintenance_identity.rs");
include!("x11_socket/routing/private_maintenance_commitment.rs");
include!("x11_socket/routing/private_retained_drive.rs");
include!("x11_socket/routing/private_terminal_drive.rs");
include!("x11_socket/routing/private_terminal_requests.rs");
include!("x11_socket/routing/private_live_recipient.rs");
include!("x11_socket/routing/private_terminal_reconcile.rs");
include!("x11_socket/routing/private_terminal_recipient.rs");
include!("x11_socket/routing/private_terminal_dependency.rs");
include!("x11_socket/routing/private_live_native_disposal.rs");
include!("x11_socket/routing/private_invocation_completion.rs");
include!("x11_socket/routing/private_maintenance_scheduler.rs");
include!("x11_socket/routing/private_focus_runtime.rs");
include!("x11_socket/routing/private_native.rs");
include!("x11_socket/routing/private_native_custody.rs");
#[cfg(unix)]
#[allow(unused_imports)] // Ordered queue integration takes this sealed payload.
pub(crate) use private_native::PrivateOrderedEmission;
include!("x11_socket/routing/private_terminal.rs");
include!("x11_socket/routing/private_terminal_native.rs");
include!("x11_socket/routing/private_shared_activation.rs");
include!("x11_socket/routing/private_transient_inventory.rs");
include!("x11_socket/routing/private_inventory.rs");
include!("x11_socket/routing/private_frozen.rs");
include!("x11_socket/routing/private_settlement.rs");
include!("x11_socket/routing/private_settlement_failed.rs");
include!("x11_socket/routing/private_ordered_home.rs");
include!("x11_socket/routing/private_ordered_continuation.rs");
include!("x11_socket/routing/private_ordered_lease.rs");
include!("x11_socket/routing/private_internal_credit.rs");
include!("x11_socket/routing/private_retained_reading.rs");
include!("x11_socket/routing/private_settlement_handle.rs");
include!("x11_socket/routing/private_settlement_ownership.rs");
include!("x11_socket/routing/control_completion.rs");
include!("x11_socket/routing/control_executors.rs");
include!("x11_socket/routing/control_progress.rs");
include!("x11_socket/routing/control_dependents.rs");
include!("x11_socket/routing/control_publication.rs");
include!("x11_socket/routing/recovery_completion.rs");
include!("x11_socket/routing/recovery.rs");
include!("x11_socket/routing/recovery_connection.rs");
include!("x11_socket/routing/focus.rs");
include!("x11_socket/routing/registry.rs");
include!("x11_socket/routing/route_lease_outbox.rs");
include!("x11_socket/routing/subscriptions.rs");
include!("x11_socket/routing/input_watermark.rs");
include!("x11_socket/routing/selection_subscriptions.rs");
include!("x11_socket/routing/cursor_subscriptions.rs");
include!("x11_socket/routing/keyboard.rs");
include!("x11_socket/routing/ordered_codec.rs");
include!("x11_socket/routing/input.rs");
include!("x11_socket/frontend/service.rs");
include!("x11_socket/frontend/listeners.rs");
include!("x11_socket/frontend/clipboard.rs");
include!("x11_socket/frontend/clipboard_recipient_incr.rs");
include!("x11_socket/frontend/setup.rs");
include!("x11_socket/state.rs");
include!("x11_socket/device_bundles.rs");
include!("x11_socket/connection/raster_telemetry.rs");
include!("x11_socket/connection/server.rs");
include!("x11_socket/connection/private_service_order.rs");
include!("x11_socket/connection/private_service.rs");
#[cfg(unix)]
include!("x11_socket/connection/timed_present.rs");
include!("x11_socket/connection/protocol_routing.rs");
include!("x11_socket/connection/clipboard_capture.rs");
include!("x11_socket/connection/xdnd.rs");
include!("x11_socket/connection/clipboard_recipient.rs");
include!("x11_socket/connection/colormap_routing.rs");
include!("x11_socket/connection/lifetime.rs");
include!("x11_socket/connection/pixmap_publication.rs");
include!("x11_socket/connection/xtest.rs");
include!("x11_socket/connection/dispatch.rs");
include!("x11_socket/connection/event_state.rs");
include!("x11_socket/connection/focus.rs");
include!("x11_socket/connection/writers.rs");
include!("x11_socket/connection/control_writer.rs");
include!("x11_socket/connection/private_control_source.rs");
include!("x11_socket/routing/private_control_cleanup.rs");
include!("x11_socket/routing/private_control_protocol.rs");

#[cfg(unix)]
const X11_CLIENT_RESOURCE_RANGE_SIZE: u32 = X_SETUP_DEFAULT_RESOURCE_ID_MASK + 1;
#[cfg(unix)]
const X11_MAX_CLIENT_RESOURCE_RANGES: u16 = (u32::MAX / X11_CLIENT_RESOURCE_RANGE_SIZE) as u16;
#[cfg(unix)]
/// One ordered X11 socket write and the descriptors attached to its first byte.
///
/// Protocol dispatch remains byte-only and data-oriented. Native descriptor
/// ownership starts at this Unix-socket boundary and ends after the record is
/// sent or rejected, so descriptors cannot leak into authority runtime state.
#[cfg(unix)]
#[derive(Debug)]
pub struct X11SocketOutputRecord {
    bytes: Vec<u8>,
    fds: Vec<OwnedFd>,
}

#[cfg(unix)]
impl X11SocketOutputRecord {
    pub fn new(bytes: Vec<u8>, fds: Vec<OwnedFd>) -> Result<Self, X11SetupSocketError> {
        if bytes.is_empty() {
            return Err(X11SetupSocketError::new(
                "X11 socket output record cannot be empty",
            ));
        }
        if fds.len() > sophia_protocol::DMA_BUF_MAX_PLANES {
            return Err(X11SetupSocketError::new(format!(
                "X11 socket output record carried {} file descriptors; maximum is {}",
                fds.len(),
                sophia_protocol::DMA_BUF_MAX_PLANES,
            )));
        }
        Ok(Self { bytes, fds })
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub fn fd_count(&self) -> usize {
        self.fds.len()
    }
}

#[cfg(unix)]
impl TryFrom<Vec<u8>> for X11SocketOutputRecord {
    type Error = X11SetupSocketError;

    fn try_from(bytes: Vec<u8>) -> Result<Self, Self::Error> {
        Self::new(bytes, Vec::new())
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct X11SetupSocketError {
    message: String,
    client_disconnect: bool,
    client_failure: bool,
    service_shutdown: bool,
}

impl X11SetupSocketError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            client_disconnect: false,
            client_failure: false,
            service_shutdown: false,
        }
    }

    fn client_disconnect(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            client_disconnect: true,
            client_failure: false,
            service_shutdown: false,
        }
    }

    fn client_failure(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            client_disconnect: false,
            client_failure: true,
            service_shutdown: false,
        }
    }

    fn service_shutdown(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            client_disconnect: false,
            client_failure: false,
            service_shutdown: true,
        }
    }

    fn with_cleanup_failures(mut self, failures: Vec<String>) -> Self {
        if !failures.is_empty() {
            self.message.push_str("; frontend cleanup failures: ");
            self.message.push_str(&failures.join("; "));
        }
        self
    }
}

impl core::fmt::Display for X11SetupSocketError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for X11SetupSocketError {}

/// The setup allocation retained for one connected X11 client.
///
/// The range is a connection lease, not a namespace boundary: in a classic
/// shared-X session other trusted clients may still reference a resource after
/// its creator made it. It is retained so disconnect cleanup can reclaim only
/// resources whose XIDs this client was allowed to create.
#[cfg(unix)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct XServerFrontendClientLease {
    client: AuthorityClientId,
    resource_id_range: crate::XWireClientResourceRange,
    /// What becomes of the range when the connection ends: destroyed, or
    /// retained until a KillClient names it (SetCloseDownMode).
    close_down_mode: crate::XCloseDownMode,
}

/// A departed client's resource range kept alive by its close-down mode,
/// freed by a KillClient naming one of its resources, or, when temporary,
/// by KillClient AllTemporary. Ranges are never reused, so a retained one is
/// unambiguous.
#[cfg(unix)]
#[derive(Clone, Debug, Eq, PartialEq)]
struct XRetainedClientRange {
    client: AuthorityClientId,
    namespace: NamespaceId,
    range: crate::XWireClientResourceRange,
    temporary: bool,
}

#[cfg(all(unix, target_os = "linux"))]
fn x11_peer_credentials(
    stream: &UnixStream,
) -> Result<Option<XServerFrontendPeerCredentials>, X11SetupSocketError> {
    let credentials = rustix::net::sockopt::socket_peercred(stream).map_err(|error| {
        X11SetupSocketError::new(format!("failed to read X11 peer credentials: {error}"))
    })?;
    let process_id = u32::try_from(credentials.pid.as_raw_pid()).map_err(|_| {
        X11SetupSocketError::new("X11 peer process ID is outside the supported range")
    })?;
    Ok(Some(XServerFrontendPeerCredentials {
        process_start_time: sophia_linux_peer::socket_peer_start_time(
            std::os::fd::AsFd::as_fd(stream),
            process_id,
        )
        .ok(),
        process_id,
        user_id: credentials.uid.as_raw(),
        group_id: credentials.gid.as_raw(),
    }))
}

#[cfg(target_os = "macos")]
mod darwin_io;
#[cfg(all(test, target_os = "macos"))]
#[path = "../tests/support/darwin_io.rs"]
mod darwin_io_tests;
#[cfg(target_os = "macos")]
mod darwin_peer;
#[cfg(target_os = "macos")]
pub use darwin_io::read_x11_core_request;
#[cfg(target_os = "macos")]
use darwin_peer::x11_peer_credentials;

#[cfg(all(unix, not(any(target_os = "linux", target_os = "macos"))))]
fn x11_peer_credentials(
    _stream: &UnixStream,
) -> Result<Option<XServerFrontendPeerCredentials>, X11SetupSocketError> {
    Ok(None)
}

#[cfg(unix)]
struct XServerFrontendAdmissionLease {
    policy: Arc<dyn XServerFrontendAdmissionPolicy>,
    context: Option<ClientAdmissionContext>,
}

#[cfg(unix)]
impl XServerFrontendAdmissionLease {
    fn new(
        policy: Arc<dyn XServerFrontendAdmissionPolicy>,
        context: ClientAdmissionContext,
    ) -> Self {
        Self {
            policy,
            context: Some(context),
        }
    }

    fn context(&self) -> ClientAdmissionContext {
        self.context
            .expect("active X11 admission lease must retain its context")
    }

    fn revoke(&mut self) -> Result<(), XServerFrontendAdmissionError> {
        let Some(context) = self.context.take() else {
            return Ok(());
        };
        self.policy.revoke(context)
    }
}

#[cfg(unix)]
impl Drop for XServerFrontendAdmissionLease {
    fn drop(&mut self) {
        let _ = self.revoke();
    }
}

/// A trace callback used by a bounded concurrent frontend worker.
/// Returns a receipt only after that authority observation has been enqueued.
/// Diagnostic-only observers return `None`, as do requests producing no batch.
#[cfg(unix)]
pub type X11CoreTraceObserver = dyn Fn(X11DispatchObservation) -> Result<Option<TransactionId>, X11SetupSocketError>
    + Send
    + Sync
    + 'static;

/// Receives value-free production backpressure transitions from routed workers.
#[cfg(unix)]
pub type XAuthorityBackpressureObserver =
    dyn Fn(XAuthorityBackpressureTelemetry) + Send + Sync + 'static;

#[cfg(unix)]
struct X11CoreClientWorkerCompletion {
    worker_id: u64,
    result: Result<(), X11SetupSocketError>,
}

#[cfg(unix)]
#[derive(Debug)]
struct X11CoreClientWorker {
    listener: crate::AuthorityListenerId,
    thread: std::thread::JoinHandle<()>,
    shutdown: UnixStream,
}

#[cfg(unix)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct X11CoreClientWorkerAdmission {
    worker_id: u64,
    admission: ClientAdmissionId,
}

fn is_x11_client_disconnect(error: &std::io::Error) -> bool {
    matches!(
        error.kind(),
        ErrorKind::BrokenPipe | ErrorKind::ConnectionReset | ErrorKind::UnexpectedEof
    )
}

// Only transport errors identifying a departed peer are connection-local.
// Locks, codecs and shared authority failures must retain their fatal class.
fn x11_peer_write_error(context: &str, error: std::io::Error) -> X11SetupSocketError {
    let message = format!("{context}: {error}");
    if is_x11_client_disconnect(&error) {
        X11SetupSocketError::client_disconnect(message)
    } else {
        X11SetupSocketError::new(message)
    }
}

#[path = "x11_socket/tests.rs"]
mod routing_tests;
include!("x11_socket/connection/observations.rs");
include!("x11_socket/connection/io.rs");
include!("x11_socket/connection/output_spill.rs");
#[cfg(not(target_os = "macos"))]
#[path = "../tests/support/present_layout_comparison.rs"]
mod present_layout_comparison_tests;

#[cfg(all(test, unix))]
#[path = "../tests/support/present_progress.rs"]
mod present_progress_tests;

#[cfg(all(test, unix))]
#[path = "x11_socket/tests/input_recovery.rs"]
mod input_recovery_tests;

#[cfg(unix)]
#[path = "x11_socket/routing/private_watchdog.rs"]
// The prepared runner owns this supervisor. Actual connection setup installs
// independent transports through its registrar; producers share its failure
// gate without acquiring the execution locks it supervises.
mod private_watchdog;
