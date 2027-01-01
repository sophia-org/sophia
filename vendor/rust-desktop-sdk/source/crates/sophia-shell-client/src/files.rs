//! The native 9P2000.L file wire for `sophia_shell_fs_v1`: the second
//! connection. It speaks the shell file contract directly
//! over [`sophia_9p_client::pipeline::Pipeline`] -- no IPC frame, `IpcMessageKind` or
//! frame codec ever appears here.
//!
//! Everything client-to-server goes through the attach's single
//! `transaction`/`submit` custody cycle, one candidate record at a time (the
//! state machine mirrors `tests/support/shell_file_peer.rs`'s working sequence:
//! walk+open `transaction`, write the record, write `submit`, observe
//! `Submitted`, ack, clunk). Image sources travel through the authenticated
//! ISB channel. Exactly one `Tread` stays outstanding on
//! `events`; every decoded event becomes the same typed [`Inbound`] the socket
//! wire produces.
//!
//! This module owns the shared types and the connect-independent parts
//! (`encode`/`commit_encoded`); `connect`, the `poll_io` driving loop, the
//! submission state machine, image adapter and event dispatch each
//! live in their own submodule, all as further `impl FileWire` blocks over
//! the one type defined here.

use std::collections::{HashSet, VecDeque};
use std::time::{Duration, Instant};

use sophia_9p_client::pipeline::{Pipeline, Reply};
use sophia_9p_records::{Fid, Tag};

use sophia_shell_protocol::shell_files::*;
use sophia_shell_protocol::{
    CatalogContentCandidate, ContentActionAck, ContentCandidate, ShellCatalogActionRecord,
    ShellContentRecord, ShellIndicatorActivation, TransactionId,
};

use crate::custody::Custody;
use crate::wire::Outbound;
use crate::{ShellClientError, ShellClientOptions, client_record};

mod batch;
#[cfg(feature = "experimental-output-bindings")]
mod bindings;
mod budget;
mod connect;
mod connecting;
pub(crate) mod image_adapter;
pub use connecting::Connecting;
mod descriptor;
mod drive;
mod events;
mod frames;
#[cfg(all(
    target_os = "linux",
    target_arch = "x86_64",
    feature = "experimental-output-bindings"
))]
pub(crate) mod lending;
mod native_launcher;
mod opening;
#[cfg(all(
    target_os = "linux",
    target_arch = "x86_64",
    feature = "experimental-target-pointer"
))]
mod pointer;
#[cfg(all(
    target_os = "linux",
    target_arch = "x86_64",
    feature = "experimental-target-pointer"
))]
pub use pointer::PointerInput;
#[cfg(all(target_os = "linux", target_arch = "x86_64", feature = "panel-pull"))]
mod pull;
mod status;
pub use status::ShellStatus;
#[cfg(feature = "experimental-panel-sheet")]
mod sheet;
#[cfg(all(
    target_os = "linux",
    target_arch = "x86_64",
    feature = "experimental-output-bindings"
))]
pub(crate) mod streams;
mod submission;
#[cfg(feature = "experimental-panel-transfer")]
mod transfer;

use opening::Opening;

impl ShellClientOptions {
    fn validate_role(&self, role: &str) -> Result<(), ShellClientError> {
        #[cfg(feature = "experimental-output-bindings")]
        if bindings::offered(self) {
            return bindings::validate_offer(self, role);
        }
        #[cfg(all(target_os = "linux", target_arch = "x86_64", feature = "panel-pull"))]
        if self.required_capabilities & (3 << 28) != 0
            && (role
                != if self.required_capabilities == pull::LAUNCHER {
                    "launcher"
                } else {
                    "bar"
                }
                || self.minimum_revision != self.maximum_revision
                || pull::revision(self.required_capabilities) != Some(self.minimum_revision))
        {
            return Err(ShellClientError::MissingCapability);
        }
        let edge = Self::edge(self.handshake_timeout);
        if role == "edge" {
            if self.required_capabilities != edge.required_capabilities {
                return Err(ShellClientError::MissingCapability);
            }
            if *self != edge {
                return Err(ShellClientError::UnsupportedRevision);
            }
        } else if self.required_capabilities == edge.required_capabilities {
            return Err(ShellClientError::MissingCapability);
        }
        Ok(())
    }

