use super::correlation::{LiveRendererFrameCorrelation, LiveRendererWorkerRequestId};
use super::discovery::PendingRenderedFrame;
use super::frame_slots::{
    LiveRendererFrameSlotMetrics, LiveRendererFrameSlotMetricsHandle, LiveRendererFrameSlotPool,
    LiveRendererFrameSlotToken,
};
use crate::api::*;
use sophia_renderer_live::{
    LiveMixedCompositionError, LiveNativePersistentRenderStats, LiveRendererImageId,
    LiveRendererImageSnapshot, LiveRendererScanoutBufferDescriptor,
    LiveRendererScanoutBufferExportDetail, LiveRendererScanoutBufferExportStatus,
    NativeFrameTargetSetId, NativeGbmOwnedScanoutBuffer, NativeGbmOwnedScanoutBufferExportReport,
    NativeGbmRenderedScanoutContext, NativeGbmRenderedScanoutContextStatus, NativeGlIdentityState,
};
use std::io;
use std::os::fd::AsFd;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{
    Receiver, RecvTimeoutError, SyncSender, TryRecvError, TrySendError, sync_channel,
};
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

pub(crate) type CaptureReservation =
    Arc<std::sync::Mutex<Option<sophia_renderer_live::LiveSnapshotReservation>>>;

#[cfg(feature = "experimental-combined-frame-job")]
mod combined;
#[cfg(feature = "experimental-combined-frame-job")]
pub(crate) use combined::{COMBINED_REQUEST, CombinedFacade, CombinedPlaceholder};
#[cfg(feature = "experimental-combined-frame-job")]
pub use combined::{
    CombinedAcceptRefusal, CombinedDisposition, CombinedRenderPlan, CombinedRenderResult,
    CombinedSettleRefused, LiveRendererCombinedWorkerMetrics,
};
mod head_imports;
mod lifecycle;
mod maintenance;
#[cfg(feature = "experimental-shell-capture")]
mod shell_capture;

#[cfg(feature = "experimental-shell-capture")]
type CaptureInstallReceiver = Receiver<
    io::Result<(
        sophia_renderer_live::LiveShellCaptureInbox,
        sophia_renderer_live::LiveShellCaptureFacts,
    )>,
>;
#[cfg(any(
    feature = "experimental-shell-capture",
    feature = "experimental-combined-frame-job"
))]
type CommandSender = sophia_wake::SignalSender<WorkerCommand>;
#[cfg(not(any(
    feature = "experimental-shell-capture",
    feature = "experimental-combined-frame-job"
)))]
type CommandSender = SyncSender<WorkerCommand>;

fn wrap_commands(sender: SyncSender<WorkerCommand>, control: &WorkerControl) -> CommandSender {
    #[cfg(any(
        feature = "experimental-shell-capture",
        feature = "experimental-combined-frame-job"
    ))]
    {
        sophia_wake::SignalSender::new(sender, control.command_wake.clone())
    }
    #[cfg(not(any(
        feature = "experimental-shell-capture",
        feature = "experimental-combined-frame-job"
    )))]
    {
        let _ = control;
        sender
    }
}
mod shutdown;
use lifecycle::{DeviceIdentity, OutputClaim, WorkerControl, WorkerRegistry, WorkerThread};

const WORKER_COMMAND_CAPACITY: usize = 32;
const WORKER_RESULT_CAPACITY: usize = 2;
const WORKER_FREE_CPU_BUFFER_CAPACITY: usize = 3;
pub const LIVE_RENDERER_WORKER_SOFT_STALL: Duration = Duration::from_millis(100);
pub const LIVE_RENDERER_WORKER_HARD_STALL: Duration = Duration::from_secs(1);
/// How long a hard-stalled render is waited for before the facade gives
/// the worker up (t186). A render a second late is a busy machine; one
/// that never returns within this bound is a worker that is gone.
pub const LIVE_RENDERER_WORKER_STALL_ABANDON: Duration = Duration::from_secs(10);
const WORKER_MAINTENANCE_TIMEOUT: Duration = Duration::from_secs(1);

