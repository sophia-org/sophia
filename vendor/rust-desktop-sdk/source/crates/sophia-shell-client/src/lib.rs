//! Display-independent shell client for the Sophia desktop.
//!
//! The client speaks the `sophia_shell_fs_v1` file contract over 9P2000.L
//! (`files`). It grants no authority, renders no pixels and opens no X11 or
//! Wayland connection. Internals hold whole typed values (see `wire`).

mod batch;
mod candidate;
#[cfg(feature = "experimental-panel-sheet")]
pub mod panel_sheet;
#[cfg(feature = "experimental-panel-transfer")]
pub mod panel_trial;
pub use batch::{ContentBatchItem, ShellBatchItem};
mod custody;
mod frame_stream;
mod frames;
pub use custody::{Admission, Custody, CustodyLookupError, Ticket};
pub use frame_stream::{FrameStream, FrameStreamState};
mod catalog;
pub use catalog::{CatalogInbox, CatalogObservation};
mod descriptor;
mod files;
pub use descriptor::DescriptorObservation;
pub use files::Connecting;
#[cfg(all(
    target_os = "linux",
    target_arch = "x86_64",
    feature = "experimental-target-pointer"
))]
pub use files::PointerInput;
pub use files::ShellStatus;
pub use files::image_adapter::{
    IMAGE_CAPABILITY_DMA_BUF, IMAGE_CAPABILITY_OWNED_RING, IMAGE_CAPABILITY_SEALED, ImageAdapter,
    ImageAdapterError, ImageBeginAdmission, ImageBeginError, ShellImageConfig,
};
#[cfg(all(
    target_os = "linux",
    target_arch = "x86_64",
    feature = "experimental-output-bindings"
))]
pub use files::{
    lending::{EndedLoan, LoanEnd},
    streams::{Change, Scene},
};
#[cfg(all(target_os = "linux", target_arch = "x86_64", feature = "panel-pull"))]
pub use native_lifecycle::{PullBindError, PullRebind};
#[cfg(all(target_os = "linux", target_arch = "x86_64", feature = "panel-pull"))]
pub use sophia_image_producer::ExclusivePanel;
pub use sophia_image_producer::{
    ChannelState as ImageChannelState, CloseCause as ImageCloseCause, ImagePath, OfferInfo,
    OfferState, OwnedRingSlotFill, ProducerMetadata, ProducerRoleBounds,
    ReadyEvents as ImageReadyEvents, RingOfferInfo, RingOfferState, RingUpload,
};
/// What `PointerInput` holds, and the flags of a target in a commit.
#[cfg(feature = "experimental-target-pointer")]
#[doc(inline)]
pub use sophia_shell_protocol::shell_r20::pointer::{
    DRAG_X, DRAG_Y, HOVER, PRESS, Place, PointerEvent, PointerValue, STEPS_HORIZONTAL,
    STEPS_VERTICAL,
};
/// What `take_output_bindings` returns and `ask_for_allocation` takes.
#[cfg(feature = "experimental-output-bindings")]
#[doc(inline)]
pub use sophia_shell_protocol::shell_r22::{
    BindingState, OutputBinding, OutputBindings, UnboundReason,
    client::{Ask, Want},
};
mod image_owned_fill;
mod lifecycle;
mod native_launcher;
pub use native_launcher::NativeLauncherObservation;
mod native_lifecycle;
pub use native_lifecycle::{
    NativeActionReservation, NativeActionStatus, NativeAllocationParams, NativeInputReservation,
    NativeInputStatus, NativeLauncherLifecycle, NativeLauncherSession, NativeLifecycleState,
    NativeObligations, NativePresentation, NativeResourceState, NativeScene, NativeSessionResponse,
};
mod outbox;
pub use outbox::{QueueLimits, QueueReservation};
mod reservation;
pub use lifecycle::*;
mod journal_event;
mod journal_progress;
pub use journal_event::{JournalEvent, JournalRecord};
mod wire;
pub use journal_progress::{JournalProgress, SnapshotFetchFailure};

use std::collections::VecDeque;
use std::os::fd::{AsFd, BorrowedFd};
use std::path::Path;
use std::time::Duration;

pub use sophia_9p_client::pipeline::IoInterest;

use sophia_shell_protocol::{
    ContentAdmissionRefused, ShellContentRecord, ShellFocusedLabels, ShellIndicatorActivation,
    ShellIndicatorActivationOutcome, ShellIndicatorSnapshot, ShellIndicatorStep,
    ShellV1ServerWelcome, ShellWheelSteps, TransactionId,
};

use wire::{Inbound, Outbound};

const MAX_QUEUED_BYTES: usize = 2 * 1024 * 1024;
const MAX_QUEUED_FRAMES: usize = 64;

/// Connection setup requested by a shell implementation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ShellClientOptions {
    pub minimum_revision: u16,
    pub maximum_revision: u16,
    pub required_capabilities: u64,
    pub handshake_timeout: Duration,
}

impl ShellClientOptions {
    const EDGE_CAPABILITIES: u64 =
        sophia_shell_protocol::SOPHIA_SHELL_CAPABILITY_WORK_AREA_RESERVATION
            | sophia_shell_protocol::SOPHIA_SHELL_CAPABILITY_CONTENT_SURFACE
            | sophia_shell_protocol::SOPHIA_SHELL_CAPABILITY_CONTENT_DISCRETE_INPUT
            | IMAGE_CAPABILITY_OWNED_RING;

    /// Exact offer for an authenticated `shell/edge` launch. Use the owned
    /// image adapter with the limits published for this grant.
    pub const fn edge(handshake_timeout: Duration) -> Self {
        use sophia_shell_protocol::SOPHIA_SHELL_OWNED_RING_REVISION;
        Self {
            minimum_revision: SOPHIA_SHELL_OWNED_RING_REVISION,
            maximum_revision: SOPHIA_SHELL_OWNED_RING_REVISION,
            required_capabilities: Self::EDGE_CAPABILITIES,
            handshake_timeout,
        }
    }
}

