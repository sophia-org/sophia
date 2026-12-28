//! One component's `sophia_shell_fs_v1` export. It owns file custody only:
//! the journal, the attach's candidate buffer and the typed inbound queue.
//! Admission, negotiation and every content decision stay with the existing
//! shell owners, which the transport feeds from `take_inbound`.
use std::collections::VecDeque;
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use sophia_9p::connection::ConnectionId;
use sophia_9p::{
    Access, AttachContext, Attachment, DirEntry, Entry, Epoch, Errno, Export, NodeKind, OpenAccess,
    OpenFlags, ReadOutcome, WalkName,
};
use sophia_protocol::shell_files::*;
use sophia_protocol::{
    CatalogActivation, ContentGrant, ContentLimits, ContentResourceId, NativeLauncherActivation,
    NativeLauncherAllocationRequest, NativeLauncherInputAck, ShellCatalogActionRecord,
    ShellContentRecord, ShellIndicatorActivation, ShellNativeLauncherRecord, ShellV1ClientHello,
    TransactionId,
};

use super::journal::{Journal, JournalBounds};
use sophia_9p::journal::{Staging, StagingBounds};

mod authentication;
#[cfg(feature = "experimental-shell-capture")]
mod capture_offers;
#[cfg(feature = "experimental-draw")]
mod draw;
mod frame;
#[cfg(feature = "experimental-native-frame-transaction")]
mod frame_input;
mod image;
pub(super) mod image_offers;
mod image_topology;
use image::{ImageChannelState, PendingImageRefusal, ShellImageReadiness};
pub(in crate::shell_transport) use image::{
    ShellImageChannelConfig, ShellImageReadiness as ImageReadiness,
};
mod inbound;
mod objects;
#[cfg(all(
    feature = "experimental-panel-loan",
    target_os = "linux",
    target_pointer_width = "64",
    target_has_atomic = "64"
))]
pub(in crate::shell_transport) mod sheet_offers;
use objects::slice;
mod owned_ring;
mod snapshots;
mod submission;
mod transaction;
#[cfg(any(test, feature = "experimental-panel-transfer"))]
pub(super) mod transfer;

#[cfg(test)]
#[path = "../../../tests/support/shell_image_inbound.rs"]
mod image_inbound_tests;

/// Not in `sophia-9p`'s set; the WM file owner defines the same values.
const EBUSY: Errno = Errno(16);
const EALREADY: Errno = Errno(114);

/// One candidate record under assembly: at most one transaction, completed
/// within the WM file assembly deadline.
const STAGING: StagingBounds = StagingBounds {
    header_bytes: SHELL_FILE_HEADER_BYTES,
    max_bytes: SHELL_FILE_MAX_TRANSACTION_BYTES,
    assembly: Duration::from_millis(SHELL_FILE_ASSEMBLY_TIMEOUT_MILLIS as u64),
};

/// At most this many accepted submissions wait for the owners, as the
/// socket transport's inbox does.
pub(in crate::shell_transport) const INBOUND_RECORDS: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::shell_transport) enum Node {
    Root,
    Api,
    Limits,
    Outputs,
    Events,
    Transaction,
    TransactionReuse,
    #[cfg(all(
        feature = "panel-control-ring",
        target_os = "linux",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    RingBarrier,
    FrameSubmit,
    Submit,
    Ack,
    /// The launcher/dock application catalog, plain or with r8 identities.
    Catalog,
    /// The bar's indicator snapshot, disclosed only with bit 9 negotiated.
    Indicators,
    Descriptors,
    Tabs,
    Shortcuts,
    ImageChannel,
    ImageLimits,
    ImageFormats,
    #[cfg(feature = "experimental-draw")]
    Draw,
    OwnedRing,
    #[cfg(any(test, feature = "experimental-panel-transfer"))]
    Trial,
    #[cfg(all(
        feature = "experimental-panel-loan",
        target_os = "linux",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    Sheet,
    #[cfg(all(
        feature = "experimental-panel-loan",
        target_os = "linux",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    SheetOffer,
    /// One pinned text line about this attach (t257).
    Status,
}

/// Logical qids reserved per epoch for the fixed nodes (root .. shortcuts).
const NODE_QIDS: u64 = 32;

pub(in crate::shell_transport) enum Handle {
    Plain,
    #[cfg(all(
        feature = "panel-control-ring",
        target_os = "linux",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    Control(u64),
    Transaction(u64),
    ReusableTransaction(u64),
    /// A pinned snapshot object: immutable, whatever is published later.
    Object(Arc<Object>),
    ImageDiscovery(Arc<image_topology::DiscoverySnapshot>),
    /// The status line as it was when this fid opened.
    Status(Box<str>),
}