pub(super) fn frame_correlation(
    frame: &PendingRenderedFrame,
    request: Option<LiveRendererWorkerRequestId>,
) -> LiveRendererFrameCorrelation {
    let (native, trace, direct_scanout) = match frame {
        PendingRenderedFrame::Mixed(frame, native) => {
            (*native, frame.trace, Some(frame.direct_scanout))
        }
        PendingRenderedFrame::Cpu { native, .. } => (*native, None, None),
        PendingRenderedFrame::DmaBuf(_) => (None, None, None),
    };
    LiveRendererFrameCorrelation {
        native,
        request,
        trace,
        direct_scanout,
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct LiveRendererWorkerLeaseId(u64);

/// Which output a command or result belongs to.
///
/// One worker serves every output of a device group, so identity can no
/// longer be inferred from position: with a request outstanding per output,
/// the next result on a shared channel is not necessarily the answer to the
/// one this caller asked. Every render, every release, and every reply names
/// its output instead.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct LiveRendererWorkerOutputKey(u64);

impl LiveRendererWorkerOutputKey {
    pub const fn from_raw(raw: u64) -> Self {
        Self(raw)
    }

    pub const fn raw(self) -> u64 {
        self.0
    }

    /// This output's private target slots inside the shared render context.
    pub const fn target_set(self) -> NativeFrameTargetSetId {
        NativeFrameTargetSetId::from_raw(self.0)
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct LiveRendererWorkerMetrics {
    pub requests: usize,
    pub completions: usize,
    pub failures: usize,
    /// Results that arrived on this output's channel naming another output.
    /// Structurally impossible; counted so the claim is evidence rather than
    /// an assertion nobody checks.
    pub result_misroutes: usize,
    pub soft_stalls: usize,
    pub hard_stalls: usize,
    /// Hard-stalled renders whose validated late result arrived, after
    /// which the facade took renders again (t186).
    pub stall_recoveries: usize,
    /// Hard-stalled renders that never returned within the abandon bound;
    /// each quarantined the facade (t186).
    pub stalls_abandoned: usize,
    pub release_enqueue_failures: usize,
    /// Combined frame-job Release sends refused by a full or closed queue,
    /// counted apart so the ordinary count keeps its meaning.
    pub combined_release_enqueue_failures: usize,
    /// Combined Release-cell transitions and cell state, apart from the above.
    #[cfg(feature = "experimental-combined-frame-job")]
    pub combined: LiveRendererCombinedWorkerMetrics,
    pub max_request_age: Duration,
    pub frame_slots: LiveRendererFrameSlotMetrics,
}

static NEXT_IMAGE_STORE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// The thread itself, and everything a device group shares.
///
/// One core serves every output of one DRM device: one EGL display, one GBM
/// device, one renderer-image store. Outputs attach to it and get a facade
/// each; the core outlives them and shuts the thread down when the last
/// reference goes.
pub struct NativeGbmRendererWorkerCore {
    image_store: u64,
    command_sender: CommandSender,
    _thread: std::sync::Mutex<WorkerThread>,
    control: Arc<WorkerControl>,
    inventory_replacement: std::sync::Mutex<Option<Receiver<io::Result<u64>>>>,
    #[cfg(feature = "experimental-shell-capture")]
    capture_install: std::sync::Mutex<Option<CaptureInstallReceiver>>,
    #[cfg(feature = "experimental-shell-capture")]
    capture_prepare: std::sync::Mutex<
        Option<Receiver<io::Result<sophia_renderer_live::LiveShellCaptureDestination>>>,
    >,
    release_enqueue_failures: Arc<AtomicUsize>,
}

impl NativeGbmRendererWorkerCore {
    pub fn spawn<D>(device: io::Result<D>) -> io::Result<Arc<Self>>
    where
        D: AsFd + Send + 'static,
    {
        Self::spawn_with_image_import_devices(device, Vec::new())
    }

    pub fn spawn_with_image_import_devices<D>(
        device: io::Result<D>,
        import_devices: Vec<std::os::fd::OwnedFd>,
    ) -> io::Result<Arc<Self>>
    where
        D: AsFd + Send + 'static,
    {
        if import_devices.len() > sophia_renderer_live::NATIVE_IMAGE_IMPORT_DEVICE_CAPACITY {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "renderer import device capacity exceeded",
            ));
        }
        let image_store = NEXT_IMAGE_STORE
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |value| {
                value.checked_add(1)
            })
            .map_err(|_| io::Error::other("renderer store identity exhausted"))?;
        let device = device?;
        let identity = DeviceIdentity::from_device(&device)?;
        let reservation = WorkerRegistry::shared().reserve(identity)?;
        let control = Arc::new(WorkerControl::default());
        let service_control = Arc::clone(&control);
        let (command_sender, command_receiver) = sync_channel(WORKER_COMMAND_CAPACITY);
        let command_sender = wrap_commands(command_sender, &control);
        let thread = reservation.start(|| {
            thread::Builder::new()
                .name("sophia-render-gpu".to_owned())
                .spawn(move || {
                    run_worker(
                        Ok(device),
                        import_devices,
                        command_receiver,
                        service_control,
                    )
                })
        })?;
        Ok(Arc::new(Self {
            image_store,
            command_sender,
            _thread: std::sync::Mutex::new(thread),
            control,
            inventory_replacement: std::sync::Mutex::new(None),
            #[cfg(feature = "experimental-shell-capture")]
            capture_install: std::sync::Mutex::new(None),
            #[cfg(feature = "experimental-shell-capture")]
            capture_prepare: std::sync::Mutex::new(None),
            release_enqueue_failures: Arc::new(AtomicUsize::new(0)),
        }))
    }

    /// Queue one inventory generation; the caller retains its original descriptors until acknowledged.
    pub fn request_image_import_device_replacement(
        &self,
        generation: u64,
        devices: Vec<std::os::fd::OwnedFd>,
    ) -> io::Result<()> {
        if devices.len() > sophia_renderer_live::NATIVE_IMAGE_IMPORT_DEVICE_CAPACITY {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "renderer import device capacity exceeded",
            ));
        }
        let mut pending = self
            .inventory_replacement
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if pending.is_some() {
            return Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                "renderer inventory replacement pending",
            ));
        }
        let (completion_sender, completion_receiver) = sync_channel(1);
        self.command_sender
            .try_send(WorkerCommand::ReplaceImageImportDevices {
                generation,
                devices,
                completion_sender,
            })
            .map_err(|error| match error {
                TrySendError::Full(_) => {
                    io::Error::new(io::ErrorKind::WouldBlock, "renderer command queue full")
                }
                TrySendError::Disconnected(_) => {
                    io::Error::new(io::ErrorKind::BrokenPipe, "renderer worker disconnected")
                }
            })?;
        *pending = Some(completion_receiver);
        Ok(())
    }

    /// Return the applied generation without waiting; a busy bridge reports WouldBlock for retry.
    pub fn poll_image_import_device_replacement(&self) -> io::Result<Option<u64>> {
        let mut pending = self
            .inventory_replacement
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let Some(receiver) = pending.as_ref() else {
            return Ok(None);
        };
        match receiver.try_recv() {
            Ok(result) => {
                *pending = None;
                result.map(Some)
            }
            Err(TryRecvError::Empty) => Ok(None),
            Err(TryRecvError::Disconnected) => {
                *pending = None;
                Err(io::Error::new(
                    io::ErrorKind::BrokenPipe,
                    "renderer inventory acknowledgement disconnected",
                ))
            }
        }
    }

    /// Attach one output. Its results come back on a channel of its own, which
    /// is what makes demultiplexing structural rather than a check performed
    /// after the fact.
    pub(super) fn attach(
        self: &Arc<Self>,
        output: LiveRendererWorkerOutputKey,
    ) -> NativeGbmRendererWorker {
        let (reply, result_receiver) = sync_channel(WORKER_RESULT_CAPACITY);
        let reply = sophia_wake::SignalSender::new(reply, self.control.result_wake.clone());
        let frame_slot_metrics = LiveRendererFrameSlotMetricsHandle::default();
        let claim = Arc::new(OutputClaim::default());
        // A refused registration quarantines its facade before it can render.
        let registered = self
            .command_sender
            .try_send(WorkerCommand::Register {
                output,
                reply,
                frame_slot_metrics: frame_slot_metrics.clone(),
                claim: Arc::clone(&claim),
            })
            .is_ok();
        NativeGbmRendererWorker {
            core: Arc::clone(self),
            output,
            claim,
            result_receiver,
            next_request_id: 1,
            #[cfg(all(
                feature = "experimental-panel-loan",
                target_os = "linux",
                target_pointer_width = "64",
                target_has_atomic = "64"
            ))]
            panel_expected: None,
            in_flight: None,
            discarded_release: None,
            combined_release: CombinedReleaseCell::Free,
            combined_receipt: CombinedReceipt::default(),
            #[cfg(feature = "experimental-combined-frame-job")]
            combined: None,
            context_status: None,
            persistent_render_stats: LiveNativePersistentRenderStats::default(),
            gl_identity: NativeGlIdentityState::Unobserved,
            head_imports: head_imports::HeadImportTrace::from_environment(),
            composition_nonzero_rgb_pixels: 0,
            frame_slot_metrics,
            metrics: LiveRendererWorkerMetrics::default(),
            quarantined: !registered,
            stalled: None,
        }
    }
}

