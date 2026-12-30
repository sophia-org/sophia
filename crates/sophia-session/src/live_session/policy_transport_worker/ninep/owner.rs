use super::*;
use sophia_9p::connection::ConnectionId;
use sophia_runtime::authenticated_files::{PreparedFileRoot, ProtectedFiles};

mod authentication;

#[path = "../../../../tests/support/policy_file_atomic_cycle.rs"]
mod atomic_tests;

const API: &[u8] = b"sophia-wm-files version=1 output_transport=9p2000.L\n";
/// The fixed root vocabulary, in the order a listing gives it. Each entry's
/// cookie is its position plus one.
const ROOT_ENTRIES: &[(&[u8], Node)] = &[
    (b"api", Node::Api),
    (b"limits", Node::Limits),
    (b"snapshot", Node::Snapshot),
    (b"events", Node::Events),
    (b"transaction", Node::Transaction),
    (b"submit", Node::Submit),
    (b"ack", Node::Ack),
    (b"status", Node::Status),
    // Keep the optional private entries last so public cookies stay fixed.
    #[cfg(any(test, target_os = "macos", feature = "experimental-linux-wm"))]
    (b"policy", Node::Policy),
    #[cfg(any(test, target_os = "macos", feature = "experimental-linux-wm"))]
    (b"checkpoint", Node::Checkpoint),
];

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in super::super) enum Node {
    Root,
    Api,
    Limits,
    Snapshot,
    Events,
    Transaction,
    Submit,
    Ack,
    Status,
    #[cfg(any(test, target_os = "macos", feature = "experimental-linux-wm"))]
    Policy,
    #[cfg(any(test, target_os = "macos", feature = "experimental-linux-wm"))]
    Checkpoint,
}
pub(in super::super) struct Snapshot {
    qid: u64,
    bytes: Vec<u8>,
}
pub(in super::super) enum Handle {
    Plain,
    Status(Box<str>),
    Snapshot(Arc<Snapshot>),
    Transaction(u64),
    #[cfg(any(test, target_os = "macos", feature = "experimental-linux-wm"))]
    Pinned(Arc<[u8]>),
    #[cfg(any(test, target_os = "macos", feature = "experimental-linux-wm"))]
    Upload(checkpoint::Upload),
}

struct Accepted {
    submit: WmFileSubmit,
    bytes: Vec<u8>,
    handle: u64,
    sequence: u64,
}

pub(in super::super) struct WmFiles<C> {
    epoch: u64,
    capability_ceiling: u64,
    selected_capabilities: Option<u64>,
    connection: Option<ConnectionId>,
    attached: bool,
    revoked: bool,
    #[cfg(any(test, target_os = "macos", feature = "experimental-linux-wm"))]
    policy: Option<Arc<[u8]>>,
    #[cfg(any(test, target_os = "macos", feature = "experimental-linux-wm"))]
    pub(super) checkpoint: Option<checkpoint::Checkpoint>,
    qids: WmQids,
    base: u64,
    codec: C,
    limits: Vec<u8>,
    snapshot: Option<Arc<Snapshot>>,
    snapshot_open: bool,
    staging: Option<Staging>,
    accepted: Option<Accepted>,
    submission_watermark: u64,
    domain_transaction_watermark: u64,
    journal: Journal,
    permit: Option<PolicyReceivePermit>,
    delivery: Option<PolicyAdapterEvent>,
}

fn object(bytes: &[u8], epoch: u64, kind: WmFileKind) -> Result<(), Errno> {
    let record = decode_wm_file_record(bytes, WmFileClass::Object).map_err(|_| Errno::EINVAL)?;
    if record.header.connection_epoch != epoch {
        return Err(Errno::ESTALE);
    }
    if record.header.kind != kind {
        return Err(Errno::EINVAL);
    }
    Ok(())
}

fn slice(bytes: &[u8], offset: u64, count: u32) -> ReadOutcome {
    let start = usize::try_from(offset)
        .unwrap_or(usize::MAX)
        .min(bytes.len());
    let end = start.saturating_add(count as usize).min(bytes.len());
    ReadOutcome::Ready(bytes[start..end].to_vec())
}

