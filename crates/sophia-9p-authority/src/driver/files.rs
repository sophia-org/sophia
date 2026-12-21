//! The admission, namespace and generation come from the owner. A fid
//! only selects a window in that view and a single result cell reader.
use super::*;
use sophia_9p::{
    Access, AttachContext, Attachment, DirEntry, Entry, Epoch, Export, NodeKind, OpenFlags,
    ReadOutcome, WalkName,
};

#[derive(Clone, Copy, Eq, PartialEq)]
enum Path {
    Root,
    Inject,
    Window(Window),
    Input(Window),
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) struct Node {
    connection: ConnectionId,
    path: Path,
}

impl Node {
    fn window(self) -> Option<Window> {
        match self.path {
            Path::Window(w) | Path::Input(w) => Some(w),
            _ => None,
        }
    }
}

impl Export for Files {
    type Node = Node;
    type Handle = u64;

    fn requires_authentication(&self) -> bool {
        true
    }

    fn attach(&mut self, claims: &AttachContext<'_>) -> Result<Attachment<Node>, Errno> {
        let connection = claims.connection;
        if !claims.uname.is_empty() || !claims.aname.is_empty() {
            return Err(Errno::EACCES);
        }
        if connection.0 > u64::MAX >> 2 {
            return Err(Errno::ENOSPC);
        }
        let peer = self.peers.get_mut(&connection).ok_or(Errno::EACCES)?;
        if !peer.live() {
            return Err(Errno::ESTALE);
        }
        if std::mem::replace(&mut peer.attached, true) {
            return Err(Errno(16));
        }
        Ok(Attachment {
            root: Node {
                connection,
                path: Path::Root,
            },
            epoch: Epoch(peer.grant.generation),
        })
    }

    fn wire_reset(&mut self, connection: ConnectionId) {
        if self.peers.get(&connection).is_some_and(|p| p.attached) {
            self.revoke(connection);
        }
    }

    fn connection_closed(&mut self, connection: ConnectionId) {
        self.revoke(connection);
        self.peers.remove(&connection);
    }

    fn check(&mut self, access: &Access<'_, Node>) -> Result<(), Errno> {
        let peer = self.peers.get(&access.connection).ok_or(Errno::ESTALE)?;
        if access.connection != access.node.connection
            || access.epoch != Epoch(peer.grant.generation)
            || !peer.live()
            || access
                .node
                .window()
                .is_some_and(|id| !self.visible(peer, id))
        {
            return Err(Errno::ESTALE);
        }
        Ok(())
    }

    fn guard_read_delivery(&self, _: &Node) -> bool {
        true
    }

    fn with_delivery<T>(
        &mut self,
        access: &Access<'_, Node>,
        deliver: impl FnOnce() -> T,
    ) -> Result<T, Errno> {
        self.check(access)?;
        if !self.peers[&access.connection].connected() {
            self.revoke(access.connection);
            return Err(Errno::ESTALE);
        }
        self.peers[&access.connection]
            .fenced(deliver)
            .ok_or(Errno::ESTALE)
    }

    fn lookup(&mut self, dir: &Node, name: WalkName<'_>) -> Result<Node, Errno> {
        let peer = self.peers.get(&dir.connection).ok_or(Errno::ESTALE)?;
        let path = match (dir.path, name) {
            (Path::Root, WalkName::Child(b"inject")) => Path::Inject,
            (Path::Inject, WalkName::Child(name)) => {
                let window = Window::parse(name).ok_or(Errno::ENOENT)?;
                if !self.visible(peer, window) {
                    return Err(Errno::ENOENT);
                }
                Path::Window(window)
            }
            (Path::Window(w), WalkName::Child(b"input")) => Path::Input(w),
            (Path::Window(_), WalkName::Parent) => Path::Inject,
            (Path::Inject, WalkName::Parent) => Path::Root,
            _ => return Err(Errno::ENOENT),
        };
        Ok(Node { path, ..*dir })
    }