impl Drop for NativeGbmRendererWorkerCore {
    fn drop(&mut self) {
        self.control.shutdown();
        let _ = self.command_sender.try_send(WorkerCommand::Shutdown);
    }
}

pub(super) struct NativeGbmRendererWorker {
    core: Arc<NativeGbmRendererWorkerCore>,
    claim: Arc<OutputClaim>,
    output: LiveRendererWorkerOutputKey,
    result_receiver: Receiver<WorkerResult>,
    next_request_id: u64,
    #[cfg(all(
        feature = "experimental-panel-loan",
        target_os = "linux",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    pub(super) panel_expected: Option<crate::LiveNativeFrameIdentity>,
    in_flight: Option<InFlightRequest>,
    discarded_release: Option<DiscardedWorkerLease>,
    /// Never shares a slot with `discarded_release` (FALLBACK.md step 1).
    combined_release: CombinedReleaseCell,
    combined_receipt: CombinedReceipt,
    #[cfg(feature = "experimental-combined-frame-job")]
    combined: Option<combined::FacadeRoute>,
    context_status: Option<NativeGbmRenderedScanoutContextStatus>,
    persistent_render_stats: LiveNativePersistentRenderStats,
    /// Merged from every reply, so a context the worker reopens cannot
    /// replace an identity an earlier context reported.
    gl_identity: NativeGlIdentityState,
    /// Proof-only per-head import records (t307), off by default.
    head_imports: head_imports::HeadImportTrace,
    composition_nonzero_rgb_pixels: usize,
    frame_slot_metrics: LiveRendererFrameSlotMetricsHandle,
    metrics: LiveRendererWorkerMetrics,
    quarantined: bool,
    /// A render the worker has not finished within the hard-stall bound
    /// (t186). While it is out nothing else is submitted, so its late result
    /// can never be assigned to another frame; when that result arrives it
    /// is released and the facade takes renders again. Only a render that
    /// never returns within `LIVE_RENDERER_WORKER_STALL_ABANDON` quarantines
    /// the facade.
    stalled: Option<StalledRequest>,
}

