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
    Launch,
    Act,
    Capture,
    Window(Window),
    Input(Window),
    Windows,
}

/// The longest request, such as the name of a registered application.
const NAME: usize = 256;

/// What became of a request in `launch`, `act` or `capture`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Launched {
    Started,
    /// What `act` asked for has happened.
    Done,
    /// The picture with this number waits to be taken.
    Ready(u64),
    /// Not one of those that the owner allows. A window or an application that
    /// is kept from the program gets this answer as well as one that is not there.
    NotListed,
    /// The person is using the desktop. Ask again later.
    Busy,
    Failed,
}

impl Launched {
    fn text(self) -> String {
        match self {
            Self::Started => "started\n",
            Self::Done => "done\n",
            Self::Ready(serial) => return format!("ready {serial}\n"),
            Self::NotListed => "not-listed\n",
            Self::Busy => "busy\n",
            Self::Failed => "failed\n",
        }
        .into()
    }
}

/// One request at a time. Its answer belongs to the open that wrote it.
#[derive(Default)]
pub(super) enum Launch {
    #[default]
    Idle,
    Asked(u64, String),
    /// The owner has it. None if the asking open has gone.
    Taken(Option<u64>),
    Done(u64, Launched),
}

impl Launch {
    pub(super) fn take(&mut self) -> Option<String> {
        let Self::Asked(open, name) = self else {
            return None;
        };
        let (open, name) = (*open, std::mem::take(name));
        *self = Self::Taken(Some(open));
        Some(name)
    }

    /// The owner never takes this one.
    pub(super) fn drop_asked(&mut self, result: Launched) {
        if let Self::Asked(open, _) = self {
            *self = Self::Done(*open, result);
        }
    }

    pub(super) fn finish(&mut self, result: Launched) {
        if let Self::Taken(open) = self {
            *self = open.map_or(Self::Idle, |open| Self::Done(open, result));
        }
    }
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

impl Path {
    /// The requests of this file, if the peer has it.
    fn requests(self, peer: &mut Peer) -> Option<&mut Launch> {
        match self {
            Self::Launch => peer.launch.as_mut(),
            Self::Act => peer.act.as_mut(),
            Self::Capture => peer.capture.as_mut(),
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
            (Path::Root, WalkName::Child(b"launch")) if peer.launch.is_some() => Path::Launch,
            (Path::Root, WalkName::Child(b"act")) if peer.act.is_some() => Path::Act,
            (Path::Root, WalkName::Child(b"capture")) if peer.capture.is_some() => Path::Capture,
            (Path::Root, WalkName::Child(b"windows")) if peer.launch.is_some() => Path::Windows,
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
            // No connection and no window has the number 0.
            Path::Capture => 0,
            Path::Act => 1,
            Path::Launch => 2,
            Path::Windows => 3,
            Path::Window(w) => w.0 * 4 + 2,
            Path::Input(w) => w.0 * 4 + 3,
        };
        let file = !matches!(node.path, Path::Root | Path::Inject | Path::Window(_));
        Entry {
            qid_path: path,
            qid_version: 0,
            kind: if file {
                NodeKind::File
            } else {
                NodeKind::Directory
            },
            permissions: match node.path {
                Path::Windows => 0o400,
                _ if file => 0o600,
                _ => 0o500,
            },
            size: 0,
        }
    }