/// A negotiated connection failure. Admission refusal is distinct from an I/O
/// failure so a shell can report operator policy without claiming corruption.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ShellClientError {
    /// Invalid caller input; the dispatch did not change the connection.
    InvalidArgument(&'static str),
    Io(String),
    /// A `sophia_shell_fs_v1` envelope or record failed to encode/decode.
    FileCodec(sophia_shell_protocol::shell_files::ShellFilePayloadError),
    /// The underlying 9P pipeline failed (I/O, or a protocol violation it
    /// detected in a reply).
    Pipeline(sophia_9p_client::pipeline::PipelineError),
    AdmissionRefused(ContentAdmissionRefused),
    /// Image source admission failed before the frame entered the queue.
    Image(ImageAdapterError),
    Lifecycle(ContentLifecycleError),
    UnsupportedRevision,
    MissingCapability,
    WrongDirection,
    QueueSaturated,
    PeerClosed,
    /// The current wire has no file-contract shape for this record: a lone
    /// Candidate Begin/Chunk/End outside a group (only a whole candidate is a
    /// file record).
    UnsupportedOnWire,
    /// A local invariant the file wire's own state machine relies on did not
    /// hold (an unexpected 9P reply shape, or an event out of the sequence
    /// the wire's own bookkeeping expected).
    Protocol(&'static str),
    /// `connect_from_env`'s environment selection was invalid.
    Environment(&'static str),
}

impl core::fmt::Display for ShellClientError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for ShellClientError {}

impl From<sophia_shell_protocol::shell_files::ShellFilePayloadError> for ShellClientError {
    fn from(error: sophia_shell_protocol::shell_files::ShellFilePayloadError) -> Self {
        Self::FileCodec(error)
    }
}

impl From<sophia_shell_protocol::shell_files::ShellFileCodecError> for ShellClientError {
    fn from(error: sophia_shell_protocol::shell_files::ShellFileCodecError) -> Self {
        Self::FileCodec(error.into())
    }
}

impl From<sophia_9p_client::pipeline::PipelineError> for ShellClientError {
    fn from(error: sophia_9p_client::pipeline::PipelineError) -> Self {
        Self::Pipeline(error)
    }
}

/// One admitted shell connection. Calls other than `wait_for_io` are
/// nonblocking after negotiation.
pub struct ShellConnection {
    wire: Box<files::FileWire>,
    welcome: ShellV1ServerWelcome,
    output: outbox::ClientOutbox,
    inbox: VecDeque<Inbound>,
    ledger: custody::Ledger,
    image: Option<files::image_adapter::ImageAdapter>,
}

/// Validated shell records whose local admission capacity is held exclusively.
/// No ticket is issued and nothing is sent until `commit`. Drop or `cancel`
/// discards it. The connection cannot be driven or used for another admission
/// while this handle exists. It reserves local capacity, not server acceptance.
///
/// ```compile_fail
/// use sophia_shell_client::ShellConnection;
/// use sophia_shell_protocol::{ShellContentRecord, TransactionId};
/// fn cannot_drive(connection: &mut ShellConnection, tx: TransactionId, record: &ShellContentRecord) {
///     let reservation = connection.reserve_content(tx, record).unwrap();
///     connection.poll_io().unwrap(); // the reservation exclusively borrows it
///     reservation.commit();
/// }
/// ```
#[must_use = "commit the prepared content, or drop it to cancel"]
pub struct ContentReservation<'a> {
    connection: &'a mut ShellConnection,
    prepared: Option<outbox::PreparedQueue>,
}

impl ContentReservation<'_> {
    /// Admit all prepared units with no I/O, allocation or capacity failure.
    /// Tickets begin in `Queued`; later disconnects can still leave them unsent
    /// or with unknown custody. This does not establish semantic acceptance.
    pub fn commit(mut self) -> Admission {
        let prepared = self.prepared.take().expect("reservation consumed once");
        let admission = self
            .connection
            .output
            .commit(prepared, &mut self.connection.ledger);
        self.connection.wire.commit_encoded();
        admission
    }

    /// Release the prepared content without admitting it or issuing tickets.
    pub fn cancel(self) {}
}

impl Drop for ContentReservation<'_> {
    fn drop(&mut self) {
        self.connection.wire.cancel_encoded();
    }
}

impl ShellConnection {
    /// Continue on the exact role pipeline/root returned by launch
    /// authentication, without Tversion or another attach. Takes exclusive
    /// ownership; the root must be the only live fid and all replies drained.
    /// Keep the separate generation-channel owner alive for this launch.
    /// Failure closes this role connection and never falls back to plain attach.
    pub fn from_attached(
        pipeline: sophia_9p_client::pipeline::Pipeline,
        root: sophia_9p_records::Fid,
        options: ShellClientOptions,
    ) -> Result<Self, ShellClientError> {
        if options.minimum_revision == 0
            || options.minimum_revision > options.maximum_revision
            || options.handshake_timeout.is_zero()
        {
            return Err(ShellClientError::UnsupportedRevision);
        }
        let (wire, welcome, inbox) = files::FileWire::from_attached(pipeline, root, &options)?;
        Ok(Self::assemble(wire, welcome, inbox, None))
    }

    /// [`Self::from_attached`] with the ISB image adapter.
    /// `origin` and `origin_ms` are one explicit clock pair: the
    /// monotonic instant and the absolute CLOCK_MONOTONIC
    /// milliseconds it names. The adapter's startup deadline is in
    /// that same millisecond domain.
    pub fn from_attached_with_image(
        pipeline: sophia_9p_client::pipeline::Pipeline,
        root: sophia_9p_records::Fid,
        options: ShellClientOptions,
        image: ShellImageConfig,
        origin: std::time::Instant,
        origin_ms: u64,
    ) -> Result<Self, ShellClientError> {
        validate_image_options(&options, &image)?;
        if options.minimum_revision == 0
            || options.minimum_revision > options.maximum_revision
            || options.handshake_timeout.is_zero()
        {
            return Err(ShellClientError::UnsupportedRevision);
        }
        let (wire, welcome, inbox) = files::FileWire::from_attached(pipeline, root, &options)?;
        Self::assemble_image(wire, welcome, inbox, image, origin, origin_ms)
    }

    fn assemble(
        wire: files::FileWire,
        welcome: ShellV1ServerWelcome,
        inbox: VecDeque<Inbound>,
        image: Option<files::image_adapter::ImageAdapter>,
    ) -> Self {
        Self {
            wire: Box::new(wire),
            welcome,
            output: outbox::ClientOutbox::default(),
            inbox,
            ledger: custody::Ledger::default(),
            image,
        }
    }

    fn assemble_image(
        wire: files::FileWire,
        welcome: ShellV1ServerWelcome,
        inbox: VecDeque<Inbound>,
        image: ShellImageConfig,
        origin: std::time::Instant,
        origin_ms: u64,
    ) -> Result<Self, ShellClientError> {
        let mut connection = Self::assemble(wire, welcome, inbox, None);
        connection.enable_image(image, origin, origin_ms)?;
        Ok(connection)
    }

