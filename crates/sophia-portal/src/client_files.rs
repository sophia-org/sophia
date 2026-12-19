//! Authenticated recipient view. This grants neither broker decisions nor
//! protocol-authority upload/execution custody. Payloads come from the common
//! portal coordinator's non-forgeable recipient lease.
use crate::recipient_object::PortalObjectRecipient;
use sophia_9p::{ConnectionId, Errno, OpenFlags, export::*};
use sophia_protocol::NamespaceId;
use sophia_runtime::authenticated_files::{PreparedFileRoot, ProtectedFiles};
use std::sync::Arc;

const PROFILE: &[u8] = b"clipboard-v2 max=1048576 range=16384 outstanding=1\n";
mod connection;
pub use connection::PortalClientConnection;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PortalClientNode {
    #[cfg(all(
        feature = "portal-transport",
        target_os = "linux",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    Transport,
    Root,
    Policy,
    Handoff,
    HandoffReceipt,
    /// Zero identifies the file. A buffered reply carries its ticket or generation.
    Notification(u64),
    /// Delivery guard for one reply, never returned by a walk.
    Question(u64),
    ClipboardV2,
    Api,
    Status,
    Capture,
    CaptureStatus,
    Transfer {
        object: u64,
        qid: u64,
    },
    FrameInfo {
        object: u64,
        qid: u64,
    },
    Frame {
        object: u64,
        qid: u64,
    },
    Watch {
        object: u64,
        qid: u64,
    },
}
use PortalClientNode as Node;
pub enum PortalClientHandle {
    Plain,
    Snapshot { qid: u64, bytes: Vec<u8> },
}
use PortalClientHandle as Handle;