struct StalledRequest {
    since: Instant,
}

impl NativeGbmRendererWorker {
    pub fn request_image_import_device_replacement(
        &self,
        generation: u64,
        devices: Vec<std::os::fd::OwnedFd>,
    ) -> io::Result<()> {
        self.core
            .request_image_import_device_replacement(generation, devices)
    }

    pub fn poll_image_import_device_replacement(&self) -> io::Result<Option<u64>> {
        self.core.poll_image_import_device_replacement()
    }

    /// One worker owning its own thread, which is one output's worth of
    /// device state. This is what every head had before outputs could share a
    /// core, and it is what a session still gets when sharing is off.
    pub fn spawn<D>(device: io::Result<D>, output: LiveRendererWorkerOutputKey) -> io::Result<Self>
    where
        D: AsFd + Send + 'static,
    {
        Ok(NativeGbmRendererWorkerCore::spawn(device)?.attach(output))
    }

    pub const fn in_flight(&self) -> bool {
        self.in_flight.is_some() || self.stalled.is_some()
    }

    /// Attach the Session owner's wake once; later results ring it directly.
    pub(super) fn attach_owner_wake(&self, notifier: &sophia_wake::Notifier) {
        if !self.core.control.result_wake.attached() {
            self.core.control.result_wake.set(notifier.clone());
        }
    }

    pub(super) const fn output(&self) -> LiveRendererWorkerOutputKey {
        self.output
    }

    pub const fn in_flight_correlation(&self) -> Option<LiveRendererFrameCorrelation> {
        match &self.in_flight {
            Some(request) => Some(request.correlation),
            None => None,
        }
    }

    pub const fn context_status(&self) -> Option<NativeGbmRenderedScanoutContextStatus> {
        self.context_status
    }

    pub(super) fn image_store_identity(&self) -> u64 {
        self.core.image_store
    }

    pub(super) fn metrics_identity(&self) -> usize {
        Arc::as_ptr(&self.core) as usize
    }

    pub const fn persistent_render_stats(&self) -> LiveNativePersistentRenderStats {
        self.persistent_render_stats
    }

    pub fn gl_identity(&self) -> NativeGlIdentityState {
        self.gl_identity.clone()
    }

    pub const fn composition_nonzero_rgb_pixels(&self) -> usize {
        self.composition_nonzero_rgb_pixels
    }

    pub fn metrics(&self) -> LiveRendererWorkerMetrics {
        LiveRendererWorkerMetrics {
            release_enqueue_failures: self.core.release_enqueue_failures.load(Ordering::Relaxed),
            frame_slots: self.frame_slot_metrics.snapshot(),
            #[cfg(feature = "experimental-combined-frame-job")]
            combined: self.combined_metrics(),
            ..self.metrics
        }
    }

    pub(crate) fn submit(
        &mut self,
        target: LiveGbmEglFrameTargetRecord,
        frame: PendingRenderedFrame,
        preferred_modifiers: Vec<u64>,
        output_format: Option<sophia_renderer_live::LiveCompositionFormatRequest>,
    ) -> Result<(), LiveRendererScanoutBufferExportDetail> {
        self.submit_with_capture(target, frame, preferred_modifiers, output_format, false)
    }

    pub(crate) fn submit_with_capture(
        &mut self,
        target: LiveGbmEglFrameTargetRecord,
        frame: PendingRenderedFrame,
        preferred_modifiers: Vec<u64>,
        output_format: Option<sophia_renderer_live::LiveCompositionFormatRequest>,
        capture: bool,
    ) -> Result<(), LiveRendererScanoutBufferExportDetail> {
        let reservation = if capture {
            let reservation = sophia_renderer_live::LiveSnapshotReservation::for_image(
                target.size.width.try_into().unwrap_or(0),
                target.size.height.try_into().unwrap_or(0),
            )
            .ok_or(LiveRendererScanoutBufferExportDetail::ComposeRefused)?;
            Some(Arc::new(std::sync::Mutex::new(Some(reservation))))
        } else {
            None
        };
        self.submit_reserved_capture(
            target,
            frame,
            preferred_modifiers,
            output_format,
            reservation,
        )
    }