    /// Connect over the native 9P file wire: Pipeline connect, attach, open
    /// the fixed nodes, then validate the selected contract. The
    /// attach's connection epoch (every record header must carry it) is read
    /// from `api` right after attach; see [`parse_shell_files_api_line`].
    pub fn connect_files(
        path: impl AsRef<Path>,
        options: ShellClientOptions,
    ) -> Result<Self, ShellClientError> {
        if options.minimum_revision == 0
            || options.minimum_revision > options.maximum_revision
            || options.handshake_timeout.is_zero()
        {
            return Err(ShellClientError::UnsupportedRevision);
        }
        let (wire, welcome, inbox) = files::FileWire::connect(path.as_ref(), &options)?;
        Ok(Self::assemble(wire, welcome, inbox, None))
    }

    /// [`Self::connect_files`] with the ISB image adapter;
    /// see [`Self::from_attached_with_image`] for the clock pair.
    pub fn connect_files_with_image(
        path: impl AsRef<Path>,
        options: ShellClientOptions,
        image: ShellImageConfig,
        origin: std::time::Instant,
        origin_ms: u64,
    ) -> Result<Self, ShellClientError> {
        validate_image_options(&options, &image)?;
        if options.minimum_revision == 0
            || options.minimum_revision > options.maximum_revision
            || options.handshake_timeout.is_zero()
        {
            return Err(ShellClientError::UnsupportedRevision);
        }
        let (wire, welcome, inbox) = files::FileWire::connect(path.as_ref(), &options)?;
        Self::assemble_image(wire, welcome, inbox, image, origin, origin_ms)
    }

    /// Requires `SOPHIA_SHELL_9P_SOCKET`; any retired `SOPHIA_SHELL_SOCKET`
    /// value is refused before connecting.
    pub fn connect_from_env(options: ShellClientOptions) -> Result<Self, ShellClientError> {
        let selection = select_env_wire(
            std::env::var_os("SOPHIA_SHELL_SOCKET"),
            std::env::var_os("SOPHIA_SHELL_9P_SOCKET"),
        )?;
        match selection {
            EnvWireSelection::Files { socket } => Self::connect_files(socket, options),
        }
    }

    /// [`Self::connect_from_env`] with the ISB image adapter.
    pub fn connect_from_env_with_image(
        options: ShellClientOptions,
        image: ShellImageConfig,
        origin: std::time::Instant,
        origin_ms: u64,
    ) -> Result<Self, ShellClientError> {
        let selection = select_env_wire(
            std::env::var_os("SOPHIA_SHELL_SOCKET"),
            std::env::var_os("SOPHIA_SHELL_9P_SOCKET"),
        )?;
        match selection {
            EnvWireSelection::Files { socket } => {
                Self::connect_files_with_image(socket, options, image, origin, origin_ms)
            }
        }
    }

    pub const fn welcome(&self) -> ShellV1ServerWelcome {
        self.welcome
    }

    pub const fn connection_epoch(&self) -> u64 {
        self.welcome.connection_epoch
    }

    /// Queue one client-to-session content record, then make bounded progress.
    pub fn send_content(
        &mut self,
        transaction: TransactionId,
        record: &ShellContentRecord,
    ) -> Result<(), ShellClientError> {
        self.enqueue_content(transaction, record)?;
        self.poll_io()
    }

    /// Transfer one record to the bounded outbox without doing socket I/O.
    /// Saturation leaves ownership with the caller for a later service turn.
    pub fn enqueue_content(
        &mut self,
        transaction: TransactionId,
        record: &ShellContentRecord,
    ) -> Result<(), ShellClientError> {
        self.enqueue_content_tracked(transaction, record)
            .map(|_| ())
    }

    /// [`Self::enqueue_content`], returning the admitted unit's ticket (see
    /// [`Self::custody`]).
    pub fn enqueue_content_tracked(
        &mut self,
        transaction: TransactionId,
        record: &ShellContentRecord,
    ) -> Result<Admission, ShellClientError> {
        let outbound = Outbound::Content(transaction, record.clone());
        let control = outbound.is_control();
        self.admit(outbound, control)
    }