    fn validate_welcome(
        &self,
        descriptor: bool,
        native: bool,
        negotiated: &ShellFileNegotiated,
    ) -> Result<(), ShellClientError> {
        #[cfg(feature = "experimental-output-bindings")]
        if bindings::offered(self) {
            return bindings::validate_negotiated(self, negotiated);
        }
        let welcome = &negotiated.welcome;
        if !(self.minimum_revision..=self.maximum_revision).contains(&welcome.selected_revision) {
            return Err(ShellClientError::UnsupportedRevision);
        }
        if welcome.capabilities & self.required_capabilities != self.required_capabilities {
            return Err(ShellClientError::MissingCapability);
        }
        if *self == Self::edge(self.handshake_timeout) {
            if welcome.capabilities != self.required_capabilities {
                return Err(ShellClientError::MissingCapability);
            }
            if !negotiated.limits_published {
                return Err(ShellClientError::Protocol("edge requires Limits"));
            }
        }
        frames::validate_negotiated(self, negotiated)?;
        if descriptor {
            descriptor::validate_negotiated(self, negotiated)?;
        }
        native_launcher::validate_negotiated(native, self, negotiated)
    }
}

const O_RDONLY: u32 = 0;
const O_WRONLY: u32 = 1;
const O_RDWR: u32 = 2;
/// Bounds how many internal state-machine rounds one `poll_io` call may
/// spend chaining local progress (reply arrived -> next request queued ->
/// maybe already answered). Never blocks; only limits work per call.
const MAX_ROUNDS: usize = 32;

fn is_disconnect(kind: std::io::ErrorKind) -> bool {
    use std::io::ErrorKind::*;
    matches!(
        kind,
        UnexpectedEof | WriteZero | BrokenPipe | ConnectionReset | ConnectionAborted
    )
}

/// One queued unit awaiting processing, mirroring `ClientOutbox`'s FIFO
/// one-for-one: the raw bytes live in the outbox, this only carries what the
/// file wire needs to drive it once its turn comes.
#[derive(Clone, Copy, Debug)]
enum QueuedKind {
    /// A whole encoded candidate record, ready for transaction+submit.
    Record,
}