    pub(crate) fn submit_reserved_capture(
        &mut self,
        target: LiveGbmEglFrameTargetRecord,
        frame: PendingRenderedFrame,
        preferred_modifiers: Vec<u64>,
        output_format: Option<sophia_renderer_live::LiveCompositionFormatRequest>,
        reservation: Option<CaptureReservation>,
    ) -> Result<(), LiveRendererScanoutBufferExportDetail> {
        let capture = reservation.is_some();
        if capture && !matches!(&frame, PendingRenderedFrame::Mixed(_, Some(_))) {
            return Err(LiveRendererScanoutBufferExportDetail::ComposeRefused);
        }
        if self.quarantined || self.in_flight.is_some() || self.stalled.is_some() {
            return Err(LiveRendererScanoutBufferExportDetail::WorkerPending);
        }
        let Some(next_request_id) = self.next_request_id.checked_add(1) else {
            self.quarantined = true;
            return Err(LiveRendererScanoutBufferExportDetail::WorkerDisconnected);
        };
        let request_id = LiveRendererWorkerRequestId(self.next_request_id);
        self.next_request_id = next_request_id;
        let correlation = frame_correlation(&frame, Some(request_id));
        #[cfg(all(
            feature = "experimental-panel-loan",
            target_os = "linux",
            target_pointer_width = "64",
            target_has_atomic = "64"
        ))]
        let panel = match &frame {
            PendingRenderedFrame::Mixed(mixed, _) => mixed.layers.iter().find_map(|layer| {
                if let sophia_renderer_live::LiveOwnedMixedCompositionLayer::Panel {
                    frame, ..
                } = layer
                {
                    Some(Box::new(frame.publication_check()) as Box<dyn Fn() -> bool + Send + Sync>)
                } else {
                    None
                }
            }),
            _ => None,
        };
        #[cfg(all(
            feature = "experimental-panel-loan",
            target_os = "linux",
            target_pointer_width = "64",
            target_has_atomic = "64"
        ))]
        if let Some(current) = &panel
            && (correlation.native.is_none()
                || correlation.native != self.panel_expected
                || !current())
        {
            return Err(LiveRendererScanoutBufferExportDetail::PanelReadPending);
        }
        let command = WorkerCommand::Render {
            capture: reservation,
            output: self.output,
            request_id,
            target,
            frame,
            preferred_modifiers,
            output_format,
        };
        self.core
            .command_sender
            .try_send(command)
            .map_err(|error| match error {
                TrySendError::Full(_) => LiveRendererScanoutBufferExportDetail::WorkerQueueFull,
                TrySendError::Disconnected(_) => {
                    LiveRendererScanoutBufferExportDetail::WorkerDisconnected
                }
            })?;
        self.in_flight = Some(InFlightRequest {
            #[cfg(all(
                feature = "experimental-panel-loan",
                target_os = "linux",
                target_pointer_width = "64",
                target_has_atomic = "64"
            ))]
            panel,
            capture,
            request_id,
            correlation,
            output_format,
            submitted_at: Instant::now(),
            soft_stall_reported: false,
            ready: None,
        });
        self.metrics.requests = self.metrics.requests.saturating_add(1);
        if trace_worker_request(request_id) {
            tracing::debug!(
                "sophia_renderer_worker schema=2 status=request_submitted request={} requests={}",
                request_id.0,
                self.metrics.requests,
            );
        }
        Ok(())
    }

    pub fn poll(&mut self) -> WorkerPoll {
        // Busy or idle: a Full-retained combined Release must not wait for idle.
        self.flush_combined_release();
        let Some(mut in_flight) = self.in_flight.take() else {
            self.flush_discarded_release();
            if self.quarantined
                && self.discarded_release.is_none()
                && let Ok(result) = self.result_receiver.try_recv()
            {
                self.release_discarded_result(&result);
            }
            return WorkerPoll::Idle;
        };
        // A stall changes the wait bound, not ownership. Keep validating late
        // replies against the accepted frame so its content can still settle.
        let stalled = self.stalled.take();
        // An accepted combined result is this request's reply (F2); the
        // ordinary channel is never read for it.
        match in_flight
            .ready
            .take()
            .map_or_else(|| self.result_receiver.try_recv(), Ok)
        {
            Ok(result) => {
                self.in_flight = None;
                let age = in_flight.submitted_at.elapsed();
                self.metrics.max_request_age = self.metrics.max_request_age.max(age);
                self.context_status = Some(result.context_status);
                self.persistent_render_stats = result.persistent_render_stats;
                self.gl_identity.merge(&result.gl_identity);
                self.composition_nonzero_rgb_pixels = result.composition_nonzero_rgb_pixels;
                if trace_worker_request(in_flight.request_id) {
                    tracing::debug!(
                        "sophia_renderer_worker schema=2 status=request_received request={} expected={} age_ms={}",
                        result.request_id.0,
                        in_flight.request_id.0,
                        age.as_millis(),
                    );
                }
                // Per-output reply channels make a misdelivered result
                // unreachable rather than merely unlikely, which is why this
                // asks rather than assumes: a result naming another output on
                // this output's own channel means the routing that structure
                // guarantees has been subverted, and the buffer it carries
                // belongs to a slot pool that is not ours to lease from.
                if result.output != self.output {
                    self.metrics.result_misroutes = self.metrics.result_misroutes.saturating_add(1);
                    self.metrics.failures = self.metrics.failures.saturating_add(1);
                    self.quarantined = true;
                    tracing::error!(
                        target: "sophia_scanout_evidence",
                        "sophia_renderer_worker schema=3 status=result_misrouted output={} observed={} request={}",
                        self.output.raw(),
                        result.output.raw(),
                        result.request_id.0,
                    );
                    self.release_discarded_result(&result);
                    return WorkerPoll::Failed(
                        LiveRendererScanoutBufferExportDetail::WorkerDisconnected,
                    );
                }
                if result.request_id != in_flight.request_id
                    || result.correlation != in_flight.correlation
                    || matches!(&result.outcome, WorkerOutcome::Exported { descriptor, capture, .. }
                        if capture.is_some() != in_flight.capture || capture.as_ref().is_some_and(|capture|
                            Some(capture.identity()) != result.correlation.native
                            || i64::from(capture.image().width()) != i64::from(descriptor.size.width)
                            || i64::from(capture.image().height()) != i64::from(descriptor.size.height)))
                    || matches!(&result.outcome, WorkerOutcome::Exported { descriptor, .. }
                        if matches!(in_flight.output_format, Some(sophia_renderer_live::LiveCompositionFormatRequest::Required(format)) if descriptor.format != format))
                    || matches!(&result.outcome, WorkerOutcome::Deferred(frame)
                        if frame_correlation(frame, Some(result.request_id)) != result.correlation)
                {
                    self.metrics.failures = self.metrics.failures.saturating_add(1);
                    self.quarantined = true;
                    self.release_discarded_result(&result);
                    return WorkerPoll::Failed(
                        LiveRendererScanoutBufferExportDetail::WorkerDisconnected,
                    );
                }
                #[cfg(all(
                    feature = "experimental-panel-loan",
                    target_os = "linux",
                    target_pointer_width = "64",
                    target_has_atomic = "64"
                ))]
                if let Some(current) = &in_flight.panel
                    && matches!(result.outcome, WorkerOutcome::Exported { .. })
                    && (result.correlation.native != self.panel_expected || !current())
                {
                    self.release_discarded_result(&result);
                    return WorkerPoll::Failed(
                        LiveRendererScanoutBufferExportDetail::PanelReadPending,
                    );
                }
                if stalled.is_some() {
                    self.metrics.stall_recoveries = self.metrics.stall_recoveries.saturating_add(1);
                    tracing::info!(
                        target: "sophia_scanout_evidence",
                        "sophia_renderer_worker schema=3 status=stall_recovered output={} request={} age_ms={}",
                        self.output.raw(),
                        in_flight.request_id.0,
                        age.as_millis(),
                    );
                }
                self.head_imports.record(
                    &result.correlation,
                    self.core.image_store,
                    &self.persistent_render_stats,
                );
                match result.outcome {
                    WorkerOutcome::Exported {
                        capture,
                        descriptor,
                        lease_id,
                        slot_token,
                    } => {
                        self.metrics.completions = self.metrics.completions.saturating_add(1);
                        #[cfg(feature = "experimental-combined-frame-job")]
                        self.count_combined_completion(in_flight.request_id);
                        WorkerPoll::Exported(NativeGbmRendererWorkerScanoutLease {
                            #[cfg(feature = "experimental-panel-overlay-flip")]
                            panel: None,
                            capture,
                            output: self.output,
                            correlation: result.correlation,
                            descriptor,
                            lease_id,
                            slot_token,
                            command_sender: self.core.command_sender.clone(),
                            release_enqueue_failures: Arc::clone(
                                &self.core.release_enqueue_failures,
                            ),
                        })
                    }
                    WorkerOutcome::Failed(detail) => {
                        self.metrics.failures = self.metrics.failures.saturating_add(1);
                        WorkerPoll::Failed(detail)
                    }
                    WorkerOutcome::Deferred(frame) => WorkerPoll::Deferred(frame),
                }
            }
            Err(TryRecvError::Disconnected) => {
                self.in_flight = None;
                self.quarantined = true;
                self.metrics.failures = self.metrics.failures.saturating_add(1);
                WorkerPoll::Failed(LiveRendererScanoutBufferExportDetail::WorkerDisconnected)
            }
            Err(TryRecvError::Empty) => {
                let age = in_flight.submitted_at.elapsed();
                self.metrics.max_request_age = self.metrics.max_request_age.max(age);
                if let Some(stalled) = stalled {
                    let age = stalled.since.elapsed();
                    if age >= LIVE_RENDERER_WORKER_STALL_ABANDON {
                        self.quarantined = true;
                        self.metrics.failures = self.metrics.failures.saturating_add(1);
                        self.metrics.stalls_abandoned =
                            self.metrics.stalls_abandoned.saturating_add(1);
                        WorkerPoll::Failed(LiveRendererScanoutBufferExportDetail::WorkerStalled)
                    } else {
                        self.in_flight = Some(in_flight);
                        self.stalled = Some(stalled);
                        WorkerPoll::Stalled { age }
                    }
                } else if age >= LIVE_RENDERER_WORKER_HARD_STALL {
                    // Not a failure yet: the render is late, not lost. It
                    // is waited for up to the abandon bound with nothing
                    // else submitted (t186).
                    self.in_flight = Some(in_flight);
                    self.stalled = Some(StalledRequest {
                        since: Instant::now(),
                    });
                    self.metrics.hard_stalls = self.metrics.hard_stalls.saturating_add(1);
                    WorkerPoll::HardStalled(age)
                } else {
                    let mut soft_stall_started = false;
                    if age >= LIVE_RENDERER_WORKER_SOFT_STALL && !in_flight.soft_stall_reported {
                        in_flight.soft_stall_reported = true;
                        soft_stall_started = true;
                        self.metrics.soft_stalls = self.metrics.soft_stalls.saturating_add(1);
                    }
                    self.in_flight = Some(in_flight);
                    WorkerPoll::Pending {
                        age,
                        soft_stall_started,
                    }
                }
            }
        }
    }
}