    /// Validate and reserve one content operation before a local side effect.
    /// The record is copied; no borrow of application data survives. Commit
    /// consumes the handle; dropping it cancels. Failed or cancelled preparation
    /// issues no custody tickets, though internal submission IDs may be skipped.
    pub fn reserve_content(
        &mut self,
        transaction: TransactionId,
        record: &ShellContentRecord,
    ) -> Result<ContentReservation<'_>, ShellClientError> {
        let outbound = Outbound::Content(transaction, record.clone());
        let control = outbound.is_control();
        self.reserve_outbound(outbound, control)
    }

    /// Prepare a whole content candidate atomically, as for
    /// `enqueue_content_group_tracked`. This does not register lifecycle
    /// metadata; use `enqueue_candidate_tracked` when that is required.
    pub fn reserve_content_group(
        &mut self,
        transaction: TransactionId,
        records: &[ShellContentRecord],
    ) -> Result<ContentReservation<'_>, ShellClientError> {
        self.reserve_outbound(Outbound::ContentGroup(transaction, records.to_vec()), false)
    }

    fn reserve_outbound(
        &mut self,
        outbound: Outbound,
        control: bool,
    ) -> Result<ContentReservation<'_>, ShellClientError> {
        if self.wire.peer_closed() {
            return Err(ShellClientError::PeerClosed);
        }
        let units = self.wire.encode(outbound)?;
        self.wire.reserve_encoded()?;
        let prepared = self
            .output
            .prepare(units, control, &mut self.ledger)
            .inspect_err(|_| self.wire.cancel_encoded())?;
        Ok(ContentReservation {
            connection: self,
            prepared: Some(prepared),
        })
    }

    /// Encodes one outbound unit and admits all of its wire units, or none.
    fn admit(&mut self, outbound: Outbound, control: bool) -> Result<Admission, ShellClientError> {
        let units = self.wire.encode(outbound)?;
        self.admit_units(units, control)
    }

    fn admit_units(
        &mut self,
        units: Vec<Vec<u8>>,
        control: bool,
    ) -> Result<Admission, ShellClientError> {
        let admission = self
            .output
            .enqueue(units, control, &mut self.ledger)
            .inspect_err(|_| self.wire.cancel_encoded())?;
        self.wire.commit_encoded();
        Ok(admission)
    }

    /// What became of an admitted unit, or `None` once its ticket is older
    /// than the most recent 256 (never another unit's outcome). On the file
    /// wire a record reaches [`Custody::Submitted`] only when the session's
    /// `Submitted` event is observed; admission alone is local queueing.
    pub fn custody(&self, ticket: Ticket) -> Option<Custody> {
        self.ledger.get(ticket)
    }

    /// Query custody while distinguishing evicted tickets from unissued ones.
    /// Use tickets only with the connection that issued them. This does no I/O
    /// and remains available after disconnect. `Unavailable` is lost local
    /// history, whereas `Custody::Unknown` is a retained uncertain outcome.
    pub fn custody_result(&self, ticket: Ticket) -> Result<Custody, CustodyLookupError> {
        self.ledger.lookup(ticket)
    }

    /// End locally without I/O. Retain custody and already-decoded observations
    /// for inspection: queued units become DroppedUnsent, a possibly submitted
    /// unit becomes Unknown, and observed Submitted remains Submitted. Repeated
    /// close is harmless. The owned descriptor stays open until this value drops;
    /// unregister it from readiness monitoring and do not use it directly.
    pub fn close(&mut self) {
        if let Some(adapter) = &mut self.image {
            adapter.on_session_final();
        }
        self.wire.close(&mut self.output, &mut self.ledger);
    }

    /// When to call [`Self::poll_io`] again even if the socket has nothing
    /// to read or write: a write the session refused with `EAGAIN` is retried
    /// then (or sooner, once an event is consumed). `None` when nothing waits.
    pub fn wake_deadline(&self) -> Option<std::time::Instant> {
        let session = self.wire.wake_deadline();
        #[cfg(all(
            target_os = "linux",
            target_pointer_width = "64",
            target_has_atomic = "64"
        ))]
        let session = session
            .into_iter()
            .chain(self.wire.control_deadline())
            .min();
        let image = self
            .image
            .as_ref()
            .and_then(|adapter| adapter.next_deadline(std::time::Instant::now()));
        match (session, image) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        }
    }

    /// Interests for a level-triggered external event loop. Call `poll_io`
    /// and drain typed events before sleeping, then recompute after every
    /// operation that changes connection state. If `immediate` is true,
    /// service/drain again without sleeping; otherwise monitor `as_fd()` for
    /// the requested readiness and hangup/errors. Limit the wait by
    /// `wake_deadline()`, even when the socket has no activity. On waking,
    /// call `poll_io`; readiness does not guarantee progress.
    ///
    /// Errors are terminal; stop registering this connection. Already received
    /// typed events can still be drained through the usual receive methods.
    /// This query performs no I/O and does not read the clock.
    pub fn io_interest(&self) -> Result<IoInterest, ShellClientError> {
        let mut interest = self.wire.io_interest()?;
        interest.immediate |= !self.inbox.is_empty();
        Ok(interest)
    }

    /// Makes one bounded I/O pass, then waits at most `maximum` for readiness.
    /// Drain received units before waiting. A nonempty inbox, journal progress
    /// (including image events) or a newly retained manual head returns immediately.
    /// A head already held on entry allows waiting for a prefetched snapshot.
    /// Retry deadlines and unfinished bounded local work also shorten the wait.
    /// This never waits for writability on an idle file connection. A signal
    /// may return early; call `poll_io` (or a typed receive) after waking.
    pub fn wait_for_io(&mut self, maximum: Duration) -> Result<(), ShellClientError> {
        let handled = self.journal_progress().handled;
        let had_head = self.journal_event().is_some();
        self.wire.arm_event_reads();
        self.poll_io()?;
        // Retaining a manual event leaves both the inbox and ACK cursor unchanged.
        if self.io_interest()?.immediate
            || self.journal_progress().handled != handled
            || (!had_head && self.journal_event().is_some())
        {
            return Ok(());
        }
        let maximum = self.wake_deadline().map_or(maximum, |deadline| {
            maximum.min(deadline.saturating_duration_since(std::time::Instant::now()))
        });
        // Image-enabled connections wait on both sockets: the 9P
        // socket and the producer's channel socket, each with its
        // own interest. Readiness on either returns; the following
        // poll_io services whichever woke.
        if let Some(adapter) = &self.image
            && let Some(image_fd) = adapter.poll_fd()
        {
            use rustix::event::{PollFd, PollFlags};
            let session_interest = self.wire.io_interest()?;
            let mut flags = PollFlags::empty();
            if session_interest.readable {
                flags |= PollFlags::IN;
            }
            if session_interest.writable {
                flags |= PollFlags::OUT;
            }
            let image_events = adapter.poll_events();
            #[cfg(all(
                target_os = "linux",
                target_pointer_width = "64",
                target_has_atomic = "64"
            ))]
            let image_events = image_events | self.wire.control_events();
            let session_fd = self.wire.as_fd();
            let mut fds = [
                PollFd::new(&session_fd, flags),
                PollFd::new(&image_fd, PollFlags::from_bits_retain(image_events.0 as _)),
            ];
            let timeout =
                rustix::event::Timespec::try_from(maximum).unwrap_or(rustix::event::Timespec {
                    tv_sec: i64::MAX,
                    tv_nsec: 0,
                });
            let _ = rustix::event::poll(&mut fds, Some(&timeout));
            return Ok(());
        }
        self.wire.wait_for_io(maximum)
    }

    /// Atomically own a bounded group of bulk content records (for example a
    /// complete candidate). Refusal transfers none of the frames.
    pub fn enqueue_content_group(
        &mut self,
        transaction: TransactionId,
        records: &[ShellContentRecord],
    ) -> Result<(), ShellClientError> {
        self.enqueue_content_group_tracked(transaction, records)
            .map(|_| ())
    }

    /// [`Self::enqueue_content_group`] with its tickets: one on the file wire
    /// (the whole candidate is one record), one per frame on the socket wire.
    pub fn enqueue_content_group_tracked(
        &mut self,
        transaction: TransactionId,
        records: &[ShellContentRecord],
    ) -> Result<Admission, ShellClientError> {
        self.admit(Outbound::ContentGroup(transaction, records.to_vec()), false)
    }

    /// Own a complete candidate and its exact lifecycle metadata together.
    /// Refusal changes neither the candidate watermark nor the outbound FIFO.
    /// This method performs no socket I/O and activates no input targets.
    pub fn enqueue_candidate(
        &mut self,
        lifecycle: &mut ContentLifecycle,
        transaction: TransactionId,
        records: &[ShellContentRecord],
    ) -> Result<(), ShellClientError> {
        self.enqueue_candidate_tracked(lifecycle, transaction, records)
            .map(|_| ())
    }

    /// [`Self::enqueue_candidate`] with its tickets.
    pub fn enqueue_candidate_tracked(
        &mut self,
        lifecycle: &mut ContentLifecycle,
        transaction: TransactionId,
        records: &[ShellContentRecord],
    ) -> Result<Admission, ShellClientError> {
        let units = self
            .wire
            .encode(Outbound::ContentGroup(transaction, records.to_vec()))?;
        let metadata = candidate::metadata(transaction, records)
            .inspect_err(|_| self.wire.cancel_encoded())?;
        let admission = self
            .output
            .enqueue_after(units, false, &mut self.ledger, || {
                lifecycle
                    .register(metadata)
                    .map_err(ShellClientError::Lifecycle)
            })
            .inspect_err(|_| self.wire.cancel_encoded())?;
        self.wire.commit_encoded();
        Ok(admission)
    }

    /// Atomically own both ACK and indicator request before committing a UI
    /// effect. No socket I/O follows admission; partial writes retain both.
    pub fn enqueue_indicator_action_response(
        &mut self,
        transaction: TransactionId,
        ack: &sophia_shell_protocol::ContentActionAck,
        activation: Option<(TransactionId, &ShellIndicatorActivation)>,
    ) -> Result<(), ShellClientError> {
        self.enqueue_indicator_action_response_tracked(transaction, ack, activation)
            .map(|_| ())
    }

    /// [`Self::enqueue_indicator_action_response`] with its tickets: the ACK
    /// first, then the activation when there is one.
    pub fn enqueue_indicator_action_response_tracked(
        &mut self,
        transaction: TransactionId,
        ack: &sophia_shell_protocol::ContentActionAck,
        activation: Option<(TransactionId, &ShellIndicatorActivation)>,
    ) -> Result<Admission, ShellClientError> {
        if let Some((_, activation)) = activation
            && (ack.disposition != 1
                || ack.event_id != activation.event_id
                || ack.grant.connection_epoch != activation.connection_epoch
                || ack.output.id != activation.output.raw()
                || ack.target_id != activation.indicator
                || ack.action_id != activation.action)
        {
            return Err(ShellClientError::WrongDirection);
        }
        let outbound = Outbound::ActionResponse {
            transaction,
            ack: ack.clone(),
            activation: activation.map(|(transaction, activation)| (transaction, *activation)),
        };
        self.admit(outbound, true)
    }

    /// Take the oldest session-to-client content record while retaining other
    /// shell workflows in their original order for future typed adapters.
    pub fn poll_content(
        &mut self,
    ) -> Result<Option<(TransactionId, ShellContentRecord)>, ShellClientError> {
        self.poll_io()?;
        self.take_content()
    }

    /// Drain one already-buffered observation without additional socket I/O.
    pub fn take_content(
        &mut self,
    ) -> Result<Option<(TransactionId, ShellContentRecord)>, ShellClientError> {
        let at = self
            .inbox
            .iter()
            .position(|item| matches!(item, Inbound::Content(_, _)));
        let Some(Inbound::Content(transaction, record)) =
            at.and_then(|index| self.inbox.remove(index))
        else {
            return if self.wire.peer_closed() {
                Err(ShellClientError::PeerClosed)
            } else {
                Ok(None)
            };
        };
        if !server_record(&record) {
            return Err(ShellClientError::WrongDirection);
        }
        Ok(Some((transaction, record)))
    }

    /// Take one complete revision-6 indicator publication. Frames belonging
    /// to other shell workflows remain queued in their original order.
    pub fn poll_indicators(
        &mut self,
    ) -> Result<Option<(TransactionId, ShellIndicatorSnapshot)>, ShellClientError> {
        self.poll_io()?;
        self.take_indicators()
    }

    /// Drain one already-buffered observation without additional socket I/O.
    pub fn take_indicators(
        &mut self,
    ) -> Result<Option<(TransactionId, ShellIndicatorSnapshot)>, ShellClientError> {
        let at = self
            .inbox
            .iter()
            .position(|item| matches!(item, Inbound::Indicators(_, _)));
        let Some(Inbound::Indicators(transaction, snapshot)) =
            at.and_then(|index| self.inbox.remove(index))
        else {
            return if self.wire.peer_closed() {
                Err(ShellClientError::PeerClosed)
            } else {
                Ok(None)
            };
        };
        Ok(Some((transaction, snapshot)))
    }

    /// Take the newest complete focused-window labels (revision 10, bit 22).
    /// They replace every earlier label: an output without a row has none.
    pub fn poll_focused_labels(
        &mut self,
    ) -> Result<Option<(TransactionId, ShellFocusedLabels)>, ShellClientError> {
        self.poll_io()?;
        self.take_focused_labels()
    }

    /// Drain one already-buffered observation without additional socket I/O.
    pub fn take_focused_labels(
        &mut self,
    ) -> Result<Option<(TransactionId, ShellFocusedLabels)>, ShellClientError> {
        let at = self
            .inbox
            .iter()
            .position(|item| matches!(item, Inbound::FocusedLabels(_, _)));
        let Some(Inbound::FocusedLabels(transaction, labels)) =
            at.and_then(|index| self.inbox.remove(index))
        else {
            return if self.wire.peer_closed() {
                Err(ShellClientError::PeerClosed)
            } else {
                Ok(None)
            };
        };
        Ok(Some((transaction, labels)))
    }

    /// Queue one activation naming an exact published indicator generation.
    pub fn send_indicator_activation(
        &mut self,
        transaction: TransactionId,
        activation: &ShellIndicatorActivation,
    ) -> Result<(), ShellClientError> {
        self.enqueue_indicator_activation_tracked(transaction, activation)?;
        self.poll_io()
    }

    /// Queue one indicator activation without I/O, returning its ticket.
    pub fn enqueue_indicator_activation_tracked(
        &mut self,
        transaction: TransactionId,
        activation: &ShellIndicatorActivation,
    ) -> Result<Admission, ShellClientError> {
        self.admit(
            Outbound::IndicatorActivation(transaction, *activation),
            false,
        )
    }

    /// Take one exact indicator activation result.
    pub fn poll_indicator_activation_outcome(
        &mut self,
    ) -> Result<Option<(TransactionId, ShellIndicatorActivationOutcome)>, ShellClientError> {
        self.poll_io()?;
        self.take_indicator_activation_outcome()
    }

    /// Drain one already-buffered observation without additional socket I/O.
    pub fn take_indicator_activation_outcome(
        &mut self,
    ) -> Result<Option<(TransactionId, ShellIndicatorActivationOutcome)>, ShellClientError> {
        let at = self
            .inbox
            .iter()
            .position(|item| matches!(item, Inbound::IndicatorOutcome(_, _)));
        let Some(Inbound::IndicatorOutcome(transaction, outcome)) =
            at.and_then(|index| self.inbox.remove(index))
        else {
            return if self.wire.peer_closed() {
                Err(ShellClientError::PeerClosed)
            } else {
                Ok(None)
            };
        };
        Ok(Some((transaction, outcome)))
    }

    /// Take the oldest workspace wheel event (revision 10, bit 21). Answer each
    /// one with [`Self::enqueue_wheel_response`]; Session sends no other until then.
    pub fn poll_wheel_steps(
        &mut self,
    ) -> Result<Option<(TransactionId, ShellWheelSteps)>, ShellClientError> {
        self.poll_io()?;
        self.take_wheel_steps()
    }

    /// Drain one already-buffered observation without additional socket I/O.
    pub fn take_wheel_steps(
        &mut self,
    ) -> Result<Option<(TransactionId, ShellWheelSteps)>, ShellClientError> {
        let at = self
            .inbox
            .iter()
            .position(|item| matches!(item, Inbound::WheelSteps(_, _)));
        let Some(Inbound::WheelSteps(transaction, steps)) =
            at.and_then(|index| self.inbox.remove(index))
        else {
            return if self.wire.peer_closed() {
                Err(ShellClientError::PeerClosed)
            } else {
                Ok(None)
            };
        };
        Ok(Some((transaction, steps)))
    }

    /// Atomically own the answer to one wheel event: its acknowledgement, and
    /// before it the one step a consumed event (disposition 1) allows. `step`
    /// is the request's own transaction and the generation of the indicator
    /// snapshot the bar is showing. The result arrives as an indicator
    /// activation outcome; never repeat a refused step.
    pub fn enqueue_wheel_response(
        &mut self,
        transaction: TransactionId,
        event: &ShellWheelSteps,
        disposition: u16,
        step: Option<(TransactionId, u64)>,
    ) -> Result<Admission, ShellClientError> {
        if step.is_some() && disposition != 1 {
            return Err(ShellClientError::WrongDirection);
        }
        let outbound = Outbound::WheelResponse {
            transaction,
            ack: event.acknowledge(disposition),
            step: step.map(|(transaction, snapshot_generation)| {
                (
                    transaction,
                    ShellIndicatorStep {
                        grant: event.grant,
                        event_id: event.event_id,
                        snapshot_generation,
                    },
                )
            }),
        };
        self.admit(outbound, true)
    }

    /// The opt-in image adapter, when this connection was built by
    /// an image-enabled constructor.
    pub fn image_adapter(&self) -> Option<&files::image_adapter::ImageAdapter> {
        self.image.as_ref()
    }

    /// Whether the authenticated connection completed its control-ring cutover.
    pub fn uses_control_ring(&self) -> bool {
        #[cfg(all(
            target_os = "linux",
            target_pointer_width = "64",
            target_has_atomic = "64"
        ))]
        {
            self.wire.uses_control_ring()
        }
        #[cfg(not(all(
            target_os = "linux",
            target_pointer_width = "64",
            target_has_atomic = "64"
        )))]
        {
            false
        }
    }

    /// The image channel socket, for external readiness loops. The
    /// session socket remains available through `AsFd`; neither
    /// interest is folded onto the other descriptor.
    pub fn image_poll_fd(&self) -> Option<BorrowedFd<'_>> {
        self.image.as_ref().and_then(|adapter| adapter.poll_fd())
    }

    /// Both sockets' readiness for an external event loop.
    pub fn image_readiness(&self) -> Result<Option<ImageReadiness<'_>>, ShellClientError> {
        let Some(adapter) = &self.image else {
            return Ok(None);
        };
        Ok(Some(ImageReadiness {
            session: self.io_interest()?,
            image_fd: adapter.poll_fd(),
            image_events: {
                let flags = adapter.poll_events();
                #[cfg(all(
                    target_os = "linux",
                    target_pointer_width = "64",
                    target_has_atomic = "64"
                ))]
                let flags = flags | self.wire.control_events();
                flags
            },
        }))
    }

    /// Forget a settled ring offer, freeing its producer record. The
    /// producer validates the settled state first: a refused forget
    /// of a live offer must not destroy the identity its cancellation
    /// still needs.
    pub fn image_forget(&mut self, offer: u64) -> Result<(), ImageAdapterError> {
        let adapter = self.image.as_mut().ok_or(ImageAdapterError::NotEnabled)?;
        if let Some(dma) = &mut adapter.dma {
            dma.producer_mut()
                .ok_or(ImageAdapterError::Closed)?
                .forget(offer)?;
            dma.forget_offer(offer);
            Ok(())
        } else {
            adapter.ring_forget(offer)
        }
    }

    /// Queue one owned-ring upload: `pixels` (exactly
    /// `width * height * 4` bytes) are copied into a free ring slot
    /// and the offer record is written to the control file. Returns
    /// the producer-assigned offer id. The image is adoptable only
    /// once [`image_ring_offer`](Self::image_ring_offer) reports
    /// `RingOfferState::Settled` (successful status and the exact
    /// successful `SlotReleased` both observed).
    pub fn image_upload_ring(
        &mut self,
        upload: RingUpload,
        pixels: &[u8],
        now: std::time::Instant,
    ) -> Result<u64, ImageAdapterError> {
        let adapter = self.image.as_mut().ok_or(ImageAdapterError::NotEnabled)?;
        if self.wire.peer_closed() {
            return Err(ImageAdapterError::Closed);
        }
        let offer = adapter.upload_ring(&mut self.wire, upload, pixels, now)?;
        let _ = self.poll_io();
        Ok(offer)
    }

    /// Direct-fill variant of [`image_upload_ring`](Self::image_upload_ring):
    /// `fill` writes pixels directly into the mapped ring slot, so
    /// the producer performs no copy. `byte_len` is the exact filled
    /// extent and must equal `width * height * 4`.
    pub fn image_upload_ring_fill(
        &mut self,
        upload: RingUpload,
        byte_len: usize,
        now: std::time::Instant,
        fill: impl FnOnce(&mut [u8]),
    ) -> Result<u64, ImageAdapterError> {
        let adapter = self.image.as_mut().ok_or(ImageAdapterError::NotEnabled)?;
        if self.wire.peer_closed() {
            return Err(ImageAdapterError::Closed);
        }
        let offer = adapter.upload_ring_fill(&mut self.wire, upload, byte_len, now, fill)?;
        let _ = self.poll_io();
        Ok(offer)
    }

    /// One ring offer, including adoptability.
    pub fn image_ring_offer(&self, offer: u64) -> Option<RingOfferInfo> {
        self.image
            .as_ref()
            .and_then(|adapter| adapter.ring_offer(offer))
    }

    /// Withdrawn at shell revision 10: the shell CPU image source is
    /// the owned ring ([`image_upload_ring`](Self::image_upload_ring)).
    /// Kept only so existing callers get an explicit refusal with
    /// their descriptor returned, never a sealed fallback.
    pub fn image_begin(
        &mut self,
        _metadata: ProducerMetadata,
        source: std::os::fd::OwnedFd,
        _now: std::time::Instant,
    ) -> Result<ImageBeginAdmission, ImageBeginError> {
        let error = if self.image.is_none() {
            ImageAdapterError::NotEnabled
        } else {
            ImageAdapterError::Refused
        };
        Err(ImageBeginError {
            error,
            source: Some(source),
        })
    }

    /// Queue a ResourceCancel naming a live image offer. Queue room
    /// is reserved before the producer marks the offer, so a Busy
    /// refusal leaves the offer unmarked and sendable.
    pub fn image_cancel(
        &mut self,
        offer: u64,
        now: std::time::Instant,
    ) -> Result<Ticket, ShellClientError> {
        if self.image.as_ref().is_some_and(|a| a.dma.is_some()) {
            return self.image_cancel_dma_buf(offer, now);
        }

        if self.image.is_none() {
            return Err(ShellClientError::InvalidArgument(
                "image adapter not enabled",
            ));
        }
        self.image
            .as_mut()
            .expect("adapter checked above")
            .advance_clock(now)
            .map_err(|_| ShellClientError::InvalidArgument("image clock"))?;
        let adapter = self.image.as_ref().expect("adapter checked above");
        let info = adapter
            .ring_offer(offer)
            .ok_or(ShellClientError::InvalidArgument("unknown image offer"))?;
        let identity = adapter
            .ring_identity()
            .ok_or(ShellClientError::InvalidArgument("unknown image offer"))?;
        let record =
            ShellContentRecord::ResourceCancel(sophia_shell_protocol::ContentResourceCancel {
                grant: sophia_shell_protocol::ContentGrant {
                    connection_epoch: identity.connection_epoch,
                    content_grant_epoch: identity.content_grant_epoch,
                },
                resource: sophia_shell_protocol::ContentResourceId {
                    id: info.resource,
                    generation: info.resource_generation,
                },
            });
        // Prepare the queue slot before marking the offer: a
        // saturated queue leaves the offer unmarked and sendable.
        let outbound = Outbound::Content(TransactionId::from_raw(offer), record);
        let control = outbound.is_control();
        let units = self.wire.encode(outbound)?;
        let prepared = match self.output.prepare(units, control, &mut self.ledger) {
            Ok(prepared) => prepared,
            Err(error) => {
                self.wire.cancel_encoded();
                return Err(error);
            }
        };
        // No producer marking: settlement arrives as the resource's
        // terminal status (which may carry this cancel transaction)
        // plus the exact SlotReleased, matched by grant and resource.
        let admission = self.output.commit(prepared, &mut self.ledger);
        self.wire.commit_encoded();
        Ok(admission.first)
    }

    fn image_tick(
        &mut self,
        now: std::time::Instant,
        _can_discover: bool,
    ) -> Result<(), ShellClientError> {
        if let Some(adapter) = &mut self.image {
            adapter.tick(&mut self.wire, &self.ledger, now)?;
            #[cfg(all(
                target_os = "linux",
                target_pointer_width = "64",
                target_has_atomic = "64"
            ))]
            if _can_discover
                && matches!(
                    self.welcome.selected_revision,
                    10 | sophia_shell_protocol::shell_files::SHELL_FRAME_REVISION
                )
            {
                adapter.discover_control(&mut self.wire, now)?;
            }
        }
        Ok(())
    }

    /// Bounded nonblocking progress. A queue limit is a protocol failure, not
    /// permission to discard an accepted outcome. Each call runs at most 32
    /// transport rounds, each limited to 256 KiB and 64 syscalls per direction.
    pub fn poll_io(&mut self) -> Result<(), ShellClientError> {
        let now = std::time::Instant::now();
        // Preflight the adapter clock before the wire can transmit
        // or consume anything on this drive.
        if let Some(adapter) = &mut self.image {
            adapter
                .advance_clock(now)
                .map_err(|_| ShellClientError::InvalidArgument("image clock"))?;
        }
        let result = self
            .wire
            .poll_io(&mut self.output, &mut self.inbox, &mut self.ledger, None);
        if result.is_ok() {
            self.image_tick(now, true)?;
        }
        result
    }

    /// Nonblocking external-loop dispatch, with caller time and a shared
    /// per-call byte budget. At most `byte_budget` bytes and 32 syscall attempts
    /// per direction are spent across all internal rounds (at most 32).
    /// `now` is used for every retry decision in this call, without a clock read.
    /// Successive supplied times must not decrease. Backward time or a value
    /// that cannot represent a 256 ms retry is rejected without state changes.
    /// Zero budget permits local work but no socket I/O. Query `io_interest` and
    /// drain typed events before sleeping, and service again by `wake_deadline`.
    ///
    /// Use `take_*` receive methods with this API: `poll_*` and `wait_for_io`
    /// invoke the default clock/budget driver. If mixing drivers, supplied time
    /// must follow the real `Instant` timeline; simulated time requires using
    /// only `dispatch` and non-driving receive methods after connection setup.
    pub fn dispatch(
        &mut self,
        now: std::time::Instant,
        byte_budget: usize,
    ) -> Result<(), ShellClientError> {
        if let Some(adapter) = &mut self.image {
            adapter
                .advance_clock(now)
                .map_err(|_| ShellClientError::InvalidArgument("image clock"))?;
        }
        self.wire.arm_event_reads();
        let result = self.wire.poll_io(
            &mut self.output,
            &mut self.inbox,
            &mut self.ledger,
            Some((now, byte_budget)),
        );
        if result.is_ok() {
            self.image_tick(now, byte_budget >= 48)?;
        }
        result
    }
}