    fn open(&mut self, node: &Node, flags: OpenFlags) -> Result<u64, Errno> {
        if matches!(
            node.path,
            Path::Input(_) | Path::Launch | Path::Act | Path::Capture
        ) {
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
        let window = match node.path {
            Path::Input(window) => window,
            Path::Launch | Path::Act | Path::Capture => return self.ask(node, *open, bytes),
            _ => return Err(Errno::EISDIR),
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
        offset: u64,
        count: u32,
    ) -> Result<ReadOutcome, Errno> {
        if matches!(node.path, Path::Launch | Path::Act | Path::Capture) {
            let peer = self.peers.get_mut(&node.connection).ok_or(Errno::ESTALE)?;
            let launch = node.path.requests(peer).ok_or(Errno::ESTALE)?;
            return Ok(match launch {
                Launch::Done(by, result) if by == open => {
                    let text = result.text();
                    if (count as usize) < text.len() {
                        return Err(Errno::EINVAL);
                    }
                    *launch = Launch::Idle;
                    ReadOutcome::Ready(text.into_bytes())
                }
                Launch::Asked(by, _) | Launch::Taken(Some(by)) if by == open => {
                    ReadOutcome::Pending
                }
                _ => ReadOutcome::Ready(Vec::new()),
            });
        }
        if node.path == Path::Windows {
            let peer = self.peers.get(&node.connection).ok_or(Errno::ESTALE)?;
            let mut text = String::new();
            for window in self.windows.keys().filter(|w| self.visible(peer, **w)) {
                let about = self.about.get(window).map_or("", String::as_str);
                text += &format!("{} {about}\n", window.name());
            }
            // A window can come or go before a second read, which would then
            // begin inside another line.
            if offset != 0 {
                text.clear();
            } else if (count as usize) < text.len() {
                return Err(Errno::EINVAL);
            } else if let Some(peer) = self.peers.get_mut(&node.connection) {
                peer.unread &= self.paused;
            }
            return Ok(ReadOutcome::Ready(text.into_bytes()));
        }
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
        if matches!(node.path, Path::Launch | Path::Act | Path::Capture) {
            let peer = self.peers.get_mut(&node.connection);
            if let Some(launch) = peer.and_then(|p| node.path.requests(p)) {
                match launch {
                    Launch::Asked(by, _) | Launch::Done(by, _) if Some(*by) == handle => {
                        *launch = Launch::Idle;
                    }
                    Launch::Taken(by) if *by == handle => *by = None,
                    _ => {}
                }
            }
            return;
        }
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
            Path::Root => {
                let names = [
                    (Path::Inject, "inject", 1),
                    (Path::Launch, "launch", 2),
                    (Path::Windows, "windows", 3),
                    (Path::Act, "act", 4),
                    (Path::Capture, "capture", 5),
                ];
                let count = match (&peer.launch, &peer.act) {
                    (None, _) => 1,
                    (_, None) => 3,
                    _ => 5,
                };
                Ok(names
                    .into_iter()
                    .take(count)
                    .filter(|(_, _, next)| *next > cookie)
                    .take(limit)
                    .map(|(path, name, next)| entry(path, name.into(), next))
                    .collect())
            }
            Path::Inject => Ok(self
                .windows
                .keys()
                .filter(|w| w.0 > cookie && self.visible(peer, **w))
                .take(limit)
                .map(|&w| entry(Path::Window(w), w.name().into_bytes(), w.0))
                .collect()),
            Path::Window(w) if cookie == 0 => Ok(vec![entry(Path::Input(w), b"input".to_vec(), 1)]),
            Path::Input(_) | Path::Windows | Path::Launch | Path::Act | Path::Capture => {
                Err(Errno::ENOTDIR)
            }
            _ => Ok(Vec::new()),
        }
    }
}

impl Files {
    fn ask(&mut self, node: &Node, open: u64, name: &[u8]) -> Result<u32, Errno> {
        let peer = self.peers.get_mut(&node.connection).ok_or(Errno::ESTALE)?;
        let waits = (self.paused || peer.unread) && node.path != Path::Capture;
        let launch = node.path.requests(peer).ok_or(Errno::ESTALE)?;
        if !self.active {
            return Err(Errno::EACCES);
        }
        if !matches!(launch, Launch::Idle) {
            return Err(Errno::EAGAIN);
        }
        let asked = std::str::from_utf8(name)
            .ok()
            .filter(|name| (1..=NAME).contains(&name.len()) && !name.chars().any(char::is_control));
        *launch = Launch::Asked(open, asked.ok_or(Errno::EINVAL)?.to_owned());
        if waits {
            launch.drop_asked(Launched::Busy);
        }
        Ok(name.len() as u32)
    }
}