impl Drop for NativeGbmRendererWorker {
    fn drop(&mut self) {
        self.claim.detach();
        // The claim survives a full queue; this command only wakes an idle service.
        let _ = self
            .core
            .command_sender
            .try_send(WorkerCommand::Deregister {
                output: self.output,
                claim: Arc::clone(&self.claim),
            });
    }
}

pub(super) enum WorkerPoll {
    Idle,
    Pending {
        age: Duration,
        soft_stall_started: bool,
    },
    Exported(NativeGbmRendererWorkerScanoutLease),
    Deferred(PendingRenderedFrame),
    Failed(LiveRendererScanoutBufferExportDetail),
    HardStalled(Duration),
    /// A hard-stalled render still out, `age` since the stall was called
    /// (t186); nothing else is submitted until it returns or is abandoned.
    Stalled {
        age: Duration,
    },
}

struct InFlightRequest {
    #[cfg(all(
        feature = "experimental-panel-loan",
        target_os = "linux",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    panel: Option<Box<dyn Fn() -> bool + Send + Sync>>,
    capture: bool,
    request_id: LiveRendererWorkerRequestId,
    correlation: LiveRendererFrameCorrelation,
    output_format: Option<sophia_renderer_live::LiveCompositionFormatRequest>,
    submitted_at: Instant,
    soft_stall_reported: bool,
    /// An accepted combined result, which `poll()` checks as the reply.
    ready: Option<WorkerResult>,
}