pub struct PortalClientFiles {
    #[cfg(all(
        feature = "portal-transport",
        target_os = "linux",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    transport: Option<sophia_runtime::local_transport::grant::Binding>,
    objects: Arc<PortalObjectRecipient>,
    epoch: u64,
    connection: Option<ConnectionId>,
    attached: bool,
    next_qid: u64,
    binding: Option<(u64, u64)>,
    reader: Option<(u64, u64)>,
    policy: Option<crate::coordinator::PolicyFile>,
    handoff: Option<crate::handoff::Opened>,
    notices: Option<crate::notices::Opened>,
    side: Option<Arc<std::os::fd::OwnedFd>>,
}
impl PortalClientFiles {
    /// The caller supplies the recipient belonging to the authenticated
    /// endpoint scope. Equal namespace numbers do not select another owner.
    pub fn new(
        namespace: NamespaceId,
        objects: Arc<PortalObjectRecipient>,
        epoch: u64,
    ) -> Result<Self, Errno> {
        if !namespace.is_valid() || objects.namespace() != namespace || epoch == 0 {
            return Err(Errno::EACCES);
        }
        let trial = objects.clipboard_trial;
        let provider = objects.provider.is_some();
        let handoff = objects.handoff.is_some();
        let notifications = objects.notifications.is_some();
        Ok(Self {
            objects,
            epoch,
            connection: None,
            attached: false,
            #[cfg(all(
                feature = "portal-transport",
                target_os = "linux",
                target_pointer_width = "64",
                target_has_atomic = "64"
            ))]
            transport: None,
            next_qid: if notifications {
                11
            } else if handoff {
                10
            } else if provider {
                9
            } else if trial {
                8
            } else if cfg!(feature = "portal-transport") {
                7
            } else {
                6
            },
            binding: None,
            reader: None,
            policy: None,
            handoff: None,
            notices: None,
            side: None,
        })
    }
    pub fn bind_connection(&mut self, connection: ConnectionId) -> Result<(), Errno> {
        if self.connection.is_some() {
            return Err(Errno::EACCES);
        }
        self.connection = Some(connection);
        Ok(())
    }
    fn qids(&mut self, count: u64) -> Result<u64, Errno> {
        let start = self.next_qid;
        self.next_qid = start.checked_add(count).ok_or(Errno::ENOSPC)?;
        Ok(start)
    }
    /// Call on the connection's idle cadence even if no request is pending.
    pub fn expire_clipboard(&self) {
        if let Some((id, _)) = self.reader {
            self.objects.expire_reader_object(id);
        }
    }
    pub fn expire_policy(&mut self) {
        if let Some(file) = &mut self.policy {
            file.expire();
        }
    }
    fn expire_handoff(&mut self) {
        if (self.side.is_some() || self.handoff.is_some())
            && self
                .objects
                .handoff
                .as_ref()
                .is_some_and(|grant| grant.expired())
        {
            self.handoff = None;
            self.side = None;
        }
    }
    fn close_reader(&mut self) {
        if let Some((id, _)) = self.reader.take() {
            self.objects.close_reader(id)
        }
    }
    fn binding(&mut self, reader: Option<u64>) -> Result<(u64, u64), Errno> {
        let object = self.objects.current_matching(|bound| bound == reader)?;
        if let Some(binding) = self.binding.filter(|(current, _)| *current == object) {
            return Ok(binding);
        }
        let binding = (object, self.qids(4)?);
        self.binding = Some(binding);
        Ok(binding)
    }
    fn permissions(&self, node: &Node) -> u32 {
        match node {
            Node::Root => 0o500,
            Node::Capture => 0o200,
            Node::Policy | Node::Handoff => 0o600,
            Node::Notification(0)
                if self
                    .objects
                    .notifications
                    .as_ref()
                    .is_some_and(|g| g.role == crate::notices::Role::Sender) =>
            {
                0o600
            }
            _ => 0o400,
        }
    }
    fn checked(&self, node: &Node) -> Result<(), Errno> {
        if matches!(node, Node::Notification(_))
            && (!self.attached || self.objects.notifications.is_none())
        {
            return Err(Errno::ENOENT);
        }
        if matches!(node, Node::Handoff | Node::HandoffReceipt)
            && (!self.attached || self.objects.handoff.is_none())
        {
            return Err(Errno::ENOENT);
        }
        if matches!(node, Node::Policy | Node::Question(_))
            && (!self.attached || self.objects.provider.is_none())
        {
            return Err(Errno::ENOENT);
        }
        if *node == Node::ClipboardV2 && (!self.attached || !self.objects.clipboard_trial) {
            return Err(Errno::ENOENT);
        }
        if matches!(node, Node::Capture | Node::CaptureStatus)
            && self.objects.capture_requests().is_none()
        {
            return Err(Errno::ENOENT);
        }
        if let Node::Transfer { object, .. }
        | Node::Watch { object, .. }
        | Node::FrameInfo { object, .. }
        | Node::Frame { object, .. } = node
        {
            self.objects
                .check_reader(*object, self.reader.map(|(id, _)| id))?;
        }
        if let Node::FrameInfo { object, .. } | Node::Frame { object, .. } = node {
            self.objects.frame_size(*object)?;
        }
        Ok(())
    }
}

impl Drop for PortalClientFiles {
    fn drop(&mut self) {
        self.close_reader()
    }
}

pub struct PreparedPortalClientRoot<'a> {
    attached: &'a mut bool,
    epoch: u64,
}
impl PreparedFileRoot for PreparedPortalClientRoot<'_> {
    type Node = Node;
    fn publish(self) -> Attachment<Node> {
        *self.attached = true;
        Attachment {
            root: Node::Root,
            epoch: Epoch(self.epoch),
        }
    }
}
impl ProtectedFiles for PortalClientFiles {
    fn required_grant(&self) -> Option<(NamespaceId, u64)> {
        self.objects
            .handoff
            .as_ref()
            .map(|g| (self.objects.namespace(), g.identity().grant))
            .or_else(|| {
                self.objects
                    .notifications
                    .as_ref()
                    .map(|g| (self.objects.namespace(), g.generation()))
            })
    }
    type Prepared<'a> = PreparedPortalClientRoot<'a>;
    fn prepare_authenticated_root(
        &mut self,
        context: &AttachContext<'_>,
    ) -> Result<Self::Prepared<'_>, Errno> {
        if self.connection != Some(context.connection) || self.attached {
            return Err(Errno::EACCES);
        }
        Ok(PreparedPortalClientRoot {
            attached: &mut self.attached,
            epoch: self.epoch,
        })
    }
    fn allocate_auth_qid(&mut self) -> Result<u64, Errno> {
        self.qids(1)
    }
    fn reset_authenticated_root(&mut self, connection: ConnectionId) {
        if self.connection == Some(connection) {
            self.policy = None;
            self.notices = None;
            self.handoff = None;
            self.side = None;
            self.close_reader();
            self.attached = false;
        }
    }
}