/// Borrow for readiness monitoring. Only the private r17 sheet profile
/// additionally permits querying socket type, peer pidfd and the control
/// socket’s fstat identity to verify the same socket at receipt.
/// The SDK retains exclusive I/O. Do not read, write,
/// close, duplicate or change its flags outside the SDK. The connection keeps
/// ownership; unregister it from an external event loop before dropping it.
impl AsFd for ShellConnection {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.wire.as_fd()
    }
}

fn client_record(record: &ShellContentRecord) -> bool {
    matches!(
        record,
        ShellContentRecord::AllocationRequest(_)
            | ShellContentRecord::ResourceCancel(_)
            | ShellContentRecord::ResourceRetire(_)
            | ShellContentRecord::CandidateBegin(_)
            | ShellContentRecord::CandidateChunk(_)
            | ShellContentRecord::CandidateEnd(_)
            | ShellContentRecord::FrameDemand(_)
            | ShellContentRecord::FrameDemandCancel(_)
            | ShellContentRecord::ActionAck(_)
    )
}

fn server_record(record: &ShellContentRecord) -> bool {
    matches!(
        record,
        ShellContentRecord::AdmissionRefused(_)
            | ShellContentRecord::Limits(_)
            | ShellContentRecord::OutputFacts(_)
            | ShellContentRecord::AllocationResult(_)
            | ShellContentRecord::ResourceStatus(_)
            | ShellContentRecord::ResourceReleased(_)
            | ShellContentRecord::CandidateOutcome(_)
            | ShellContentRecord::FramePermit(_)
            | ShellContentRecord::Action(_)
    )
}