/// The first and largest pause before retrying a write the session refused
/// with `EAGAIN`. A retry also goes early once an event has been consumed,
/// since that is what frees journal room or a permit; it never goes in the
/// same pass that saw the refusal.
const RETRY_FIRST: Duration = Duration::from_millis(4);
const RETRY_MAX: Duration = Duration::from_millis(256);
/// Under lean, how long an automatic ACK waits for a commit to carry it
/// before going out alone; well under the host's 2 s ACK progress timeout.
const LEAN_ACK_HOLD: Duration = Duration::from_millis(250);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum SubmissionPhase {
    Opening(Opening),
    WriteRecord {
        tag: Tag,
        fid: Fid,
    },
    /// Both writes are issued; replies may arrive in either order.
    WritePair {
        record_tag: Tag,
        submit_tag: Tag,
        fid: Fid,
        record_ok: Option<bool>,
        reply: Option<SubmitReply>,
    },
    /// `submit` is on the wire: from here the session may hold custody.
    WriteSubmit {
        tag: Tag,
        fid: Fid,
    },
    /// `submit` was refused with `EAGAIN`: nothing transferred, the staged
    /// record is kept, and the same submit goes again once `not_before`
    /// passes or an event is consumed after `progress`.
    RetryWait {
        fid: Fid,
        not_before: Instant,
        progress: u64,
        /// The `poll_io` pass that saw the refusal; a retry needs a later one.
        pass: u64,
    },
    /// `submit` returned `Rwrite`; waiting for the `Submitted` event.
    AwaitSubmitted,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum SubmitReply {
    Write(u32),
    Error(sophia_9p_records::Errno),
    Invalid,
}

enum Current {
    Submission {
        bytes: Box<[u8]>,
        submission_id: u64,
        /// The record's kind, which its `Submitted` event must name.
        kind: u16,
        ticket: u64,
        /// The exact `submit` bytes, once built, for an `EAGAIN` retry.
        submit: Vec<u8>,
        submit_fid: Fid,
        phase: SubmissionPhase,
        /// The `Submitted` event for this submission was observed (it may
        /// precede the `submit` reply). Custody is then settled for good.
        submitted: bool,
        /// A complete submit reply establishes custody even if the journal
        /// or the paired record reply is lost before disconnect.
        accepted: bool,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum FetchPhase {
    NotStarted,
    Walk {
        tag: Tag,
        fid: Fid,
    },
    Open {
        tag: Tag,
        fid: Fid,
    },
    /// Reading at `buf.len()`; a positive short read is not the end.
    Read {
        tag: Tag,
        fid: Fid,
        count: u32,
    },
    /// Exactly the feed's cap is held: one 1-byte read must find the end.
    Probe {
        tag: Tag,
        fid: Fid,
    },
}

/// Fetching the snapshot object one `ObjectPublished` announced.
struct ObjectFetch {
    feed: ShellFileKind,
    generation: u64,
    qid: u64,
    phase: FetchPhase,
    buf: Vec<u8>,
    /// Fetches restarted after a node-specific `ESTALE`/`EAGAIN`.
    restarts: u8,
    /// Explicit callers inspect failures and decide whether to retry.
    caller_requested: bool,
}

/// Snapshot feeds the file wire fetches, and each one's encoded cap
/// (docs/sophia-shell-files.md, snapshot objects).
const FEEDS: &[(ShellFileKind, usize)] = &[
    (ShellFileKind::Outputs, SHELL_FILE_OUTPUTS_MAX_BYTES),
    (ShellFileKind::Catalog, SHELL_FILE_MAX_OBJECT_BYTES),
    (ShellFileKind::Indicators, SHELL_FILE_INDICATORS_MAX_BYTES),
    (ShellFileKind::Descriptors, SHELL_FILE_DESCRIPTORS_MAX_BYTES),
    (ShellFileKind::Tabs, SHELL_FILE_TABS_MAX_BYTES),
    (ShellFileKind::Shortcuts, SHELL_FILE_SHORTCUTS_MAX_BYTES),
    (
        ShellFileKind::FocusedLabels,
        SHELL_FILE_FOCUSED_LABELS_MAX_BYTES,
    ),
    #[cfg(feature = "experimental-output-bindings")]
    (
        ShellFileKind::OutputBindings,
        SHELL_FILE_OUTPUT_BINDINGS_MAX_BYTES,
    ),
];

fn feed_index(kind: ShellFileKind) -> Option<usize> {
    FEEDS.iter().position(|(feed, _)| *feed == kind)
}

/// How many times one announcement's fetch restarts after the node itself
/// answers `ESTALE` or `EAGAIN` before the connection fails closed.
const MAX_FETCH_RESTARTS: u8 = 2;

pub(crate) struct FileWire {
    #[cfg(feature = "experimental-panel-sheet")]
    sheet: Option<Box<sheet::Discovery>>,
    #[cfg(feature = "experimental-panel-transfer")]
    trial: Option<Box<transfer::Channel>>,
    #[cfg(all(target_os = "linux", target_arch = "x86_64", feature = "panel-pull"))]
    pull: Option<pull::Panel>,
    #[cfg(all(target_os = "linux", target_arch = "x86_64", feature = "panel-pull"))]
    pair_limits: Option<Box<sophia_shell_protocol::ContentLimits>>,
    #[cfg(all(
        target_os = "linux",
        target_arch = "x86_64",
        feature = "experimental-target-pointer"
    ))]
    pointer: Option<Box<pointer::Pointer>>,
    #[cfg(feature = "experimental-output-bindings")]
    bindings: Option<bindings::Bindings>,
    pipeline: Pipeline,
    epoch: u64,
    /// The negotiated capabilities: which snapshot feeds may be announced.
    capabilities: u64,
    revision: u16,
    frame_max_bytes: usize,
    /// Session's pre-admitted API role; bit 0 on a content bar is not enough.
    #[cfg(all(
        target_os = "linux",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    panel: bool,
    descriptor: bool,
    native_launcher: bool,
    root: Fid,
    events_fid: Fid,
    submit_fid: Fid,
    frame_submit: Option<(Fid, u32)>,
    ack_fid: Fid,
    reusable_transactions: bool,
    transaction_fid: Option<Fid>,
    next_submission_id: u64,

    // Inbound: one Tread outstanding on `events`, whole-record reassembly.
    read_tag: Option<Tag>,
    read_offset: u64,
    event_buf: Vec<u8>,
    /// Reused only within one drain; capacity is bounded by pipeline credits.
    reply_scratch: Vec<(Tag, Reply)>,
    /// Every event through this sequence has been handled.
    ack_ready: u64,
    acked: u64,
    ack_confirmed: u64,
    automatic_ack: bool,
    automatic_objects: bool,
    automatic_events: bool,
    retained_event: Option<(u64, events::Event)>,
    retained_event_consumed: bool,
    ack_tag: Option<Tag>,
    /// The current lean commit carries an unconfirmed ACK in its header word;
    /// `queue_ack` holds off until that write answers.
    folded_ack: bool,
    /// Since when an automatic ACK has been held for a lean commit to carry.
    ack_held_since: Option<Instant>,
    object_fetch: Option<ObjectFetch>,
    status_fetch: Option<status::StatusFetch>,
    status: Option<status::ShellStatus>,
    snapshot_failure: Option<crate::SnapshotFetchFailure>,
    pending_objects: [Option<ShellFileObjectPublished>; FEEDS.len()],
    verified_objects: [Option<ShellFileObjectPublished>; FEEDS.len()],
    attempted_objects: [bool; FEEDS.len()],
    /// Per feed (`FEEDS` order): the ack bound an announcement not yet
    /// fetched imposes (its sequence minus one), kept at the earliest such
    /// announcement until the newest one is fetched and verified.
    holds: [Option<u64>; FEEDS.len()],
    /// Events handled so far; an `EAGAIN` retry waits for this to move.
    progress: u64,
    /// `poll_io` calls so far.
    pass: u64,
    /// New admission or an exhausted drive needs another local service pass.
    service_pending: bool,
    /// Re-arm the `events` read only alongside a queued request or when the
    /// caller is about to wait, so the re-arm shares the host's wake with
    /// the next write instead of costing one of its own.
    deferred_reads: bool,
    /// The caller is about to wait: a deferred re-arm must go out now.
    arm_reads: bool,
    /// Explicit dispatch time for this pass; absent for the convenience driver.
    dispatch_time: Option<Instant>,
    /// Monotonicity check for successive caller-supplied times.
    last_dispatch_time: Option<Instant>,
    /// A `Submitted` found among the buffered events while the submit reply
    /// was being settled, before normal intake reaches it; intake accepts
    /// that one event once.
    early_submitted: Option<(u64, u16)>,
    /// The sequence of the latest `Submitted` event handled. The export
    /// keeps the accepted candidate, and refuses a new `transaction` open
    /// with `EBUSY`, until that event is acknowledged (export.rs, the
    /// `Transaction` open; docs/sophia-wm-files.md: a later ID cannot
    /// replace unacknowledged candidate custody).
    submitted_sequence: u64,

    // Outbound: a single lane, mirroring `ClientOutbox`'s FIFO order.
    pending: VecDeque<QueuedKind>,
    staged: Vec<QueuedKind>,
    current: Option<Current>,
    /// The next `EAGAIN` backoff.
    backoff: Duration,
    /// Custody changes for `poll_io` to record in the connection's ledger.
    custody: Vec<(u64, Custody)>,
    /// Settled front units for `poll_io` to release from the outbox.
    retire: usize,

    /// Tags whose reply we do not otherwise act on (fire-and-forget clunks):
    /// still drained from the pipeline so its own bookkeeping never grows
    /// without bound.
    forgettable: HashSet<Tag>,

    /// Image adapter enabled: image journal events are consumed and
    /// routed instead of delivered, and the staged discovery reader runs.
    pub(crate) image_enabled: bool,
    /// The owned-ring control write in flight, if any: walk, open,
    /// then one write of the adapter's pending record. Its terminal
    /// outcome is reported once in `control_outcome`.
    pub(crate) control_write: Option<ControlWrite>,
    pub(crate) control_fid: Option<sophia_9p_records::Fid>,
    pub(crate) control_outcome: Option<Result<(), u32>>,
    pub(crate) image_fetch: Option<image_adapter::ImageFetch>,
    pub(crate) image_discovery: Option<image_adapter::DiscoveryOutcome>,
    pub(crate) image_routed: VecDeque<image_adapter::Routed>,
    peer_closed: bool,
    /// An event failed to parse or apply: bytes after it prove nothing.
    event_fault: bool,
    /// A connection-ending failure, returned again by every later call.
    fatal: Option<ShellClientError>,
}