// The bounded channel already accounts for these fixed-size cells. Boxing the
// frame to save one reservation pointer here would allocate on every ordinary
// render, including the capture-off path.
#[allow(clippy::large_enum_variant)]
enum WorkerCommand {
    #[cfg(all(test, feature = "experimental-shell-capture"))]
    FailCaptureService,
    #[cfg(feature = "experimental-shell-capture")]
    EnableShellCapture {
        epoch: Arc<sophia_renderer_live::LiveRendererSnapshotEpoch>,
        budget: Arc<sophia_renderer_live::LiveRendererSnapshotBudget>,
        custody: sophia_renderer_live::LiveShellCaptureCustody,
        managed: bool,
        completion_sender: SyncSender<
            io::Result<(
                sophia_renderer_live::LiveShellCaptureInbox,
                sophia_renderer_live::LiveShellCaptureFacts,
            )>,
        >,
    },
    #[cfg(feature = "experimental-shell-capture")]
    CloseShellCapture,
    #[cfg(feature = "experimental-shell-capture")]
    PrepareShellCaptureDestination {
        width: u32,
        height: u32,
        /// Rings the Session owner on reply and on disconnect.
        completion_sender: sophia_wake::SignalSender<
            io::Result<sophia_renderer_live::LiveShellCaptureDestination>,
        >,
    },
    /// Attach an output, giving the worker the channel its results go home on
    /// and the metrics handle its own slot pool publishes to.
    Register {
        output: LiveRendererWorkerOutputKey,
        reply: sophia_wake::SignalSender<WorkerResult>,
        frame_slot_metrics: LiveRendererFrameSlotMetricsHandle,
        claim: Arc<OutputClaim>,
    },
    #[cfg(feature = "experimental-combined-frame-job")]
    RegisterCombined(combined::Registration),
    /// Test-support (G3-5d d-1): later bound combined frames render through
    /// this deterministic seam instead of the GPU.
    #[cfg(all(
        any(test, feature = "test-support"),
        feature = "experimental-combined-frame-job"
    ))]
    InstallRenderSeam(service::CombinedRenderSeam),
    /// Test-support (G3-5d d-2a): arms the renderer gate for one output's
    /// next forwarded combined job; the worker acknowledges it first.
    #[cfg(all(
        any(test, feature = "test-support"),
        feature = "experimental-combined-frame-job"
    ))]
    #[cfg_attr(not(test), allow(dead_code))]
    InstallCombinedGate(service::CombinedGate),
    /// Detach an output and free everything it still holds.
    Deregister {
        output: LiveRendererWorkerOutputKey,
        claim: Arc<OutputClaim>,
    },
    Render {
        capture: Option<CaptureReservation>,
        output: LiveRendererWorkerOutputKey,
        request_id: LiveRendererWorkerRequestId,
        target: LiveGbmEglFrameTargetRecord,
        frame: PendingRenderedFrame,
        preferred_modifiers: Vec<u64>,
        output_format: Option<sophia_renderer_live::LiveCompositionFormatRequest>,
    },
    ReplaceImageImportDevices {
        generation: u64,
        devices: Vec<std::os::fd::OwnedFd>,
        completion_sender: SyncSender<io::Result<u64>>,
    },
    Evict {
        image_id: LiveRendererImageId,
        completion_sender: SyncSender<Result<bool, LiveRendererScanoutBufferExportDetail>>,
    },
    EvictImports {
        image_id: LiveRendererImageId,
        completion_sender: SyncSender<Result<bool, LiveRendererScanoutBufferExportDetail>>,
    },
    Promote {
        image_id: LiveRendererImageId,
        completion_sender: SyncSender<Result<bool, LiveRendererScanoutBufferExportDetail>>,
    },
    PromoteAndExport {
        image_id: LiveRendererImageId,
        completion_sender: SyncSender<
            Result<
                sophia_renderer_live::LiveRendererImagePromotion,
                LiveRendererScanoutBufferExportDetail,
            >,
        >,
    },
    Rollback {
        image_id: LiveRendererImageId,
        completion_sender: SyncSender<Result<bool, LiveRendererScanoutBufferExportDetail>>,
    },
    ExportPromotedImage {
        image_id: LiveRendererImageId,
        completion_sender: SyncSender<
            Result<Option<LiveRendererImageSnapshot>, LiveRendererScanoutBufferExportDetail>,
        >,
    },
    RestorePromotedImage {
        snapshot: LiveRendererImageSnapshot,
        completion_sender: SyncSender<WorkerRestoreImageResult>,
    },
    ClearImages {
        completion_sender: SyncSender<WorkerMaintenanceResult>,
    },
    Release {
        output: LiveRendererWorkerOutputKey,
        lease_id: LiveRendererWorkerLeaseId,
        slot_token: LiveRendererFrameSlotToken,
    },
    Shutdown,
}