impl<C: PolicyFileCodec> WmFiles<C> {
    /// Admission and capability negotiation are supplied by their existing
    /// owner. This custody fixture does not turn attach names into authority.
    pub(super) fn new(
        epoch: u64,
        capabilities: u64,
        limits: Vec<u8>,
        qids: WmQids,
        codec: C,
    ) -> Result<Self, Errno> {
        object(&limits, epoch, WmFileKind::Limits)?;
        let base = qids.allocate(1 + ROOT_ENTRIES.len() as u64)?;
        Ok(Self {
            epoch,
            capability_ceiling: capabilities,
            selected_capabilities: Some(capabilities),
            connection: None,
            attached: false,
            revoked: false,
            #[cfg(any(test, target_os = "macos", feature = "experimental-linux-wm"))]
            policy: None,
            #[cfg(any(test, target_os = "macos", feature = "experimental-linux-wm"))]
            checkpoint: None,
            qids,
            base,
            codec,
            limits,
            snapshot: None,
            snapshot_open: false,
            staging: None,
            accepted: None,
            submission_watermark: 0,
            domain_transaction_watermark: 0,
            journal: Journal::new(epoch),
            permit: None,
            delivery: None,
        })
    }

    pub(super) fn awaiting_negotiation(
        epoch: u64,
        limits: WmFileLimits,
        qids: WmQids,
        codec: C,
    ) -> Result<Self, Errno> {
        let bytes = encode_wm_file_limits(
            WmFileHeader {
                kind: WmFileKind::Limits,
                connection_epoch: epoch,
                submission_id: 0,
                sequence: 0,
            },
            limits,
        )
        .map_err(|_| Errno::EINVAL)?;
        let mut owner = Self::new(epoch, limits.capability_ceiling, bytes, qids, codec)?;
        owner.selected_capabilities = None;
        Ok(owner)
    }
    // Only the authenticated private fixture can supply a policy. One
    // immutable value lives for this connection epoch, including across opens.
    #[cfg(any(test, target_os = "macos", feature = "experimental-linux-wm"))]
    pub(super) fn with_policy(mut self, policy: Option<Arc<[u8]>>) -> Result<Self, String> {
        if policy
            .as_ref()
            .is_some_and(|p| p.is_empty() || p.len() > 1024 * 1024)
        {
            return Err("invalid private WM policy size".into());
        }
        self.policy = policy;
        Ok(self)
    }