/// One owned-ring control write in flight: the current tag, the
/// phase it answers, and the exact bytes (an `EAGAIN` refusal retries
/// them unchanged).
pub(crate) struct ControlWrite {
    pub(crate) tag: Tag,
    pub(crate) phase: ControlPhase,
    pub(crate) fid: sophia_9p_records::Fid,
    pub(crate) bytes: Vec<u8>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ControlPhase {
    Walk,
    Open,
    Write,
}

/// Merges a `ContentGroup`'s Begin/Chunk*/End records into one whole
/// candidate, refusing locally if the parts are incoherent. Unlike
/// `crate::candidate::metadata`, this keeps placements: the wire needs the
/// whole value, not just lifecycle-tracking metadata.
fn assemble_candidate(
    records: &[ShellContentRecord],
) -> Result<ContentCandidate, ShellClientError> {
    let incoherent = || ShellClientError::WrongDirection;
    if records.len() < 2 {
        return Err(incoherent());
    }
    let Some(ShellContentRecord::CandidateBegin(begin)) = records.first() else {
        return Err(incoherent());
    };
    let Some(ShellContentRecord::CandidateEnd(end)) = records.last() else {
        return Err(incoherent());
    };
    if begin.grant != end.grant
        || begin.candidate_generation != end.candidate_generation
        || begin.surface_count != end.surface_count
        || begin.placement_count != end.placement_count
        || begin.target_count != end.target_count
    {
        return Err(incoherent());
    }
    let mut surfaces = Vec::new();
    let mut placements = Vec::new();
    let mut targets = Vec::new();
    for (ordinal, record) in records[1..records.len() - 1].iter().enumerate() {
        let ShellContentRecord::CandidateChunk(chunk) = record else {
            return Err(incoherent());
        };
        if chunk.grant != begin.grant
            || chunk.candidate_generation != begin.candidate_generation
            || chunk.chunk_ordinal as usize != ordinal
        {
            return Err(incoherent());
        }
        surfaces.extend_from_slice(&chunk.surfaces);
        placements.extend_from_slice(&chunk.placements);
        targets.extend_from_slice(&chunk.targets);
        if surfaces.len() > begin.surface_count as usize
            || placements.len() > begin.placement_count as usize
            || targets.len() > begin.target_count as usize
        {
            return Err(incoherent());
        }
    }
    if surfaces.len() != begin.surface_count as usize
        || placements.len() != begin.placement_count as usize
        || targets.len() != begin.target_count as usize
    {
        return Err(incoherent());
    }
    Ok(ContentCandidate {
        grant: begin.grant,
        candidate_generation: begin.candidate_generation,
        output: begin.output,
        facts_generation: begin.facts_generation,
        pacing_permit: begin.pacing_permit,
        interaction_generation: begin.interaction_generation,
        surfaces,
        placements,
        targets,
    })
}

impl FileWire {
    /// Releases `fid` without waiting for the answer. On a pipeline that has
    /// already failed there is nothing left to release, and the failure that
    /// ended it is reported where it happened, not as this housekeeping step.
    /// On a live pipeline a clunk that cannot be queued (a local bound) is an
    /// error: the fid would otherwise stay open on the server, holding its
    /// pin or staging, while this side forgot it.
    fn forget(&mut self, fid: Fid) -> Result<(), ShellClientError> {
        if self.pipeline.is_poisoned() {
            return Ok(());
        }
        let tag = self.pipeline.clunk(fid)?;
        self.forgettable.insert(tag);
        Ok(())
    }