impl Export for PortalClientFiles {
    #[cfg(all(
        feature = "portal-transport",
        target_os = "linux",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    fn dispatch_paused(&self) -> bool {
        self.transport.as_ref().is_some_and(|(_, s)| s.paused())
    }
    type Node = Node;
    type Handle = Handle;
    fn guard_read_delivery(&self, node: &Node) -> bool {
        matches!(
            node,
            Node::Policy
                | Node::Handoff
                | Node::Notification(_)
                | Node::Transfer { .. }
                | Node::FrameInfo { .. }
                | Node::Frame { .. }
        )
    }
    fn read_delivery_node(&self, node: &Node) -> Node {
        match node {
            Node::Notification(_) => {
                Node::Notification(self.notices.as_ref().map_or(0, |n| n.reply()))
            }
            Node::Handoff if self.handoff.as_ref().is_some_and(|h| h.receipt()) => {
                Node::HandoffReceipt
            }
            Node::Policy => {
                Node::Question(self.policy.as_ref().and_then(|p| p.question()).unwrap_or(0))
            }
            _ => *node,
        }
    }
    fn with_delivery<T>(
        &mut self,
        access: &Access<'_, Node>,
        deliver: impl FnOnce() -> T,
    ) -> Result<T, Errno> {
        self.check(access)?;
        match access.node {
            Node::Notification(reply) => self
                .notices
                .as_ref()
                .ok_or(Errno::ESTALE)?
                .deliver(*reply, deliver),
            Node::Policy => Err(Errno::ESTALE),
            Node::Handoff | Node::HandoffReceipt => self
                .handoff
                .as_ref()
                .ok_or(Errno::ESTALE)?
                .deliver(*access.node == Node::HandoffReceipt, deliver),
            Node::Question(id) => self
                .policy
                .as_ref()
                .ok_or(Errno::ESTALE)?
                .with_delivery(*id, deliver),
            Node::Transfer { object, .. }
            | Node::FrameInfo { object, .. }
            | Node::Frame { object, .. } => self.objects.with_delivery(*object, deliver),
            _ => Ok(deliver()),
        }
    }
    fn attach(&mut self, _: &AttachContext<'_>) -> Result<Attachment<Node>, Errno> {
        Err(Errno::EACCES)
    }
    fn check(&mut self, access: &Access<'_, Node>) -> Result<(), Errno> {
        if !self.attached
            || self.connection != Some(access.connection)
            || access.epoch != Epoch(self.epoch)
        {
            return Err(Errno::ESTALE);
        }
        if matches!(access.operation, Operation::Write)
            && self.permissions(access.node) & 0o200 == 0
        {
            return Err(Errno::EACCES);
        }
        self.checked(access.node)
    }
    fn lookup(&mut self, directory: &Node, name: WalkName<'_>) -> Result<Node, Errno> {
        if *directory != Node::Root {
            return Err(Errno::ENOTDIR);
        }
        if let Some(grant) = &self.objects.notifications {
            return match name {
                WalkName::Parent => Ok(Node::Root),
                WalkName::Child(name) if self.attached && name == grant.name() => {
                    Ok(Node::Notification(0))
                }
                _ => Err(Errno::ENOENT),
            };
        }
        if self.objects.handoff.is_some() {
            return match name {
                WalkName::Parent => Ok(Node::Root),
                WalkName::Child(b"handoff-v1") if self.attached => Ok(Node::Handoff),
                _ => Err(Errno::ENOENT),
            };
        }
        match name {
            #[cfg(all(
                feature = "portal-transport",
                target_os = "linux",
                target_pointer_width = "64",
                target_has_atomic = "64"
            ))]
            WalkName::Child(b"transport-ring-v1")
                if self
                    .transport
                    .as_ref()
                    .is_some_and(|(_, s)| s.discoverable()) =>
            {
                Ok(Node::Transport)
            }
            WalkName::Parent => Ok(Node::Root),
            WalkName::Child(b"api") => Ok(Node::Api),
            WalkName::Child(b"status") => Ok(Node::Status),
            WalkName::Child(b"policy-v1") if self.attached && self.objects.provider.is_some() => {
                Ok(Node::Policy)
            }
            WalkName::Child(name @ (b"capture" | b"capture-status")) => {
                self.objects.capture_requests().ok_or(Errno::ENOENT)?;
                Ok(if name == b"capture" {
                    Node::Capture
                } else {
                    Node::CaptureStatus
                })
            }
            WalkName::Child(b"clipboard-v2") if self.attached && self.objects.clipboard_trial => {
                Ok(Node::ClipboardV2)
            }
            WalkName::Child(b"transfer-v2") => {
                let (id, _) = self.reader.ok_or(Errno::ENOENT)?;
                let (object, qid) = self.binding(Some(id))?;
                Ok(Node::Transfer { object, qid })
            }
            WalkName::Child(b"transfer") => {
                let (object, qid) = self.binding(None)?;
                Ok(Node::Transfer { object, qid })
            }
            WalkName::Child(b"watch") => {
                let (object, qid) = self.binding(None)?;
                Ok(Node::Watch {
                    object,
                    qid: qid + 1,
                })
            }
            WalkName::Child(name @ (b"frame-info" | b"frame")) => {
                let (object, qid) = self.binding(None)?;
                self.objects.frame_size(object)?;
                if name == b"frame-info" {
                    Ok(Node::FrameInfo {
                        object,
                        qid: qid + 2,
                    })
                } else {
                    Ok(Node::Frame {
                        object,
                        qid: qid + 3,
                    })
                }
            }
            _ => Err(Errno::ENOENT),
        }
    }
    fn describe(&self, node: &Node, handle: Option<&Handle>) -> Entry {
        let (qid, size) = match handle {
            Some(Handle::Snapshot { qid, bytes }) => (*qid, bytes.len() as u64),
            _ => match node {
                Node::Root => (1, 0),
                Node::Policy | Node::Question(_) => (8, 0),
                Node::Handoff | Node::HandoffReceipt => (9, 0),
                Node::Notification(_) => (10, 0),
                Node::ClipboardV2 => (7, PROFILE.len() as u64),
                Node::Api => (2, 0),
                Node::Status => (3, 0),
                Node::Capture => (4, 0),
                Node::CaptureStatus => (5, 0),
                #[cfg(all(
                    feature = "portal-transport",
                    target_os = "linux",
                    target_pointer_width = "64",
                    target_has_atomic = "64"
                ))]
                Node::Transport => (6, 72),
                Node::Transfer { object, qid } | Node::FrameInfo { object, qid } => {
                    (*qid, self.objects.size(*object).unwrap_or(0))
                }
                Node::Frame { object, qid } => {
                    (*qid, self.objects.frame_size(*object).unwrap_or(0))
                }
                Node::Watch { qid, .. } => (*qid, 0),
            },
        };
        Entry {
            kind: if *node == Node::Root {
                NodeKind::Directory
            } else {
                NodeKind::File
            },
            qid_path: qid,
            qid_version: 0,
            size,
            permissions: self.permissions(node),
        }
    }
    fn open(&mut self, node: &Node, flags: OpenFlags) -> Result<Handle, Errno> {
        if *node == Node::Notification(0) {
            self.checked(node)?;
            self.notices = Some(
                self.objects
                    .notifications
                    .as_ref()
                    .ok_or(Errno::ENOENT)?
                    .open(flags.0)?,
            );
            return Ok(Handle::Plain);
        }
        if *node == Node::Handoff {
            self.checked(node)?;
            if flags.0 != 2 {
                return Err(Errno::EACCES);
            }
            self.handoff = Some(self.objects.handoff.as_ref().ok_or(Errno::ENOENT)?.open()?);
            return Ok(Handle::Plain);
        }
        if *node == Node::Policy {
            self.checked(node)?;
            if flags.0 != 2 {
                return Err(Errno::EACCES);
            }
            if self.policy.is_some() {
                return Err(Errno::EAGAIN);
            }
            self.policy = Some(
                self.objects
                    .provider
                    .as_ref()
                    .ok_or(Errno::ENOENT)?
                    .open()?,
            );
            return Ok(Handle::Plain);
        }
        if flags.0 != if *node == Node::Capture { 1 } else { 0 } {
            return Err(Errno::EACCES);
        }
        self.checked(node)?;
        let bytes = match node {
            #[cfg(all(
                feature = "portal-transport",
                target_os = "linux",
                target_pointer_width = "64",
                target_has_atomic = "64"
            ))]
            Node::Transport => {
                self.transport.as_mut().ok_or(Errno::ESTALE)?.1.open()?;
                return Ok(Handle::Plain);
            }
            Node::ClipboardV2 => {
                if self.reader.is_some() {
                    return Err(Errno::EAGAIN);
                }
                let qid = self.qids(1)?;
                let id = self.objects.open_reader()?;
                self.reader = Some((id, qid));
                return Ok(Handle::Snapshot {
                    qid,
                    bytes: PROFILE.to_vec(),
                });
            }
            Node::Api => format!(
                "sophia-portal-client version=1 epoch={} request={} fd_transfer=none\n",
                self.epoch,
                if self.objects.capture_requests().is_some() {
                    "output-capture-v1"
                } else {
                    "unavailable"
                }
            )
            .into_bytes(),
            Node::Status => format!(
                "request={} transfer={}\n",
                if self.objects.capture_requests().is_some() {
                    "output-capture-v1"
                } else {
                    "unavailable"
                },
                match self.objects.current_matching(
                    |bound| bound.is_none() || bound == self.reader.map(|(id, _)| id)
                ) {
                    Ok(_) => "ready",
                    Err(Errno::ENOENT) => "absent",
                    Err(_) => "revoked",
                }
            )
            .into_bytes(),
            Node::CaptureStatus => self
                .objects
                .capture_requests()
                .ok_or(Errno::ENOENT)?
                .status()
                .encode()
                .ok_or(Errno::EIO)?
                .to_vec(),
            _ => return Ok(Handle::Plain),
        };
        Ok(Handle::Snapshot {
            qid: self.qids(1)?,
            bytes,
        })
    }
    fn read(
        &mut self,
        node: &Node,
        handle: &mut Handle,
        offset: u64,
        count: u32,
    ) -> Result<ReadOutcome, Errno> {
        self.checked(node)?;
        match (node, handle) {
            #[cfg(all(
                feature = "portal-transport",
                target_os = "linux",
                target_pointer_width = "64",
                target_has_atomic = "64"
            ))]
            (Node::Transport, Handle::Plain) => self
                .transport
                .as_mut()
                .ok_or(Errno::ESTALE)?
                .1
                .read(offset, count),
            (Node::Root, _) => Err(Errno::EISDIR),
            (Node::Notification(0), _) => self
                .notices
                .as_mut()
                .ok_or(Errno::ESTALE)?
                .read(offset, count)
                .map(ReadOutcome::Ready),
            (Node::Handoff, _) => self
                .handoff
                .as_mut()
                .ok_or(Errno::ESTALE)?
                .read(offset, count, self.side.is_some())
                .map(ReadOutcome::Ready),
            (Node::Policy, _) => self
                .policy
                .as_mut()
                .ok_or(Errno::ESTALE)?
                .read(offset, count)
                .map(ReadOutcome::Ready),
            (Node::ClipboardV2, Handle::Snapshot { qid, .. })
                if self.reader.is_none_or(|(_, current)| current != *qid) =>
            {
                Err(Errno::ESTALE)
            }
            (
                Node::ClipboardV2 | Node::Api | Node::Status | Node::CaptureStatus,
                Handle::Snapshot { bytes, .. },
            ) => {
                let start = usize::try_from(offset)
                    .unwrap_or(usize::MAX)
                    .min(bytes.len());
                Ok(ReadOutcome::Ready(
                    bytes[start..]
                        .iter()
                        .take(count as usize)
                        .copied()
                        .collect(),
                ))
            }
            (Node::Transfer { object, .. } | Node::FrameInfo { object, .. }, _) => self
                .objects
                .read(*object, offset, count)
                .map(ReadOutcome::Ready),
            (Node::Frame { object, .. }, _) => self
                .objects
                .read_frame(*object, offset, count)
                .map(ReadOutcome::Ready),
            (Node::Watch { .. }, _) if offset != 0 => Err(Errno::EINVAL),
            (Node::Watch { .. }, _) if count == 0 => Ok(ReadOutcome::Ready(Vec::new())),
            (Node::Watch { .. }, _) => Ok(ReadOutcome::Pending),
            _ => Err(Errno::EIO),
        }
    }
    fn write(
        &mut self,
        node: &Node,
        _: &mut Handle,
        offset: u64,
        bytes: &[u8],
    ) -> Result<u32, Errno> {
        if *node == Node::Notification(0) {
            return self
                .notices
                .as_mut()
                .ok_or(Errno::ESTALE)?
                .write(offset, bytes);
        }
        if *node == Node::Handoff {
            return self.handoff.as_mut().ok_or(Errno::ESTALE)?.select(
                offset,
                bytes,
                self.side.take().as_ref(),
            );
        }
        if *node == Node::Policy {
            return self
                .policy
                .as_mut()
                .ok_or(Errno::ESTALE)?
                .answer(offset, bytes);
        }
        if *node != Node::Capture {
            return Err(Errno::EACCES);
        }
        if offset != 0 {
            return Err(Errno::EINVAL);
        }
        let request = sophia_protocol::output_capture_request::OutputCaptureRequest::decode(bytes)
            .ok_or(Errno::EINVAL)?;
        self.objects
            .capture_requests()
            .ok_or(Errno::ENOENT)?
            .submit(request)
            .map_err(|error| {
                use crate::capture_requests::CaptureRequestError as Error;
                match error {
                    Error::Invalid => Errno::EINVAL,
                    Error::Busy => Errno::EAGAIN,
                    Error::Denied => Errno::EACCES,
                    Error::Stale => Errno::ESTALE,
                }
            })?;
        Ok(bytes.len() as u32)
    }
    fn readdir(
        &mut self,
        directory: &Node,
        _: &mut Handle,
        cookie: u64,
        max: usize,
    ) -> Result<Vec<DirEntry>, Errno> {
        if *directory != Node::Root {
            return Err(Errno::ENOTDIR);
        }
        let mut entries = Vec::new();
        for (index, name) in [
            b"api".as_slice(),
            b"status",
            b"transfer",
            b"watch",
            b"frame-info",
            b"frame",
            b"capture",
            b"capture-status",
            b"clipboard-v2",
            b"transfer-v2",
            b"policy-v1",
            b"handoff-v1",
            b"notify-v1",
            b"notices-v1",
        ]
        .into_iter()
        .enumerate()
        {
            if (index as u64) < cookie || entries.len() == max {
                continue;
            }
            match self.lookup(directory, WalkName::Child(name)) {
                Ok(node) => entries.push(DirEntry {
                    name: name.to_vec(),
                    entry: self.describe(&node, None),
                    next: index as u64 + 1,
                }),
                Err(Errno::ENOENT | Errno::ESTALE) => {}
                Err(error) => return Err(error),
            }
        }
        Ok(entries)
    }
    fn release(&mut self, _node: Node, _handle: Option<Handle>) {
        if _node == Node::Notification(0) && _handle.is_some() {
            self.notices = None;
        }
        if _node == Node::Handoff && _handle.is_some() {
            self.handoff = None;
            self.side = None;
        }
        if _node == Node::Policy && _handle.is_some() {
            self.policy = None;
        }
        if _node == Node::ClipboardV2
            && let Some(Handle::Snapshot { qid, .. }) = _handle
            && self.reader.is_some_and(|(_, current)| current == qid)
        {
            self.close_reader();
        }
        #[cfg(all(
            feature = "portal-transport",
            target_os = "linux",
            target_pointer_width = "64",
            target_has_atomic = "64"
        ))]
        if _node == Node::Transport
            && _handle.is_some()
            && self.transport.as_mut().is_some_and(|(_, s)| s.release())
        {
            self.transport = None;
        }
    }
}