/// One published snapshot object. A new publication never edits it; it
/// lives while it is current or pinned by an open fid.
pub(in crate::shell_transport) struct Object {
    kind: ShellFileKind,
    qid: u64,
    bytes: Vec<u8>,
}

/// One feed's current object and whether an open fid pins it. Publication
/// continues while a pin is held; the pinned bytes never change underneath it.
#[derive(Default)]
struct ObjectSlot {
    current: Option<Arc<Object>>,
    // Observation only: the open fid, not this weak reference, owns the pin.
    pinned: Option<Weak<Object>>,
}

/// The family of a queued whole candidate, before it is exploded into parts.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::shell_transport) enum CandidateFamily {
    Base,
    Native,
    Catalog,
}

pub(in crate::shell_transport) use super::super::wire::{
    CatalogCandidatePart, NativeCandidatePart,
};

/// A submission whose custody the export has taken; the owners decide it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(in crate::shell_transport) enum Inbound {
    #[cfg(feature = "experimental-native-frame-transaction")]
    Frame(Box<ShellFrameRecord>),
    Negotiate(ShellV1ClientHello),
    ImageBegin(ShellImageMetadata),
    Content(TransactionId, Box<ShellContentRecord>),
    /// One whole candidate; its parts reach the owner in wire order.
    Candidate(Box<ShellFileCandidate>),
    NativeAllocation(TransactionId, Box<NativeLauncherAllocationRequest>),
    /// One whole native-launcher candidate; its parts reach the owner in
    /// wire order through `take_native_candidate_part`.
    NativeCandidate(Box<ShellFileNativeCandidate>),
    NativeInputAck(TransactionId, Box<NativeLauncherInputAck>),
    NativeActivate(TransactionId, Box<NativeLauncherActivation>),
    /// One whole catalog candidate; its parts reach the owner in wire order
    /// through `take_catalog_candidate_part`.
    CatalogCandidate(Box<ShellFileCatalogCandidate>),
    CatalogActivate(TransactionId, Box<CatalogActivation>),
    IndicatorActivate(TransactionId, Box<ShellIndicatorActivation>, Option<u64>),
    /// Native whole descriptor-family candidate or acknowledgement. File
    /// custody does not decide presentation, work area or activation.
    Descriptor(Box<ShellFileDescriptorRecord>),
}

#[derive(Default)]
pub(super) struct PairedRead {
    receipt: Option<(u64, u64)>,
    pub(super) waiting: bool,
    pub(super) retire: bool,
}

// Revision 10 event sizes including the file header.
const RELEASE_BYTES: usize = 74;
const PERMIT_BYTES: usize = 104;

struct Accepted {
    submit: ShellFileSubmit,
    bytes: Vec<u8>,
    handle: u64,
    sequence: u64,
}

pub(in crate::shell_transport) struct ShellFiles {
    epoch: u64,
    api: Vec<u8>,
    #[cfg(all(
        feature = "panel-control-ring",
        target_os = "linux",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    pub(super) upgrade: Option<super::control::Upgrade>,
    #[cfg(all(
        feature = "panel-control-ring",
        target_os = "linux",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    panel: bool,
    #[cfg(all(
        feature = "panel-control-ring",
        target_os = "linux",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    pub(super) ring_installed: bool,
    connection: Option<ConnectionId>,
    attached: bool,
    revoked: bool,
    negotiate_accepted: bool,
    negotiated: bool,
    content: bool,
    /// The role profile discloses `catalog`, decided before the peer
    /// connects (launcher and dock; never the bar's Legacy profile).
    catalog_allowed: bool,
    /// Selected by the server before accepting the peer, not by bit 0.
    descriptor: bool,
    /// The negotiated welcome's capability set, once negotiation completed.
    capabilities: u64,
    qid_base: u64,
    next_qid: u64,
    limits: Option<Vec<u8>>,
    content_limits: Option<ContentLimits>,
    image_limits: ObjectSlot,
    image_formats: ObjectSlot,
    outputs: ObjectSlot,
    catalog: ObjectSlot,
    indicators: ObjectSlot,
    /// The lock epoch whose activation interval is open; each accepted activation copies it.
    pub(in crate::shell_transport) indicator_interval: Option<u64>,
    descriptors: ObjectSlot,
    tabs: ObjectSlot,
    shortcuts: ObjectSlot,
    /// Two encoded copies per disclosed feed and the shared build scratch.
    /// Fixed at negotiation, independently of the content resource grant.
    snapshot_reserved_bytes: usize,
    staging: Option<Staging>,
    reuse_writer: Option<transaction::ReusableWriter>,
    accepted: Option<Accepted>,
    pub(super) paired_read: Option<PairedRead>,
    image: Option<ImageChannelState>,
    image_revision: u16,
    pending_image_refusal: Option<PendingImageRefusal>,
    pending_image_closed: Option<ShellChannelClosed>,
    submission_watermark: u64,
    /// Lean commits admitted and not yet settled by a journaled outcome.
    lean_frames_in_flight: u32,
    journal: Journal,
    inbound: VecDeque<Inbound>,
    #[cfg(feature = "experimental-draw")]
    draw: draw::DrawQueue,
    #[cfg(any(test, feature = "experimental-panel-transfer"))]
    trial: transfer::Pilot,
    #[cfg(all(
        feature = "experimental-panel-loan",
        target_os = "linux",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    sheet: Option<Box<sheet_offers::Channel>>,
    owned: owned_ring::OwnedRingExport,
    /// The Begin, Chunk and End of the candidate being handed to the owner.
    candidate_parts: VecDeque<(TransactionId, ShellContentRecord)>,
    /// As `candidate_parts`, for a whole `NativeCandidate` under assembly.
    native_candidate_parts: VecDeque<(TransactionId, NativeCandidatePart)>,
    /// As `candidate_parts`, for a whole `CatalogCandidate` under assembly.
    catalog_candidate_parts: VecDeque<(TransactionId, CatalogCandidatePart)>,
}