    pub(crate) fn peer_closed(&self) -> bool {
        self.peer_closed
    }

    fn next_header(&mut self, kind: ShellFileKind) -> ShellFileHeader {
        let submission_id = self.next_submission_id;
        self.next_submission_id += 1;
        ShellFileHeader {
            kind,
            connection_epoch: self.epoch,
            submission_id,
            sequence: 0,
        }
    }

    pub(crate) fn encode(&mut self, outbound: Outbound) -> Result<Vec<Vec<u8>>, ShellClientError> {
        if let Some(error) = &self.fatal {
            return Err(error.clone());
        }
        self.cancel_encoded();
        self.encode_unit(outbound)
    }

    fn encode_unit(&mut self, outbound: Outbound) -> Result<Vec<Vec<u8>>, ShellClientError> {
        #[cfg(feature = "experimental-output-bindings")]
        self.refuse_submission()?;
        if self.capabilities == ShellClientOptions::EDGE_CAPABILITIES
            && !matches!(outbound, Outbound::Content(..) | Outbound::ContentGroup(..))
        {
            return Err(ShellClientError::MissingCapability);
        }
        if self.descriptor
            && (matches!(
                &outbound,
                Outbound::CatalogCandidateGroup { .. }
                    | Outbound::CatalogActionResponse { .. }
                    | Outbound::CatalogActivation(..)
            ) || (!matches!(
                &outbound,
                Outbound::Descriptor(_) | Outbound::IndicatorActivation(..)
            ) && self.capabilities
                & sophia_shell_protocol::SOPHIA_SHELL_CAPABILITY_CONTENT_SURFACE
                == 0))
        {
            return Err(ShellClientError::MissingCapability);
        }
        match outbound {
            Outbound::ImageBegin(body) => {
                let header = self.next_header(ShellFileKind::ImageBegin);
                let bytes = encode_shell_file_record_at_revision(
                    header,
                    &body,
                    sophia_shell_protocol::SOPHIA_SHELL_OWNED_RING_REVISION,
                )?;
                Ok(self.stage_records(vec![bytes]))
            }
            Outbound::CatalogActivation(transaction, activation) => {
                let header = self.next_header(ShellFileKind::CatalogActivate);
                let bytes = encode_shell_file_catalog_action(
                    header,
                    &ShellFileCatalogActionRecord {
                        transaction,
                        record: ShellCatalogActionRecord::Activate(activation),
                    },
                )?;
                Ok(self.stage_records(vec![bytes]))
            }
            Outbound::NativeActionResponse {
                transaction,
                ack,
                activation,
            } => {
                self.require_native_launcher()?;
                let mut records = Vec::with_capacity(2);
                if let Some((tx, activation)) = activation {
                    records.push(self.encode_native_record(&ShellFileNativeLauncherRecord {
                        transaction: tx,
                        record: sophia_shell_protocol::ShellNativeLauncherRecord::Activate(
                            activation,
                        ),
                    })?);
                }
                records.push(self.action_ack(transaction, ack)?);
                Ok(self.stage_records(records))
            }
            Outbound::Native(value) => {
                let bytes = self.encode_native_record(&value)?;
                Ok(self.stage_records(vec![bytes]))
            }
            Outbound::NativeCandidate(value) => {
                self.require_native_launcher()?;
                let header = self.next_header(ShellFileKind::NativeCandidate);
                let bytes = encode_shell_file_native_candidate(header, &value)?;
                Ok(self.stage_records(vec![bytes]))
            }
            Outbound::NativeResponse {
                transaction,
                ack,
                activation,
            } => {
                self.require_native_launcher()?;
                let mut records = Vec::with_capacity(2);
                if let Some((tx, activation)) = activation {
                    if activation.event != ack.event || activation.cause != 1 || tx == transaction {
                        return Err(ShellClientError::InvalidArgument(
                            "native response identity",
                        ));
                    }
                    records.push(self.encode_native_record(&ShellFileNativeLauncherRecord {
                        transaction: tx,
                        record: sophia_shell_protocol::ShellNativeLauncherRecord::Activate(
                            activation,
                        ),
                    })?);
                }
                records.push(self.encode_native_record(&ShellFileNativeLauncherRecord {
                    transaction,
                    record: sophia_shell_protocol::ShellNativeLauncherRecord::InputAck(ack),
                })?);
                Ok(self.stage_records(records))
            }
            Outbound::Descriptor(value) => {
                let kind = shell_file_descriptor_kind(&value.record);
                self.require_descriptor_kind(kind)?;
                if shell_file_class(kind) != ShellFileClass::Candidate {
                    return Err(ShellClientError::WrongDirection);
                }
                let header = self.next_header(kind);
                let bytes = encode_shell_file_descriptor(header, &value)?;
                Ok(self.stage_records(vec![bytes]))
            }
            Outbound::Content(transaction, record) => self.encode_content(transaction, record),
            Outbound::ContentGroup(transaction, records) => {
                let candidate = assemble_candidate(&records)?;
                let header = self.next_header(ShellFileKind::Candidate);
                let bytes = encode_shell_file_candidate(
                    header,
                    &ShellFileCandidate {
                        transaction,
                        candidate,
                    },
                )?;
                Ok(self.stage_records(vec![bytes]))
            }
            Outbound::IndicatorActivation(transaction, activation) => {
                let bytes = self.indicator_activate(transaction, activation)?;
                Ok(self.stage_records(vec![bytes]))
            }
            Outbound::ActionResponse {
                transaction,
                ack,
                activation,
            } => {
                let mut records = vec![self.action_ack(transaction, ack)?];
                if let Some((transaction, activation)) = activation {
                    records.push(self.indicator_activate(transaction, activation)?);
                }
                Ok(self.stage_records(records))
            }
            Outbound::WheelResponse {
                transaction,
                ack,
                step,
            } => {
                if !self.workspace_wheel() {
                    return Err(ShellClientError::MissingCapability);
                }
                let mut records = Vec::with_capacity(2);
                // Session refuses a step that follows its acknowledgement.
                if let Some((transaction, step)) = step {
                    let header = self.next_header(ShellFileKind::IndicatorStep);
                    records.push(encode_shell_file_indicator_step(
                        header,
                        &ShellFileIndicatorStep { transaction, step },
                    )?);
                }
                records.push(self.action_ack(transaction, ack)?);
                Ok(self.stage_records(records))
            }
            Outbound::CatalogCandidateGroup {
                transaction,
                begin,
                chunks,
                end,
            } => {
                let mut records = vec![ShellContentRecord::CandidateBegin(begin.content)];
                records.extend(chunks.into_iter().map(ShellContentRecord::CandidateChunk));
                records.push(ShellContentRecord::CandidateEnd(end));
                let candidate = CatalogContentCandidate {
                    candidate: assemble_candidate(&records)?,
                    catalog_generation: begin.catalog_generation,
                };
                let header = self.next_header(ShellFileKind::CatalogCandidate);
                let bytes = encode_shell_file_catalog_candidate(
                    header,
                    &ShellFileCatalogCandidate {
                        transaction,
                        candidate,
                    },
                )?;
                Ok(self.stage_records(vec![bytes]))
            }
            Outbound::CatalogActionResponse {
                transaction,
                ack,
                activation,
            } => {
                let mut records = vec![self.action_ack(transaction, ack)?];
                if let Some((transaction, activation)) = activation {
                    let header = self.next_header(ShellFileKind::CatalogActivate);
                    records.push(encode_shell_file_catalog_action(
                        header,
                        &ShellFileCatalogActionRecord {
                            transaction,
                            record: ShellCatalogActionRecord::Activate(activation),
                        },
                    )?);
                }
                Ok(self.stage_records(records))
            }
        }
    }