/// What [`ShellConnection::connect_from_env`] selects and what it needs to
/// open it. Exposed so the selection rule below is testable directly, with
/// no process-global environment mutation: `std::env::set_var`/`remove_var`
/// are `unsafe` since edition 2024, and this workspace forbids unsafe code
/// outright.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum EnvWireSelection {
    Files { socket: std::ffi::OsString },
}

/// The pure selection rule behind [`ShellConnection::connect_from_env`]:
/// `socket` (the retired `SOPHIA_SHELL_SOCKET` value) must be absent and
/// `files_socket` (`SOPHIA_SHELL_9P_SOCKET`) must be given. Kept apart from
/// actually reading the environment so it is directly testable; see this
/// crate's `tests/connection.rs`.
pub fn select_env_wire(
    socket: Option<std::ffi::OsString>,
    files_socket: Option<std::ffi::OsString>,
) -> Result<EnvWireSelection, ShellClientError> {
    match (socket, files_socket) {
        (Some(_), _) => Err(ShellClientError::Environment(
            "SOPHIA_SHELL_SOCKET is retired; use SOPHIA_SHELL_9P_SOCKET",
        )),
        (None, None) => Err(ShellClientError::Environment(
            "SOPHIA_SHELL_9P_SOCKET is missing",
        )),
        (None, Some(path)) => Ok(EnvWireSelection::Files { socket: path }),
    }
}