impl ShellFiles {
    #[cfg(all(
        feature = "panel-control-ring",
        target_os = "linux",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    fn ring_eligible(&self) -> bool {
        self.panel
            && self.image_revision == 10
            && self.owned_current_identity().is_some()
            && (self.capabilities & SHELL_FRAME_CAPABILITY == 0
                || self.submission_revision() == SHELL_FRAME_REVISION)
            && !self.ring_installed
            && self.upgrade.is_none()
    }

    pub(in crate::shell_transport) fn is_descriptor(&self) -> bool {
        self.descriptor && self.negotiated
    }
    /// An export awaiting exactly one Negotiate record for `epoch`. Qids are
    /// logical per component and continue from `qid_base` across epochs.
    /// `catalog_allowed` is fixed by the role profile Session selected before
    /// the peer connected (launcher, dock), independent of negotiation.
    pub(in crate::shell_transport) fn awaiting_negotiation(
        epoch: u64,
        role: &str,
        catalog_allowed: bool,
        bounds: JournalBounds,
        qid_base: u64,
        now: Instant,
    ) -> Self {
        Self {
            epoch,
            // The attach's epoch is disclosed here, so a client learns it in
            // band before writing its first record header.
            #[cfg(all(feature = "panel-control-ring", target_os = "linux", target_pointer_width = "64", target_has_atomic = "64"))]
            upgrade: None,
            #[cfg(all(feature = "panel-control-ring", target_os = "linux", target_pointer_width = "64", target_has_atomic = "64"))]
            panel: role == "bar",
            #[cfg(all(feature = "panel-control-ring", target_os = "linux", target_pointer_width = "64", target_has_atomic = "64"))]
            ring_installed: false,
            api: format!(
                "sophia-shell-files version={SHELL_FILE_API_VERSION} role={role} epoch={epoch} fd_transfer=none\n"
            )
            .into_bytes(),
            connection: None,
            attached: false,
            revoked: false,
            negotiate_accepted: false,
            negotiated: false,
            content: false,
            catalog_allowed,
            descriptor: role == "descriptor",
            capabilities: 0,
            qid_base,
            next_qid: qid_base + NODE_QIDS,
            limits: None,
            content_limits: None,
            image_limits: ObjectSlot::default(),
            image_formats: ObjectSlot::default(),
            outputs: ObjectSlot::default(),
            catalog: ObjectSlot::default(),
            indicators: ObjectSlot::default(),
            indicator_interval: None,
            descriptors: ObjectSlot::default(),
            tabs: ObjectSlot::default(),
            shortcuts: ObjectSlot::default(),
            snapshot_reserved_bytes: 0,
            staging: None,
            reuse_writer: None,
            accepted: None,
            paired_read: None,
            image: None,
            image_revision: 0,
            pending_image_refusal: None,
            pending_image_closed: None,
            submission_watermark: 0,
            lean_frames_in_flight: 0,
            journal: Journal::new(epoch, bounds, now),
            inbound: VecDeque::with_capacity(INBOUND_RECORDS),
            #[cfg(feature = "experimental-draw")]
            draw: draw::DrawQueue::default(),
            #[cfg(any(test, feature = "experimental-panel-transfer"))]
            trial: transfer::Pilot::new(role),
#[cfg(all(feature="experimental-panel-loan",target_os="linux",target_pointer_width="64",target_has_atomic="64"))]
            sheet: None,
            owned: owned_ring::OwnedRingExport::new(),
            candidate_parts: VecDeque::with_capacity(3),
            native_candidate_parts: VecDeque::with_capacity(3),
            catalog_candidate_parts: VecDeque::with_capacity(3),
        }
    }