    fn entries(&self) -> &'static [(&'static [u8], Node)] {
        #[cfg(any(test, target_os = "macos", feature = "experimental-linux-wm"))]
        if self.checkpoint.is_none() {
            let private = usize::from(self.policy.is_some());
            return &ROOT_ENTRIES[..ROOT_ENTRIES.len() - 2 + private];
        }
        ROOT_ENTRIES
    }

    pub(super) fn bind_selected(&mut self, selected: u64) -> Result<(), Errno> {
        if self.revoked {
            return Err(Errno::ESTALE);
        }
        if self.selected_capabilities.is_some() {
            return Err(EALREADY);
        }
        if selected & !self.capability_ceiling != 0 {
            return Err(Errno::EACCES);
        }
        self.selected_capabilities = Some(selected);
        Ok(())
    }
    pub(super) fn selected_capabilities(&self) -> Option<u64> {
        self.selected_capabilities
    }

    pub(super) fn bind_connection(&mut self, connection: ConnectionId) {
        self.connection = Some(connection);
    }
    pub(super) fn revoke(&mut self) {
        self.revoked = true;
        #[cfg(any(test, target_os = "macos", feature = "experimental-linux-wm"))]
        {
            self.policy.take();
            self.checkpoint.take();
        }
        self.permit = None;
        self.delivery = None;
        self.staging = None;
        self.accepted = None;
    }
    pub(super) fn offer(&mut self, permit: PolicyReceivePermit) -> Result<(), Errno> {
        if self.revoked {
            return Err(Errno::ESTALE);
        }
        if self.permit.is_some() || self.delivery.is_some() {
            return Err(EBUSY);
        }
        self.permit = Some(permit);
        Ok(())
    }
    pub(super) fn withdraw_permit(&mut self) {
        self.permit = None;
    }
    pub(super) fn take_delivery(&mut self) -> Option<PolicyAdapterEvent> {
        self.delivery.take()
    }
    pub(super) fn append_encoded_event_checked(
        &mut self,
        kind: WmFileKind,
        encode: impl FnOnce(WmFileHeader) -> Result<Vec<u8>, Errno>,
        stopped: &AtomicBool,
        deadline: Instant,
    ) -> Result<u64, Errno> {
        let result = (|| {
            if self.revoked {
                return Err(Errno::ESTALE);
            }
            check_publication(stopped, deadline)?;
            let prepared = self.journal.prepare_encoded(kind, encode)?;
            check_publication(stopped, deadline)?;
            Ok(prepared.commit())
        })();
        if stopped.load(Ordering::SeqCst) {
            self.revoke();
        }
        result
    }

    /// The only composite publication. Qid allocation is the last fallible
    /// operation; no core turn intervenes before both publications commit.
    pub(super) fn publish_cycle(
        &mut self,
        snapshot: &WmFileSnapshot,
        cycle: &WmFileCycle,
        stopped: &AtomicBool,
        deadline: Instant,
    ) -> Result<u64, Errno> {
        let result = (|| {
            if self.revoked {
                return Err(Errno::ESTALE);
            }
            check_publication(stopped, deadline)?;
            let selected = self.selected_capabilities.ok_or(Errno::EACCES)?;
            if cycle.request.connection_epoch != self.epoch {
                return Err(Errno::ESTALE);
            }
            if snapshot.transaction != cycle.snapshot_transaction
                || snapshot.snapshot.scene.generation != cycle.request.scene_generation
            {
                return Err(Errno::EINVAL);
            }
            // Establish event credit before allocating the fresh snapshot byte
            // buffer. This local borrow cannot cross a retry or reactor turn.
            let prepared = self.journal.prepare_encoded(WmFileKind::Cycle, |header| {
                encode_wm_file_cycle(header, cycle, selected)
                    .map_err(super::typed_codec::codec_error)
            })?;
            let bytes = encode_wm_file_snapshot(
                WmFileHeader {
                    kind: WmFileKind::Snapshot,
                    connection_epoch: self.epoch,
                    submission_id: 0,
                    sequence: 0,
                },
                snapshot,
                selected,
            )
            .map_err(super::typed_codec::codec_error)?;
            // Allocate storage before the Qid is spent. The zero is private to
            // construction and can never be observed through an opened handle.
            let mut next_snapshot = Arc::new(Snapshot { qid: 0, bytes });
            check_publication(stopped, deadline)?;
            let qid = self.qids.allocate(1)?;
            Arc::get_mut(&mut next_snapshot)
                .expect("unpublished unique snapshot")
                .qid = qid;
            self.snapshot = Some(next_snapshot);
            prepared.commit();
            Ok(qid)
        })();
        if stopped.load(Ordering::SeqCst) {
            self.revoke();
        }
        result
    }
    pub(super) fn expire(&mut self) {
        if self
            .staging
            .as_ref()
            .is_some_and(|s| s.expired(Instant::now()))
        {
            self.staging = None;
        }
    }
    pub(super) fn next_wait(&mut self, maximum: Duration) -> Duration {
        self.expire();
        self.staging
            .as_ref()
            .map_or(maximum, |s| s.wait(Instant::now(), maximum))
    }

    fn submit(&mut self, bytes: &[u8]) -> Result<(), Errno> {
        let submit = decode_wm_file_submit(bytes).map_err(|_| Errno::EINVAL)?;
        if submit.connection_epoch != self.epoch {
            return Err(Errno::ESTALE);
        }
        // Accepted bytes cannot be edited. A retry only names that same
        // retained object and never spends the next driver-issued permit.
        if let Some(accepted) = &self.accepted {
            return if accepted.submit == submit {
                Ok(())
            } else {
                Err(EBUSY)
            };
        }
        if submit.submission_id <= self.submission_watermark {
            return Err(EALREADY);
        }
        // Absence of driver admission must not spend row-decoding work. The
        // accepted replay above remains available independently of a permit.
        if self.permit.is_none() || self.delivery.is_some() {
            return Err(Errno::EAGAIN);
        }
        let staging = self.staging.as_ref().ok_or(Errno::ESTALE)?;
        if staging.bytes.len() != submit.candidate_bytes as usize {
            return Err(Errno::EINVAL);
        }
        let record = decode_wm_file_record(&staging.bytes, WmFileClass::Candidate)
            .map_err(|_| Errno::EINVAL)?;
        if record.header.connection_epoch != self.epoch {
            return Err(Errno::ESTALE);
        }
        if record.header.submission_id != submit.submission_id {
            return Err(Errno::EINVAL);
        }
        let decoded = self
            .codec
            .decode_candidate(&staging.bytes, self.selected_capabilities.unwrap_or(0))?;
        if decoded.required_capabilities & !self.selected_capabilities.unwrap_or(0) != 0 {
            return Err(Errno::EACCES);
        }
        if self.delivery.is_some()
            || !self
                .permit
                .as_ref()
                .is_some_and(|p| p.allows(&decoded.event))
        {
            return Err(Errno::EAGAIN);
        }
        // File-only replay policy: domain IDs come from validated semantics,
        // never the submission header. Dirty has no domain transaction.
        let domain_transaction = match &decoded.event {
            PolicyAdapterEvent::Configuration { transaction, .. }
            | PolicyAdapterEvent::SessionOperation { transaction, .. } => Some(transaction.raw()),
            PolicyAdapterEvent::Projection(proposal) => Some(proposal.transaction.raw()),
            _ => None,
        };
        if domain_transaction.is_some_and(|tx| tx <= self.domain_transaction_watermark) {
            return Err(EALREADY);
        }
        let body = self
            .codec
            .submitted_body(submit.submission_id, record.header.kind)?;
        // Every fallible check precedes custody transfer, including complete
        // journal capacity and sequence/offset exhaustion. No prefix is spent.
        let sequence = self.journal.append(WmFileKind::Submitted, &body)?;
        let staging = self.staging.take().expect("candidate checked");
        self.accepted = Some(Accepted {
            submit,
            bytes: staging.bytes,
            handle: staging.handle,
            sequence,
        });
        self.submission_watermark = submit.submission_id;
        if let Some(transaction) = domain_transaction {
            self.domain_transaction_watermark = transaction;
        }
        self.permit = None;
        self.delivery = Some(decoded.event);
        Ok(())
    }
}