struct WorkerResult {
    output: LiveRendererWorkerOutputKey,
    request_id: LiveRendererWorkerRequestId,
    correlation: LiveRendererFrameCorrelation,
    context_status: NativeGbmRenderedScanoutContextStatus,
    persistent_render_stats: LiveNativePersistentRenderStats,
    /// Reference-counted clones only; no strings are copied per frame.
    gl_identity: NativeGlIdentityState,
    composition_nonzero_rgb_pixels: usize,
    outcome: WorkerOutcome,
}

struct WorkerMaintenanceResult {
    result: Result<usize, LiveRendererScanoutBufferExportDetail>,
    persistent_render_stats: LiveNativePersistentRenderStats,
}

struct WorkerRestoreImageResult {
    result: Result<bool, LiveRendererScanoutBufferExportDetail>,
    persistent_render_stats: LiveNativePersistentRenderStats,
}

enum WorkerOutcome {
    Exported {
        capture: Option<super::LiveNativeFrameCapture>,
        descriptor: LiveRendererScanoutBufferDescriptor,
        lease_id: LiveRendererWorkerLeaseId,
        slot_token: LiveRendererFrameSlotToken,
    },
    Deferred(PendingRenderedFrame),
    Failed(LiveRendererScanoutBufferExportDetail),
}

mod result_diagnostics;
use result_diagnostics::*;

// Textual include rather than a module: slot damage is worker-private state
// whose helpers read like part of this file, and the split exists for file
// size rather than for a boundary.
include!("worker/damage.rs");
// Same textual include, for file size: the facade's Release cells.
include!("worker/release.rs");
// Same textual include, for file size: the worker's scanout lease.
include!("worker/lease.rs");
mod service;
#[path = "../../../../tests/support/renderer_worker.rs"]
pub(crate) mod tests;
#[cfg(all(test, feature = "experimental-combined-frame-job"))]
pub(crate) use tests::combined_render::{device_free_core, device_free_plan};
// The worker test core, and G3-4's renderer stub on it, for the
// test-support combined fixture as well as this crate's tests.
#[cfg(all(
    any(test, feature = "test-support"),
    feature = "experimental-combined-frame-job"
))]
#[path = "../../../../tests/support/combined_frame_accept_stub.rs"]
mod accept_stub;
#[path = "../../../../tests/support/renderer_worker_support.rs"]
mod support;
#[cfg(all(test, feature = "experimental-combined-frame-job"))]
use accept_stub::running_core;
#[cfg(all(
    any(test, feature = "test-support"),
    feature = "experimental-combined-frame-job"
))]
#[doc(hidden)]
pub use accept_stub::{CombinedGateFact, CombinedGateRelease, CombinedRenderGate, StubReply};
#[cfg(all(
    any(test, feature = "test-support"),
    feature = "experimental-combined-frame-job"
))]
pub(crate) use accept_stub::{
    StubRenderer, arm_pausing_render_gate, arm_render_gate, running_seam_core, stub_core,
};

use service::run_worker;

mod preview_recovery;