    /// Stages whole records, each its own unit and its own submission.
    fn stage_records(&mut self, records: Vec<Vec<u8>>) -> Vec<Vec<u8>> {
        self.staged
            .extend(std::iter::repeat_n(QueuedKind::Record, records.len()));
        records
    }

    fn action_ack(
        &mut self,
        transaction: TransactionId,
        ack: ContentActionAck,
    ) -> Result<Vec<u8>, ShellClientError> {
        #[cfg(all(
            target_os = "linux",
            target_arch = "x86_64",
            feature = "experimental-target-pointer"
        ))]
        self.refuse_direct_answer()?;
        let header = self.next_header(ShellFileKind::ActionAck);
        Ok(encode_shell_file_transaction(
            header,
            &ShellFileTransactionRecord {
                transaction,
                record: ShellContentRecord::ActionAck(ack),
            },
        )?)
    }

    fn indicator_activate(
        &mut self,
        transaction: TransactionId,
        activation: ShellIndicatorActivation,
    ) -> Result<Vec<u8>, ShellClientError> {
        if self.descriptor
            && self.capabilities
                & sophia_shell_protocol::SOPHIA_SHELL_CAPABILITY_INDICATOR_ACTIVATION
                == 0
        {
            return Err(ShellClientError::MissingCapability);
        }
        let header = self.next_header(ShellFileKind::IndicatorActivate);
        Ok(encode_shell_file_indicator_activate(
            header,
            &ShellFileIndicatorActivate {
                transaction,
                activation,
            },
        )?)
    }

    fn encode_content(
        &mut self,
        transaction: TransactionId,
        record: ShellContentRecord,
    ) -> Result<Vec<Vec<u8>>, ShellClientError> {
        if !client_record(&record) {
            return Err(ShellClientError::WrongDirection);
        }
        match record {
            ShellContentRecord::AllocationRequest(_) => {
                let header = self.next_header(ShellFileKind::AllocationRequest);
                let bytes = encode_shell_file_allocation_request(
                    header,
                    ShellFileTransactionRecord {
                        transaction,
                        record,
                    },
                )?;
                self.staged.push(QueuedKind::Record);
                Ok(vec![bytes])
            }
            ShellContentRecord::ResourceCancel(_) => {
                let header = self.next_header(ShellFileKind::ResourceCancel);
                let bytes = encode_shell_file_resource_cancel(
                    header,
                    &ShellFileTransactionRecord {
                        transaction,
                        record,
                    },
                )?;
                self.staged.push(QueuedKind::Record);
                Ok(vec![bytes])
            }
            ShellContentRecord::ResourceRetire(_) => {
                let header = self.next_header(ShellFileKind::ResourceRetire);
                let value = ShellFileTransactionRecord {
                    transaction,
                    record,
                };
                let bytes = encode_shell_file_resource_retire(header, &value)?;
                #[cfg(all(target_os = "linux", target_arch = "x86_64", feature = "panel-pull"))]
                if let ShellContentRecord::ResourceRetire(retire) = &value.record
                    && let Some(pair) = self.pull.as_mut().and_then(|p| p.pair.as_mut())
                {
                    pair.stage_retire(transaction, retire)?;
                }
                self.staged.push(QueuedKind::Record);
                Ok(vec![bytes])
            }
            ShellContentRecord::FrameDemand(_)
            | ShellContentRecord::FrameDemandCancel(_)
            | ShellContentRecord::ActionAck(_) => {
                #[cfg(all(
                    target_os = "linux",
                    target_arch = "x86_64",
                    feature = "experimental-target-pointer"
                ))]
                if matches!(record, ShellContentRecord::ActionAck(_)) {
                    self.refuse_direct_answer()?;
                }
                let kind = match record {
                    ShellContentRecord::FrameDemand(_) => ShellFileKind::FrameDemand,
                    ShellContentRecord::FrameDemandCancel(_) => ShellFileKind::FrameDemandCancel,
                    ShellContentRecord::ActionAck(_) => ShellFileKind::ActionAck,
                    _ => unreachable!("matched above"),
                };
                let header = self.next_header(kind);
                let bytes = encode_shell_file_transaction(
                    header,
                    &ShellFileTransactionRecord {
                        transaction,
                        record,
                    },
                )?;
                self.staged.push(QueuedKind::Record);
                Ok(vec![bytes])
            }
            // CandidateBegin/Chunk/End alone (outside a ContentGroup) have no
            // single-record file-wire shape: only a whole candidate does.
            ShellContentRecord::CandidateBegin(_)
            | ShellContentRecord::CandidateChunk(_)
            | ShellContentRecord::CandidateEnd(_) => Err(ShellClientError::UnsupportedOnWire),
            _ => Err(ShellClientError::WrongDirection),
        }
    }

    pub(crate) fn reserve_encoded(&mut self) -> Result<(), ShellClientError> {
        self.pending
            .try_reserve(self.staged.len())
            .map_err(|_| ShellClientError::QueueSaturated)
            .inspect_err(|_| self.cancel_encoded())
    }

    pub(crate) fn commit_encoded(&mut self) {
        #[cfg(all(target_os = "linux", target_arch = "x86_64", feature = "panel-pull"))]
        if let Some(pair) = self.pull.as_mut().and_then(|p| p.pair.as_mut()) {
            pair.commit();
        }
        #[cfg(all(
            target_os = "linux",
            target_arch = "x86_64",
            feature = "experimental-target-pointer"
        ))]
        if let Some(pointer) = &mut self.pointer {
            pointer.commit();
        }
        self.service_pending |= !self.staged.is_empty();
        self.pending.extend(self.staged.drain(..));
    }

    pub(crate) fn cancel_encoded(&mut self) {
        #[cfg(all(target_os = "linux", target_arch = "x86_64", feature = "panel-pull"))]
        if let Some(pair) = self.pull.as_mut().and_then(|p| p.pair.as_mut()) {
            pair.cancel();
        }
        #[cfg(all(
            target_os = "linux",
            target_arch = "x86_64",
            feature = "experimental-target-pointer"
        ))]
        if let Some(pointer) = &mut self.pointer {
            pointer.cancel();
        }
        self.staged.clear();
    }
}

#[cfg(all(
    target_os = "linux",
    target_pointer_width = "64",
    target_has_atomic = "64"
))]
impl FileWire {
    pub(crate) fn control_ready(
        &mut self,
        side: std::os::fd::BorrowedFd<'_>,
        id: [u64; 5],
        now: Instant,
    ) -> Result<(), ShellClientError> {
        if self.panel {
            self.pipeline
                .discover_control_ring(self.root, side, id, now)?;
        }
        Ok(())
    }
    pub(crate) fn control_events(&self) -> sophia_image_producer::ReadyEvents {
        sophia_image_producer::ReadyEvents(self.pipeline.control_interest().bits())
    }
    pub(crate) fn control_deadline(&self) -> Option<Instant> {
        self.pipeline.control_deadline()
    }
    pub(crate) fn uses_control_ring(&self) -> bool {
        self.pipeline.uses_control_ring()
    }
}