impl<C: PolicyFileCodec> Export for WmFiles<C> {
    type Node = Node;
    type Handle = Handle;
    fn attach(&mut self, context: &AttachContext<'_>) -> Result<Attachment<Node>, Errno> {
        Ok(self.prepare_authenticated_root(context)?.publish())
    }
    fn check(&mut self, access: &Access<'_, Node>) -> Result<(), Errno> {
        self.expire();
        if self.revoked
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
                .entries()
                .iter()
                .find_map(|&(entry, node)| (entry == name).then_some(node))
                .ok_or(Errno::ENOENT),
        }
    }
    fn describe(&self, node: &Node, handle: Option<&Handle>) -> Entry {
        let mut qid_path = self.base + *node as u64;
        if let Some(Handle::Transaction(id)) = handle {
            qid_path = *id;
        }
        let size = match (node, handle) {
            #[cfg(any(test, target_os = "macos", feature = "experimental-linux-wm"))]
            (Node::Policy, _) => self.policy.as_ref().map_or(0, |p| p.len() as u64),
            #[cfg(any(test, target_os = "macos", feature = "experimental-linux-wm"))]
            (Node::Checkpoint, Some(Handle::Pinned(bytes))) => bytes.len() as u64,
            #[cfg(any(test, target_os = "macos", feature = "experimental-linux-wm"))]
            (Node::Checkpoint, _) => self
                .checkpoint
                .as_ref()
                .map_or(0, checkpoint::Checkpoint::size),
            (Node::Api, _) => API.len() as u64,
            (Node::Status, Some(Handle::Status(line))) => line.len() as u64,
            (Node::Limits, _) => self.limits.len() as u64,
            (Node::Events, _) => self.journal.size(),
            (Node::Snapshot, Some(Handle::Snapshot(snapshot))) => {
                qid_path = snapshot.qid;
                snapshot.bytes.len() as u64
            }
            (Node::Snapshot, _) => self.snapshot.as_ref().map_or(0, |s| {
                qid_path = s.qid;
                s.bytes.len() as u64
            }),
            (Node::Transaction, Some(Handle::Transaction(id))) => self
                .staging
                .as_ref()
                .filter(|s| s.handle == *id)
                .map_or_else(
                    || {
                        self.accepted
                            .as_ref()
                            .filter(|a| a.handle == *id)
                            .map_or(0, |a| a.bytes.len() as u64)
                    },
                    |s| s.bytes.len() as u64,
                ),
            _ => 0,
        };
        Entry {
            kind: if *node == Node::Root {
                NodeKind::Directory
            } else {
                NodeKind::File
            },
            qid_path,
            qid_version: 0,
            permissions: match node {
                Node::Root => 0o500,
                #[cfg(any(test, target_os = "macos", feature = "experimental-linux-wm"))]
                Node::Checkpoint => 0o600,
                Node::Transaction => 0o600,
                Node::Submit | Node::Ack => 0o200,
                _ => 0o400,
            },
            size,
        }
    }
    fn open(&mut self, node: &Node, flags: OpenFlags) -> Result<Handle, Errno> {
        let access = flags.access().ok_or(Errno::EINVAL)?;
        let valid = match node {
            #[cfg(any(test, target_os = "macos", feature = "experimental-linux-wm"))]
            Node::Checkpoint => matches!(access, OpenAccess::Read | OpenAccess::Write),
            Node::Transaction => access == OpenAccess::ReadWrite,
            Node::Submit | Node::Ack => access == OpenAccess::Write,
            _ => access == OpenAccess::Read,
        };
        if !valid || flags.truncate() || flags.append() {
            return Err(Errno::EACCES);
        }
        match node {
            #[cfg(any(test, target_os = "macos", feature = "experimental-linux-wm"))]
            Node::Checkpoint => {
                let file = self.checkpoint.as_mut().ok_or(Errno::ENOENT)?;
                if access == OpenAccess::Read {
                    file.pin().map(Handle::Pinned)
                } else {
                    file.start().map(Handle::Upload)
                }
            }
            Node::Status => {
                let selected = self
                    .selected_capabilities
                    .map_or_else(|| "none".into(), |n| n.to_string());
                let journal = self.journal.position();
                let line = format!(
                    "sophia-wm-status version=1 epoch={} ceiling={} selected={selected} journal_records={} journal_bytes={}\n",
                    self.epoch, self.capability_ceiling, journal.records, journal.bytes
                );
                Ok(Handle::Status(line.into_boxed_str()))
            }
            Node::Snapshot => {
                if self.snapshot_open {
                    return Err(EBUSY);
                }
                let snapshot = self.snapshot.clone().ok_or(Errno::EAGAIN)?;
                self.snapshot_open = true;
                Ok(Handle::Snapshot(snapshot))
            }
            Node::Transaction => {
                self.expire();
                if self.staging.is_some() || self.accepted.is_some() {
                    return Err(EBUSY);
                }
                let id = self.qids.allocate(1)?;
                self.staging = Some(Staging::new(id, STAGING));
                Ok(Handle::Transaction(id))
            }
            _ => Ok(Handle::Plain),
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
            #[cfg(any(test, target_os = "macos", feature = "experimental-linux-wm"))]
            (Node::Policy, _) => Ok(slice(
                self.policy.as_deref().ok_or(Errno::ENOENT)?,
                offset,
                count,
            )),
            #[cfg(any(test, target_os = "macos", feature = "experimental-linux-wm"))]
            (Node::Checkpoint, Handle::Pinned(bytes)) if self.checkpoint.is_some() => {
                Ok(slice(bytes, offset, count))
            }
            (Node::Api, _) => Ok(slice(API, offset, count)),
            (Node::Status, Handle::Status(line)) => Ok(slice(line.as_bytes(), offset, count)),
            (Node::Limits, _) => Ok(slice(&self.limits, offset, count)),
            (Node::Snapshot, Handle::Snapshot(snapshot)) => {
                Ok(slice(&snapshot.bytes, offset, count))
            }
            (Node::Events, _) => self.journal.read(offset, count),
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
                            .filter(|s| s.handle == *id)
                            .map(|s| &s.bytes)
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
            #[cfg(any(test, target_os = "macos", feature = "experimental-linux-wm"))]
            (Node::Checkpoint, Handle::Upload(upload)) => self
                .checkpoint
                .as_mut()
                .ok_or(Errno::ESTALE)?
                .write(upload, offset, data),
            (Node::Transaction, Handle::Transaction(id)) => self
                .staging
                .as_mut()
                .filter(|s| s.handle == *id)
                .ok_or(Errno::ESTALE)?
                .write(offset, data, Instant::now()),
            (Node::Submit, _) if offset == 0 => {
                self.submit(data)?;
                Ok(data.len() as u32)
            }
            (Node::Ack, _) if offset == 0 => {
                let ack = decode_wm_file_ack(data).map_err(|_| Errno::EINVAL)?;
                self.journal.ack(ack)?;
                if self
                    .accepted
                    .as_ref()
                    .is_some_and(|a| a.sequence <= ack.sequence)
                {
                    self.accepted = None;
                }
                Ok(data.len() as u32)
            }
            _ => Err(Errno::EINVAL),
        }
    }
    /// Lists the fixed root through describe alone: no open, snapshot pin,
    /// qid allocation, journal read or acknowledgement. A listed snapshot
    /// names the current object, which a later open may no longer pin.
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
        let entries = self.entries();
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
        match handle {
            #[cfg(any(test, target_os = "macos", feature = "experimental-linux-wm"))]
            Some(ref h @ (Handle::Pinned(_) | Handle::Upload(_))) => {
                if let Some(file) = self.checkpoint.as_mut() {
                    file.release(matches!(h, Handle::Upload(_)));
                }
            }
            Some(Handle::Snapshot(_)) => self.snapshot_open = false,
            Some(Handle::Transaction(id))
                if self.staging.as_ref().is_some_and(|s| s.handle == id) =>
            {
                self.staging = None
            }
            _ => {}
        }
    }
}