/// The number of bytes `connect_files`/`connect_from_env` will read from
/// `api` before giving up. The real line
/// (`sophia-shell-files version=<u16> role=<role> epoch=<u64>
/// fd_transfer=none\n`) stays well under this, so a well-formed line always
/// reads whole in one 9P read; a read that fills the whole budget is treated
/// as oversize/malformed rather than silently truncated.
pub const SHELL_FILES_API_LINE_MAX_BYTES: u32 = 256;

/// Parses the `api` file's one line strictly: the exact key set and order
/// `sophia-shell-files version=<SHELL_FILE_API_VERSION> role=<role>
/// epoch=<connection epoch> fd_transfer=none`, terminated by exactly one
/// trailing newline and nothing else. Returns the connection epoch every
/// record header of this attach must carry.
pub fn parse_shell_files_api_line(bytes: &[u8]) -> Result<u64, ShellClientError> {
    parse_files_api(bytes).map(|(epoch, _)| epoch)
}

fn parse_files_api(bytes: &[u8]) -> Result<(u64, &str), ShellClientError> {
    if bytes.len() >= SHELL_FILES_API_LINE_MAX_BYTES as usize {
        return Err(ShellClientError::Protocol("api line oversize"));
    }
    let text =
        std::str::from_utf8(bytes).map_err(|_| ShellClientError::Protocol("api line not utf-8"))?;
    let line = text
        .strip_suffix('\n')
        .ok_or(ShellClientError::Protocol("api line missing newline"))?;
    let mut fields = line.split(' ');
    if fields.next() != Some("sophia-shell-files") {
        return Err(ShellClientError::Protocol("api line missing family"));
    }
    let version: u16 = fields
        .next()
        .and_then(|field| field.strip_prefix("version="))
        .and_then(|value| value.parse().ok())
        .ok_or(ShellClientError::Protocol("api line missing version"))?;
    if version != sophia_shell_protocol::shell_files::SHELL_FILE_API_VERSION {
        return Err(ShellClientError::Protocol("api line version mismatch"));
    }
    let role = fields
        .next()
        .and_then(|field| field.strip_prefix("role="))
        .filter(|role| {
            !role.is_empty() && role.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
        .ok_or(ShellClientError::Protocol("api line missing role"))?;
    let epoch: u64 = fields
        .next()
        .and_then(|field| field.strip_prefix("epoch="))
        .and_then(|value| value.parse().ok())
        .filter(|epoch| *epoch != 0)
        .ok_or(ShellClientError::Protocol(
            "api line missing a nonzero epoch",
        ))?;
    if fields.next() != Some("fd_transfer=none") {
        return Err(ShellClientError::Protocol("api line missing fd_transfer"));
    }
    if fields.next().is_some() {
        return Err(ShellClientError::Protocol("api line has extra fields"));
    }
    Ok((epoch, role))
}

/// Validate the opt-in image shape against the negotiated offer:
/// the offer must span revision 10, require the owned-ring bit and
/// not require the DMA-BUF bit, and the config must be internally sound.
fn validate_image_options(
    options: &ShellClientOptions,
    image: &ShellImageConfig,
) -> Result<(), ShellClientError> {
    let frame = options.required_capabilities
        & sophia_shell_protocol::shell_files::SHELL_FRAME_CAPABILITY
        != 0;
    if options.required_capabilities
        & sophia_shell_protocol::shell_files::SHELL_FRAME_TERMINAL_ONLY_CAPABILITY
        != 0
        && !frame
    {
        return Err(ShellClientError::InvalidArgument(
            "terminal-only requires SFT",
        ));
    }
    if options.required_capabilities
        & sophia_shell_protocol::shell_files::SHELL_FRAME_LEAN_CAPABILITY
        != 0
        && options.required_capabilities
            & sophia_shell_protocol::shell_files::SHELL_FRAME_TERMINAL_ONLY_CAPABILITY
            == 0
    {
        return Err(ShellClientError::InvalidArgument(
            "lean requires terminal-only",
        ));
    }
    let revision = if frame {
        sophia_shell_protocol::shell_files::SHELL_FRAME_REVISION
    } else {
        sophia_shell_protocol::SOPHIA_SHELL_OWNED_RING_REVISION
    };
    if options.minimum_revision > revision
        || options.maximum_revision < revision
        || (frame && image.ring_slots != 2)
        || options.required_capabilities & IMAGE_CAPABILITY_OWNED_RING == 0
        || image.transfer_timeout_ms == 0
        || image.formats_capacity < 64
    {
        return Err(ShellClientError::InvalidArgument("image adapter options"));
    }
    Ok(())
}

/// Readiness for both sockets of an image-enabled connection. The
/// session interest is the ordinary 9P interest; the image socket is
/// exposed separately rather than folded onto the 9P descriptor.
pub struct ImageReadiness<'a> {
    pub session: IoInterest,
    pub image_fd: Option<BorrowedFd<'a>>,
    pub image_events: sophia_image_producer::ReadyEvents,
}

#[path = "files/image_dma_api.rs"]
mod image_dma_api;

#[cfg(all(target_os = "linux", feature = "experimental-panel-st1"))]
pub mod private_panel;