    #[cfg(all(
        feature = "experimental-panel-loan",
        target_os = "linux",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    pub(in crate::shell_transport) fn install_sheet(
        &mut self,
        grant: ContentGrant,
        record: [u8; 128],
    ) -> Result<(), Errno> {
        if self.revoked
            || !self.attached
            || !self.negotiated
            || self.sheet.is_some()
            || self.capabilities != crate::shell_transport::negotiation_panel::SHEET_WELCOME
            || self
                .content_limits
                .as_ref()
                .is_none_or(|limits| limits.grant != grant)
        {
            return Err(Errno::ESTALE);
        }
        self.sheet = Some(Box::new(sheet_offers::Channel::new(record)));
        Ok(())
    }
    #[cfg(all(
        feature = "experimental-panel-loan",
        target_os = "linux",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    pub(in crate::shell_transport) fn has_sheet(&self) -> bool {
        self.sheet.is_some()
    }
    pub(in crate::shell_transport) fn bind_connection(&mut self, connection: ConnectionId) {
        self.connection = Some(connection);
    }

    pub(in crate::shell_transport) fn attached(&self) -> bool {
        self.attached
    }

    /// The next unused logical qid, for the component's following epoch.
    pub(in crate::shell_transport) fn next_qid(&self) -> u64 {
        self.next_qid
    }

    pub(in crate::shell_transport) fn revoke(&mut self) {
        self.revoked = true;
        #[cfg(any(test, feature = "experimental-panel-transfer"))]
        self.end_transfer();
        #[cfg(all(
            feature = "experimental-panel-loan",
            target_os = "linux",
            target_pointer_width = "64",
            target_has_atomic = "64"
        ))]
        {
            self.end_sheet();
        }
        self.reset_owned_ring();
        #[cfg(feature = "experimental-draw")]
        {
            self.draw = draw::DrawQueue::default();
        }
        self.staging = None;
        self.reuse_writer = None;
        self.accepted = None;
        self.inbound.clear();
    }

    /// Records the owners' selection: the immutable limits object, if the
    /// profile has one, whether content records may be submitted, and the
    /// negotiated capability set that gates the native, catalog and
    /// indicator families and the `indicators` root name.
    pub(in crate::shell_transport) fn complete_negotiation(
        &mut self,
        limits: Option<(Vec<u8>, ContentLimits)>,
        capabilities: u64,
    ) -> Result<(), Errno> {
        self.complete_negotiation_with_image_revision(limits, capabilities, 0)
    }

    /// Negotiation completion with the selected image revision hooked in
    /// atomically: disclosure, readiness and candidate gating all read
    /// this one recorded value, never a later unchecked setter.
    pub(in crate::shell_transport) fn complete_negotiation_with_image_revision(
        &mut self,
        limits: Option<(Vec<u8>, ContentLimits)>,
        capabilities: u64,
        image_revision: u16,
    ) -> Result<(), Errno> {
        if self.revoked {
            return Err(Errno::ESTALE);
        }
        if self.negotiated {
            return Err(EALREADY);
        }
        let frame = self.frame_negotiation(
            limits.as_ref().map(|(_, limits)| limits),
            capabilities,
            image_revision,
        )?;
        let image_revision = if frame {
            crate::owned_ring_protocol::REVISION
        } else {
            image_revision
        };
        let image_objects = if self.image.is_some()
            && image_revision == crate::owned_ring_protocol::REVISION
            && capabilities & crate::owned_ring_protocol::CAPABILITY != 0
        {
            let (_, content_limits) = limits.as_ref().ok_or(Errno::EACCES)?;
            self.validate_image_content_limits(content_limits)?;
            self.prepare_image_objects()?
        } else {
            Vec::new()
        };
        self.content = limits.is_some();
        if let Some((bytes, limits)) = limits {
            self.limits = Some(bytes);
            self.content_limits = Some(limits);
        }
        self.capabilities = capabilities;
        self.image_revision = image_revision;
        if frame {
            self.journal.enable_frame_revision();
        } else if image_revision == crate::owned_ring_protocol::REVISION {
            self.journal.enable_image_revision();
        }
        self.negotiated = true;
        self.install_image_objects(image_objects);
        self.snapshot_reserved_bytes = self.selected_snapshot_bound();
        Ok(())
    }

    /// Journals an ordinary event. Only the store-settlement path spends image holds.
    pub(in crate::shell_transport) fn append_event(
        &mut self,
        kind: ShellFileKind,
        body: &[u8],
        credited: bool,
    ) -> Result<u64, Errno> {
        if shell_file_descriptor_max_bytes(kind).is_some() {
            if !self.supports_descriptor_kind(kind)
                || shell_file_class(kind) != ShellFileClass::Event
            {
                return Err(Errno::EACCES);
            }
            let record = encode_shell_file_record(
                ShellFileHeader {
                    kind,
                    connection_epoch: self.epoch,
                    submission_id: 0,
                    sequence: 1,
                },
                body,
            )
            .map_err(|_| Errno::EINVAL)?;
            decode_shell_file_descriptor(&record, kind).map_err(|_| Errno::EINVAL)?;
        }
        if kind == ShellFileKind::ResourceStatus {
            let record = encode_shell_file_record(
                ShellFileHeader {
                    kind,
                    connection_epoch: self.epoch,
                    submission_id: 0,
                    sequence: 1,
                },
                body,
            )
            .map_err(|_| Errno::EINVAL)?;
            decode_shell_file_resource_status(&record).map_err(|_| Errno::EINVAL)?;
        }
        let sequence = self.journal.append(kind, body, credited)?;
        match kind {
            // Lean requires terminal-only, so every journaled frame outcome
            // settles one in-flight frame; a stream close ends them all.
            ShellFileKind::FrameOutcome => {
                self.lean_frames_in_flight = self.lean_frames_in_flight.saturating_sub(1);
            }
            ShellFileKind::FrameStreamClosed => self.lean_frames_in_flight = 0,
            _ => {}
        }
        Ok(sequence)
    }

    /// Authoritative store settlement, including a cancel's own transaction.
    /// Synthetic replies to failed controls never enter this path.
    pub(in crate::shell_transport) fn append_resource_settlement(
        &mut self,
        transaction: TransactionId,
        status: &sophia_protocol::ContentResourceStatus,
        body: &[u8],
    ) -> Result<Option<u64>, Errno> {
        if !(2..=4).contains(&status.status) {
            return Err(Errno::EPROTO);
        }
        if let Some(sequence) = self.append_owned_status(transaction, status, body)? {
            return Ok(Some(sequence));
        }
        self.append_image_status(transaction, status, body)
    }

    pub(in crate::shell_transport) fn journal(&self) -> &Journal {
        &self.journal
    }

    /// G3-5d d-2b3d, test-support only.
    #[cfg(any(test, feature = "test-support"))]
    pub(in crate::shell_transport) fn lean_frames_in_flight(&self) -> u32 {
        self.lean_frames_in_flight
    }

    pub(in crate::shell_transport) fn expire(&mut self) {
        if self
            .staging
            .as_ref()
            .is_some_and(|s| s.expired(Instant::now()))
        {
            self.staging = None;
            self.reuse_writer = None;
        }
    }

    fn allocate_qid(&mut self) -> Result<u64, Errno> {
        let qid = self.next_qid;
        self.next_qid = qid.checked_add(1).ok_or(Errno::ENOSPC)?;
        Ok(qid)
    }
}

