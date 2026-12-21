//! Private disposable transfer. Session assigns the two connected streams
//! and holds the operator and presentation guard around every turn.
use crate::{
    coordinator::{
        PortalCollection, PortalPolicy, PortalSource, PortalTransferCoordinator,
        PortalTransferFailure,
    },
    execution_fence::PortalExecutionFence,
    handlers::ClipboardPayloadHandler,
    recipient_object::PortalObjectRecipient,
};
use sophia_9p::{
    Access, AttachContext, Attachment, ConnectionId, DirEntry, Entry, Epoch, Errno, Export, Limits,
    NodeKind, OpenFlags, ReadOutcome, WalkName, unix::Server,
};
use sophia_protocol::{
    NamespaceContext, PortalDecision, PortalGrant, PortalRequest, PortalTransfer, PortalTransferId,
    PortalTransferKind, portal_files::PortalFileLimits,
};
use std::{
    io,
    os::unix::net::UnixStream,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

const MAX: u32 = 4096;
const BUSY: Errno = Errno(16);

struct Source {
    generation: u64,
    requested: AtomicBool,
    bytes: Mutex<mpsc::Receiver<Vec<u8>>>,
}

impl PortalSource for Source {
    fn generation(&self, _: &PortalRequest) -> Option<u64> {
        Some(self.generation)
    }

    fn collect(
        &self,
        _: &PortalRequest,
        _: &PortalGrant,
        wait: &PortalCollection,
    ) -> Result<Vec<u8>, PortalTransferFailure> {
        let timeout = wait.remaining()?;
        self.requested.store(true, Ordering::Release);
        self.bytes
            .lock()
            .map_err(|_| PortalTransferFailure::Source)?
            .recv_timeout(timeout)
            .map_err(|_| PortalTransferFailure::Cancelled)
    }
}

/// Exactly one approved source and destination, in that order.
pub struct Paste {
    server: Server<Files>,
    completion: Option<mpsc::Receiver<Result<(), PortalTransferFailure>>>,
    // Drop the upload sender before joining the off-owner worker.
    _coordinator: PortalTransferCoordinator,
}

impl Paste {
    pub fn start(
        lease: u64,
        expires: Instant,
        peers: [(NamespaceContext, UnixStream); 2],
        policy: Arc<dyn PortalPolicy>,
        fence: PortalExecutionFence,
    ) -> io::Result<Self> {
        let [(from, sender), (to, reader)] = peers;
        let kind = PortalTransferKind::Clipboard;
        if !(1..=u64::MAX >> 2).contains(&lease)
            || expires <= Instant::now()
            || !fence.live()
            || from.id == to.id
            || policy.namespace(from.id) != Some(from)
            || policy.namespace(to.id) != Some(to)
            || !from.capabilities.allows_publish(kind.capability())
            || !to.capabilities.allows_request(kind.capability())
        {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let revision = fence.revision();
        let (tx, rx) = mpsc::sync_channel(1);
        let source = Arc::new(Source {
            generation: lease,
            requested: AtomicBool::new(false),
            bytes: Mutex::new(rx),
        });
        let objects = Arc::new(PortalObjectRecipient::new(to.id));
        let coordinator = PortalTransferCoordinator::start(
            policy,
            source.clone(),
            objects.clone(),
            Arc::new(ClipboardPayloadHandler),
            fence.clone(),
            PortalFileLimits::defaults(1),
        )?;
        let files = Files {
            lease,
            expires,
            fence,
            revision,
            source,
            objects,
            tx: Some(tx),
            connections: [None; 2],
            attached: [false; 2],
            opened: [false; 2],
            ended: false,
        };
        let limits = Limits::new(8192, 8192, 2, 4, 16384, 2).expect("fixed paste limits");
        let mut server = Server::new(files, limits)?;
        for (i, stream) in [sender, reader].into_iter().enumerate() {
            let id = server.adopt(stream).map_err(|e| e.error)?;
            server.export_mut().connections[i] = Some(id);
        }
        let completion = coordinator.enqueue_at_revision(
            PortalTransfer {
                transfer: PortalTransferId::from_raw(lease),
                source_namespace: from.id,
                target_namespace: to.id,
                kind,
                mime_type: Some("text/plain;charset=utf-8".into()),
                byte_size: 0,
                decision: PortalDecision::Pending,
                generation: lease,
            },
            revision,
        );
        Ok(Self {
            server,
            completion: Some(completion),
            _coordinator: coordinator,
        })
    }

    pub fn turn(&mut self) -> io::Result<bool> {
        if let Some(done) = &self.completion {
            match done.try_recv() {
                Ok(Ok(())) => self.completion = None,
                Err(mpsc::TryRecvError::Empty) => (),
                _ => return Ok(false),
            }
        }
        self.server.turn(Some(Duration::ZERO))?;
        self.server.flush()?;
        Ok(self.server.export().live())
    }
}

struct Files {
    lease: u64,
    expires: Instant,
    revision: u64,
    fence: PortalExecutionFence,
    source: Arc<Source>,
    objects: Arc<PortalObjectRecipient>,
    tx: Option<mpsc::SyncSender<Vec<u8>>>,
    connections: [Option<ConnectionId>; 2],
    attached: [bool; 2],
    opened: [bool; 2],
    ended: bool,
}

impl Files {
    fn live(&self) -> bool {
        !self.ended
            && Instant::now() < self.expires
            && self.fence.live()
            && self.fence.revision() == self.revision
    }
}

#[derive(Clone, Copy, Eq, PartialEq)]
struct Node {
    side: usize,
    file: bool,
}

impl Node {
    fn name(self) -> &'static [u8] {
        if self.side == 0 {
            b"send-v1"
        } else {
            b"receive-v1"
        }
    }
}

impl Export for Files {
    type Node = Node;
    type Handle = ();

    fn requires_authentication(&self) -> bool {
        true
    }

    fn attach(&mut self, c: &AttachContext<'_>) -> Result<Attachment<Node>, Errno> {
        let side = self
            .connections
            .iter()
            .position(|id| *id == Some(c.connection))
            .ok_or(Errno::EACCES)?;
        if !self.live() || !c.uname.is_empty() || !c.aname.is_empty() {
            return Err(Errno::EACCES);
        }
        if std::mem::replace(&mut self.attached[side], true) {
            return Err(BUSY);
        }
        Ok(Attachment {
            root: Node { side, file: false },
            epoch: Epoch(self.lease),
        })
    }

    fn wire_reset(&mut self, id: ConnectionId) {
        if let Some(i) = self.connections.iter().position(|c| *c == Some(id)) {
            self.ended |= self.attached[i];
        }
    }

    fn connection_closed(&mut self, _: ConnectionId) {
        self.ended = true;
    }

    fn check(&mut self, access: &Access<'_, Node>) -> Result<(), Errno> {
        if self.live()
            && access.epoch == Epoch(self.lease)
            && self.connections[access.node.side] == Some(access.connection)
        {
            Ok(())
        } else {
            Err(Errno::ESTALE)
        }
    }

    fn guard_read_delivery(&self, node: &Node) -> bool {
        node.file
    }

    fn with_delivery<T>(
        &mut self,
        access: &Access<'_, Node>,
        deliver: impl FnOnce() -> T,
    ) -> Result<T, Errno> {
        self.check(access)?;
        // A fresh private object store can only ever hold this one transfer.
        self.objects.with_delivery(self.objects.current()?, deliver)
    }

    fn lookup(&mut self, dir: &Node, name: WalkName<'_>) -> Result<Node, Errno> {
        if dir.file || name != WalkName::Child(dir.name()) {
            return Err(Errno::ENOENT);
        }
        Ok(Node { file: true, ..*dir })
    }

    fn describe(&self, node: &Node, _: Option<&()>) -> Entry {
        Entry {
            kind: if node.file {
                NodeKind::File
            } else {
                NodeKind::Directory
            },
            qid_path: (self.lease << 2) | ((node.side as u64) << 1) | u64::from(node.file),
            qid_version: 0,
            permissions: if node.file {
                [0o200, 0o400][node.side]
            } else {
                0o500
            },
            size: 0,
        }
    }

    fn open(&mut self, node: &Node, flags: OpenFlags) -> Result<(), Errno> {
        if flags.0 != u32::from(node.file && node.side == 0) {
            return Err(Errno::EACCES);
        }
        if node.file && std::mem::replace(&mut self.opened[node.side], true) {
            return Err(BUSY);
        }
        Ok(())
    }

    fn write(&mut self, node: &Node, _: &mut (), offset: u64, data: &[u8]) -> Result<u32, Errno> {
        if !node.file || node.side != 0 {
            return Err(Errno::EACCES);
        }
        let tx = self.tx.as_ref().ok_or(BUSY)?;
        if offset != 0
            || data.is_empty()
            || data.len() > MAX as usize
            || std::str::from_utf8(data).is_err()
        {
            return Err(Errno::EINVAL);
        }
        if !self.source.requested.load(Ordering::Acquire) {
            return Err(Errno::EAGAIN);
        }
        tx.try_send(data.to_vec()).map_err(|_| Errno::ESTALE)?;
        self.tx = None;
        Ok(data.len() as u32)
    }

    fn read(
        &mut self,
        node: &Node,
        _: &mut (),
        offset: u64,
        count: u32,
    ) -> Result<ReadOutcome, Errno> {
        if !node.file || node.side != 1 {
            return Err(Errno::EACCES);
        }
        if offset != 0 || count != MAX {
            return Err(Errno::EINVAL);
        }
        let id = match self.objects.current() {
            Err(Errno::ENOENT) => return Err(Errno::EAGAIN),
            result => result?,
        };
        Ok(ReadOutcome::Ready(self.objects.read(id, 0, count)?))
    }

    fn readdir(
        &mut self,
        dir: &Node,
        _: &mut (),
        cookie: u64,
        max: usize,
    ) -> Result<Vec<DirEntry>, Errno> {
        if dir.file {
            return Err(Errno::ENOTDIR);
        }
        if cookie != 0 || max == 0 {
            return Ok(Vec::new());
        }
        Ok(vec![DirEntry {
            name: dir.name().to_vec(),
            entry: self.describe(&Node { file: true, ..*dir }, None),
            next: 1,
        }])
    }

    fn release(&mut self, node: Node, handle: Option<()>) {
        if node.file && handle.is_some() {
            self.ended = true;
        }
    }
}