    fn describe(&self, node: &Node, _: Option<&u64>) -> Entry {
        let path = match node.path {
            Path::Root => node.connection.0 * 4,
            Path::Inject => node.connection.0 * 4 + 1,
            Path::Window(w) => w.0 * 4 + 2,
            Path::Input(w) => w.0 * 4 + 3,
        };
        let file = matches!(node.path, Path::Input(_));
        Entry {
            qid_path: path,
            qid_version: 0,
            kind: if file {
                NodeKind::File
            } else {
                NodeKind::Directory
            },
            permissions: if file { 0o600 } else { 0o500 },
            size: 0,
        }
    }

    fn open(&mut self, node: &Node, flags: OpenFlags) -> Result<u64, Errno> {
        if matches!(node.path, Path::Input(_)) {
            if flags.0 != 2 {
                return Err(Errno::EACCES);
            }
            self.opens = self.opens.checked_add(1).ok_or(Errno::EIO)?;
            Ok(self.opens)
        } else if flags.0 == 0 {
            Ok(0)
        } else {
            Err(Errno::EACCES)
        }
    }

    fn write(&mut self, node: &Node, open: &mut u64, _: u64, bytes: &[u8]) -> Result<u32, Errno> {
        let Path::Input(window) = node.path else {
            return Err(Errno::EISDIR);
        };
        let transition = Transition::decode(bytes);
        let result = self.accept(node.connection, window, *open, transition);
        if let Err(error) = result {
            self.record(
                node.connection,
                window,
                transition.map(|t| Kind::of(t.kind)),
                Decision::Refused(error),
            );
            return Err(error);
        }
        Ok(record::BYTES as u32)
    }

    fn read(
        &mut self,
        node: &Node,
        open: &mut u64,
        _: u64,
        count: u32,
    ) -> Result<ReadOutcome, Errno> {
        if !matches!(node.path, Path::Input(_)) {
            return Err(Errno::EISDIR);
        }
        if count < record::BYTES as u32 {
            return Err(Errno::EINVAL);
        }
        let peer = self.peers.get_mut(&node.connection).ok_or(Errno::ESTALE)?;
        let Some(cell) = peer.cell.filter(|c| c.open == Some(*open)) else {
            return Ok(ReadOutcome::Ready(Vec::new()));
        };
        let Some(outcome) = cell.result else {
            return Ok(ReadOutcome::Pending);
        };
        peer.cell = None;
        Ok(ReadOutcome::Ready(outcome.encode(cell.sequence)))
    }

    fn release(&mut self, node: Node, handle: Option<u64>) {
        if let Some(open) = handle
            && open != 0
            && let Some(peer) = self.peers.get_mut(&node.connection)
            && let Some(cell) = &mut peer.cell
            && cell.open == Some(open)
        {
            if cell.result.is_some() {
                peer.cell = None;
            } else {
                cell.open = None;
            }
        }
    }

    fn readdir(
        &mut self,
        dir: &Node,
        _: &mut u64,
        cookie: u64,
        limit: usize,
    ) -> Result<Vec<DirEntry>, Errno> {
        let peer = self.peers.get(&dir.connection).ok_or(Errno::ESTALE)?;
        let entry = |path, name, next| DirEntry {
            name,
            next,
            entry: self.describe(&Node { path, ..*dir }, None),
        };
        if limit == 0 {
            return Ok(Vec::new());
        }
        match dir.path {
            Path::Root if cookie == 0 => Ok(vec![entry(Path::Inject, b"inject".to_vec(), 1)]),
            Path::Inject => Ok(self
                .windows
                .keys()
                .filter(|w| w.0 > cookie && self.visible(peer, **w))
                .take(limit)
                .map(|&w| entry(Path::Window(w), w.name().into_bytes(), w.0))
                .collect()),
            Path::Window(w) if cookie == 0 => Ok(vec![entry(Path::Input(w), b"input".to_vec(), 1)]),
            Path::Input(_) => Err(Errno::ENOTDIR),
            _ => Ok(Vec::new()),
        }
    }
}