#[cfg(test)]
#[path = "../../../tests/support/shell_file_descriptor_export.rs"]
mod tests;

impl Export for ShellFiles {
    #[cfg(all(
        feature = "panel-control-ring",
        target_os = "linux",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    fn dispatch_paused(&self) -> bool {
        self.upgrade
            .as_ref()
            .is_some_and(super::control::Upgrade::committing)
    }

    const READS_BUFFERED: bool = true;
    type Node = Node;
    type Handle = Handle;

    fn attach(&mut self, context: &AttachContext<'_>) -> Result<Attachment<Node>, Errno> {
        use crate::authenticated_files::{PreparedFileRoot, ProtectedFiles};
        Ok(self.prepare_authenticated_root(context)?.publish())
    }

    fn check(&mut self, access: &Access<'_, Node>) -> Result<(), Errno> {
        self.expire();
        if self.revoked
            || !self.attached
            || access.epoch != Epoch(self.epoch)
            || self.connection != Some(access.connection)
        {
            return Err(Errno::ESTALE);
        }
        Ok(())
    }

    fn lookup(&mut self, directory: &Node, name: WalkName<'_>) -> Result<Node, Errno> {
        if *directory != Node::Root {
            return Err(Errno::ENOTDIR);
        }
        match name {
            WalkName::Parent => Ok(Node::Root),
            WalkName::Child(name) => self
                .root_entries()
                .into_iter()
                .find(|(entry, _)| *entry == name)
                .map(|(_, node)| node)
                .ok_or(Errno::ENOENT),
        }
    }

    fn describe(&self, node: &Node, handle: Option<&Handle>) -> Entry {
        let mut qid_path = self.qid_base + node.index();
        match handle {
            Some(Handle::Transaction(id) | Handle::ReusableTransaction(id)) => qid_path = *id,
            Some(Handle::Object(object)) => qid_path = object.qid,
            Some(Handle::ImageDiscovery(discovery)) => qid_path = discovery.qid,
            _ => {
                if *node == Node::ImageChannel
                    && let Some(state) = &self.image
                {
                    qid_path = state.discovery.qid;
                }
                if let Some(kind) = node.object_kind()
                    && let Some(object) = self
                        .object_slot(kind)
                        .and_then(|slot| slot.current.as_ref())
                {
                    qid_path = object.qid;
                }
            }
        }
        let size = match (node, handle) {
            #[cfg(any(test, feature = "experimental-panel-transfer"))]
            (Node::Trial, _) => self.transfer_size(),
            #[cfg(all(
                feature = "experimental-panel-loan",
                target_os = "linux",
                target_pointer_width = "64",
                target_has_atomic = "64"
            ))]
            (Node::Sheet, _) => self.sheet.as_ref().map_or(0, |_| 128),
            (Node::Api, _) => self.api.len() as u64,
            (Node::Status, Some(Handle::Status(line))) => line.len() as u64,
            (Node::ImageChannel, Some(Handle::ImageDiscovery(discovery))) => {
                discovery.text.len() as u64
            }
            (Node::ImageChannel, _) => self
                .image
                .as_ref()
                .map_or(0, |state| state.discovery.text.len() as u64),
            (Node::Limits, _) => self.limits.as_ref().map_or(0, |l| l.len() as u64),
            (node, Some(Handle::Object(object))) if node.object_kind().is_some() => {
                object.bytes.len() as u64
            }
            (node, _) if node.object_kind().is_some() => node
                .object_kind()
                .and_then(|kind| self.object_slot(kind))
                .and_then(|slot| slot.current.as_ref())
                .map_or(0, |o| o.bytes.len() as u64),
            (Node::Events, _) => self.journal.size(),
            (Node::Transaction, Some(Handle::Transaction(id)))
            | (Node::TransactionReuse, Some(Handle::ReusableTransaction(id))) => self
                .staging
                .as_ref()
                .filter(|s| s.handle == *id)
                .map(|s| s.bytes.len() as u64)
                .or_else(|| {
                    self.accepted
                        .as_ref()
                        .filter(|a| a.handle == *id)
                        .map(|a| a.bytes.len() as u64)
                })
                .unwrap_or(0),
            _ => 0,
        };
        Entry {
            kind: if matches!(node, Node::Root) {
                NodeKind::Directory
            } else {
                NodeKind::File
            },
            qid_path,
            qid_version: 0,
            permissions: match node {
                Node::Root => 0o500,
                #[cfg(any(test, feature = "experimental-panel-transfer"))]
                Node::Trial => 0o600,
                Node::Transaction | Node::TransactionReuse => 0o600,
                Node::Submit | Node::Ack | Node::FrameSubmit => 0o200,
                #[cfg(feature = "experimental-draw")]
                Node::Draw => 0o200,
                Node::OwnedRing => 0o200,
                #[cfg(all(
                    feature = "experimental-panel-loan",
                    target_os = "linux",
                    target_pointer_width = "64",
                    target_has_atomic = "64"
                ))]
                Node::SheetOffer => 0o200,
                _ => 0o400,
            },
            size,
        }
    }

    fn open(&mut self, node: &Node, flags: OpenFlags) -> Result<Handle, Errno> {
        let access = flags.access().ok_or(Errno::EINVAL)?;
        let valid = match node {
            #[cfg(any(test, feature = "experimental-panel-transfer"))]
            Node::Trial => self.disclose_transfer() && access == OpenAccess::ReadWrite,
            Node::Transaction | Node::TransactionReuse => access == OpenAccess::ReadWrite,
            Node::Submit | Node::Ack | Node::FrameSubmit => access == OpenAccess::Write,
            #[cfg(feature = "experimental-draw")]
            Node::Draw => access == OpenAccess::Write,
            Node::OwnedRing => access == OpenAccess::Write,
            #[cfg(all(
                feature = "experimental-panel-loan",
                target_os = "linux",
                target_pointer_width = "64",
                target_has_atomic = "64"
            ))]
            Node::SheetOffer => access == OpenAccess::Write,
            _ => access == OpenAccess::Read,
        };
        if !valid || flags.truncate() || flags.append() {
            return Err(Errno::EACCES);
        }
        match node {
            #[cfg(all(
                feature = "panel-control-ring",
                target_os = "linux",
                target_pointer_width = "64",
                target_has_atomic = "64"
            ))]
            Node::RingBarrier => {
                if !self.ring_eligible() {
                    return Err(Errno::EACCES);
                }
                self.allocate_qid().map(Handle::Control)
            }
            Node::FrameSubmit if self.submission_revision() != SHELL_FRAME_REVISION => {
                Err(Errno::ENOENT)
            }
            Node::Limits if self.limits.is_none() => Err(Errno::EAGAIN),
            Node::OwnedRing if !self.owned_disclosed() => Err(Errno::ENOENT),
            #[cfg(any(test, feature = "experimental-panel-transfer"))]
            Node::Trial => self.open_transfer(),
            #[cfg(all(
                feature = "experimental-panel-loan",
                target_os = "linux",
                target_pointer_width = "64",
                target_has_atomic = "64"
            ))]
            Node::Sheet if self.sheet.is_none() => Err(Errno::ESTALE),
            #[cfg(all(
                feature = "experimental-panel-loan",
                target_os = "linux",
                target_pointer_width = "64",
                target_has_atomic = "64"
            ))]
            Node::SheetOffer => self.open_sheet_writer(),
            Node::ImageChannel if self.image_disclosed() => Ok(Handle::ImageDiscovery(
                self.image
                    .as_ref()
                    .expect("disclosed image")
                    .discovery
                    .clone(),
            )),
            Node::ImageChannel => Err(Errno::ENOENT),
            node if node.object_kind().is_some() => {
                let kind = node.object_kind().expect("object node");
                let slot = self.object_slot_mut(kind).expect("valid object kind");
                // One pin per feed per attach; publication continues meanwhile.
                if slot.pinned.is_some() {
                    return Err(EBUSY);
                }
                let object = slot.current.clone().ok_or(Errno::EAGAIN)?;
                slot.pinned = Some(Arc::downgrade(&object));
                Ok(Handle::Object(object))
            }
            Node::Transaction => {
                self.expire();
                if self.staging.is_some() || self.accepted.is_some() || self.reuse_writer.is_some()
                {
                    return Err(EBUSY);
                }
                let id = self.allocate_qid()?;
                self.staging = Some(Staging::new(id, STAGING));
                Ok(Handle::Transaction(id))
            }
            Node::TransactionReuse => self.open_reusable_transaction(),
            Node::Status => Ok(self.status()),
            _ => Ok(Handle::Plain),
        }
    }

    fn read_buffered(
        &mut self,
        node: &Node,
        handle: &mut Handle,
        offset: u64,
        count: u32,
        scratch: &mut Vec<u8>,
    ) -> Result<ReadOutcome, Errno> {
        if matches!(node, Node::Events) {
            if let Some(read) = &mut self.paired_read
                && self.accepted.is_some()
                && read.receipt == Some((offset, self.journal.size()))
                && count as usize
                    >= 48
                        + if read.retire {
                            RELEASE_BYTES
                        } else {
                            PERMIT_BYTES
                        }
            {
                read.waiting = true;
                scratch.clear();
                return Ok(ReadOutcome::Pending);
            }
            self.journal.read_buffered(offset, count, scratch)
        } else {
            self.read(node, handle, offset, count)
        }
    }

    fn read(
        &mut self,
        node: &Node,
        handle: &mut Handle,
        offset: u64,
        count: u32,
    ) -> Result<ReadOutcome, Errno> {
        match (node, handle) {
            #[cfg(all(
                feature = "panel-control-ring",
                target_os = "linux",
                target_pointer_width = "64",
                target_has_atomic = "64"
            ))]
            (Node::RingBarrier, Handle::Control(open)) => {
                let identity = self.owned_current_identity().ok_or(Errno::EACCES)?;
                if count != 1 {
                    return Err(Errno::EINVAL);
                }
                match offset {
                    0 if self.ring_eligible() => {
                        self.upgrade = Some(super::control::Upgrade::new(identity, *open));
                        Ok(ReadOutcome::Pending)
                    }
                    0 if self.upgrade.as_ref().is_some_and(|u| u.open == *open) => {
                        self.upgrade.as_mut().unwrap().prepare()
                    }
                    1 if self
                        .upgrade
                        .as_ref()
                        .is_some_and(|u| u.open == *open && u.ready(identity)) =>
                    {
                        self.upgrade.as_mut().unwrap().commit();
                        Ok(slice(b"R", 0, 1))
                    }
                    _ => Err(Errno::EACCES),
                }
            }
            #[cfg(any(test, feature = "experimental-panel-transfer"))]
            (Node::Trial, Handle::Plain) => self.read_transfer(offset, count),
            #[cfg(all(
                feature = "experimental-panel-loan",
                target_os = "linux",
                target_pointer_width = "64",
                target_has_atomic = "64"
            ))]
            (Node::Sheet, Handle::Plain) => self
                .sheet
                .as_ref()
                .map(|s| slice(s.record.as_slice(), offset, count))
                .ok_or(Errno::ESTALE),
            (Node::Api, _) => Ok(slice(&self.api, offset, count)),
            (Node::Status, Handle::Status(line)) => Ok(slice(line.as_bytes(), offset, count)),
            (Node::ImageChannel, Handle::ImageDiscovery(discovery)) => {
                Ok(slice(discovery.text.as_bytes(), offset, count))
            }
            (Node::Limits, _) => self
                .limits
                .as_ref()
                .map(|limits| slice(limits, offset, count))
                .ok_or(Errno::EAGAIN),
            (node, Handle::Object(object)) if node.object_kind().is_some() => {
                Ok(slice(&object.bytes, offset, count))
            }
            (Node::Events, _) => self.journal.read(offset, count),
            (Node::TransactionReuse, Handle::ReusableTransaction(id)) => {
                self.read_reusable_transaction(*id, offset, count)
            }
            (Node::Transaction, Handle::Transaction(id)) => {
                self.expire();
                let bytes = self
                    .staging
                    .as_ref()
                    .filter(|s| s.handle == *id)
                    .map(|s| &s.bytes)
                    .or_else(|| {
                        self.accepted
                            .as_ref()
                            .filter(|a| a.handle == *id)
                            .map(|a| &a.bytes)
                    })
                    .ok_or(Errno::ESTALE)?;
                Ok(slice(bytes, offset, count))
            }
            _ => Err(Errno::EACCES),
        }
    }

    fn write(
        &mut self,
        node: &Node,
        handle: &mut Handle,
        offset: u64,
        data: &[u8],
    ) -> Result<u32, Errno> {
        self.expire();
        match (node, handle) {
            (Node::TransactionReuse, Handle::ReusableTransaction(id)) => {
                self.write_reusable_transaction(*id, offset, data)
            }
            (Node::Transaction, Handle::Transaction(id)) => self
                .staging
                .as_mut()
                .filter(|s| s.handle == *id)
                .ok_or(Errno::ESTALE)?
                .write(offset, data, Instant::now()),
            #[cfg(feature = "experimental-draw")]
            (Node::Draw, _) if offset == 0 => self.write_draw(data),
            #[cfg(any(test, feature = "experimental-panel-transfer"))]
            (Node::Trial, Handle::Plain) if offset == 0 => {
                self.offer_transfer(data, Instant::now())
            }
            #[cfg(all(
                feature = "experimental-panel-loan",
                target_os = "linux",
                target_pointer_width = "64",
                target_has_atomic = "64"
            ))]
            (Node::SheetOffer, Handle::Plain) if offset == 0 => self.write_sheet_offer(data),
            (Node::OwnedRing, _) if offset == 0 => self.write_owned_ring(data),
            (Node::FrameSubmit, Handle::Plain) if offset == 0 => self.submit_frame_record(data),
            (Node::Submit, _) if offset == 0 => {
                self.submit(data)?;
                Ok(data.len() as u32)
            }
            (Node::Ack, _) if offset == 0 => {
                let ack = decode_shell_file_ack(data).map_err(|_| Errno::EINVAL)?;
                self.apply_ack(ack)?;
                Ok(data.len() as u32)
            }
            _ => Err(Errno::EINVAL),
        }
    }

    /// Lists the fixed root through describe alone, with no open, qid
    /// allocation, journal read or acknowledgement.
    fn readdir(
        &mut self,
        directory: &Node,
        _handle: &mut Handle,
        cookie: u64,
        max_entries: usize,
    ) -> Result<Vec<DirEntry>, Errno> {
        if *directory != Node::Root {
            return Err(Errno::ENOTDIR);
        }
        let entries = self.root_entries();
        let start = usize::try_from(cookie)
            .unwrap_or(usize::MAX)
            .min(entries.len());
        Ok(entries[start..]
            .iter()
            .take(max_entries)
            .zip(start as u64 + 1..)
            .map(|(&(name, node), next)| DirEntry {
                name: name.to_vec(),
                entry: self.describe(&node, None),
                next,
            })
            .collect())
    }

    fn release(&mut self, _node: Node, handle: Option<Handle>) {
        #[cfg(any(test, feature = "experimental-panel-transfer"))]
        if _node == Node::Trial && handle.is_some() {
            self.end_transfer();
        }
        #[cfg(all(
            feature = "experimental-panel-loan",
            target_os = "linux",
            target_pointer_width = "64",
            target_has_atomic = "64"
        ))]
        if _node == Node::SheetOffer && handle.is_some() {
            self.end_sheet();
        }
        #[cfg(all(
            feature = "panel-control-ring",
            target_os = "linux",
            target_pointer_width = "64",
            target_has_atomic = "64"
        ))]
        if let Some(Handle::Control(open)) = &handle
            && self.upgrade.as_ref().is_some_and(|u| u.open == *open)
        {
            self.ring_installed = self
                .upgrade
                .as_ref()
                .is_some_and(super::control::Upgrade::confirming);
            self.upgrade = None;
        }
        match handle {
            Some(Handle::ReusableTransaction(id)) => self.release_reusable_transaction(id),
            Some(Handle::Transaction(id))
                if self.staging.as_ref().is_some_and(|s| s.handle == id) =>
            {
                self.staging = None
            }
            Some(Handle::Object(object)) => {
                if let Some(slot) = self.object_slot_mut(object.kind) {
                    slot.pinned = None;
                }
            }
            _ => {}
        }
    }
}
