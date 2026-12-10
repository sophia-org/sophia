use super::{Instant, LIFETIME, LaunchCustody, OwnedFd, Request, UnixStream};
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use sophia_9p::{
    ConnectionId,
    export::*,
    records::{Errno, OpenAccess, OpenFlags},
};
use sophia_protocol::provision::{API, ATTACH};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Node {
    Root,
    Api,
    Request,
    Ticket,
    Result,
}
const FILES: [(&[u8], Node); 4] = [
    (b"api", Node::Api),
    (b"request", Node::Request),
    (b"ticket", Node::Ticket),
    (b"result", Node::Result),
];
enum State {
    Empty,
    Requested { ticket: [u8; 32], request: Request },
    Settled(&'static [u8]),
}

pub(super) struct Provision {
    base: u64,
    custody: LaunchCustody,
    pid: OwnedFd,
    transport: UnixStream,
    deadline: Instant,
    state: State,
    result_read: bool,
    ended: bool,
}
impl Provision {
    pub(super) fn new(
        base: u64,
        pid: OwnedFd,
        transport: UnixStream,
        custody: LaunchCustody,
    ) -> Self {
        Self {
            base,
            pid,
            transport,
            custody,
            deadline: Instant::now() + LIFETIME,
            state: State::Empty,
            result_read: false,
            ended: false,
        }
    }
    pub(super) fn live(&self) -> bool {
        if self.ended || Instant::now() >= self.deadline || !self.custody.is_live().unwrap_or(false)
        {
            return false;
        }
        let mut fds = [
            PollFd::new(&self.pid, PollFlags::IN),
            PollFd::new(&self.transport, PollFlags::RDHUP),
        ];
        poll(&mut fds, Some(&Timespec::default())) == Ok(0)
    }
    pub(super) fn settle(&mut self, which: &[u8; 32], operation: &Request) -> bool {
        if !matches!(&self.state,State::Requested{ticket,request} if ticket==which && request==operation)
            || !self.live()
        {
            return false;
        }
        // This slice has no grant allocator or live grant entries.
        let result:&[u8]=match operation {
            Request::Issue(_)=>br#"{"version":1,"status":"unavailable","grant":null,"directory":null,"lifetime":null,"grants":null}"#,
            Request::Renew(_)|Request::Revoke(_)=>br#"{"version":1,"status":"unknown","grant":null,"directory":null,"lifetime":null,"grants":null}"#,
            Request::List=>br#"{"version":1,"status":"done","grant":null,"directory":null,"lifetime":null,"grants":[]}"#,
            Request::RevokeAll=>br#"{"version":1,"status":"done","grant":null,"directory":null,"lifetime":null,"grants":null}"#,
        };
        self.state = State::Settled(result);
        self.deadline = Instant::now() + LIFETIME;
        true
    }
    fn bytes(&self, node: Node) -> Result<&[u8], Errno> {
        match (node, &self.state) {
            (Node::Api, _) => Ok(API),
            (Node::Ticket, State::Requested { ticket, .. }) => Ok(ticket),
            (Node::Result, State::Settled(result)) => Ok(result),
            (Node::Ticket | Node::Result, _) => Err(Errno::EAGAIN),
            _ => Err(Errno::EACCES),
        }
    }
}
impl Export for Provision {
    type Node = Node;
    type Handle = ();
    fn attach(&mut self, ctx: &AttachContext<'_>) -> Result<Attachment<Node>, Errno> {
        if ctx.aname != ATTACH || !self.live() {
            return Err(Errno::EACCES);
        }
        Ok(Attachment {
            root: Node::Root,
            epoch: Epoch(self.base),
        })
    }
    fn check(&mut self, a: &Access<'_, Node>) -> Result<(), Errno> {
        if a.epoch != Epoch(self.base) || !self.live() {
            return Err(Errno::ESTALE);
        }
        Ok(())
    }
    fn last_fid_clunked(&mut self, _: ConnectionId) {
        self.ended |= self.result_read;
    }
    fn guard_read_delivery(&self, _: &Node) -> bool {
        true
    }
    fn lookup(&mut self, dir: &Node, name: WalkName<'_>) -> Result<Node, Errno> {
        if *dir != Node::Root {
            return Err(Errno::ENOTDIR);
        }
        match name {
            WalkName::Parent => Ok(Node::Root),
            WalkName::Child(key) => FILES
                .iter()
                .find(|(n, _)| *n == key)
                .map(|(_, v)| *v)
                .ok_or(Errno::ENOENT),
        }
    }
    fn describe(&self, node: &Node, _: Option<&()>) -> Entry {
        Entry {
            kind: if *node == Node::Root {
                NodeKind::Directory
            } else {
                NodeKind::File
            },
            qid_path: self.base + *node as u64,
            qid_version: 0,
            permissions: match node {
                Node::Root => 0o500,
                Node::Request => 0o200,
                _ => 0o400,
            },
            size: self.bytes(*node).map_or(0, |b| b.len() as u64),
        }
    }
    fn open(&mut self, node: &Node, flags: OpenFlags) -> Result<(), Errno> {
        let access = if *node == Node::Request {
            OpenAccess::Write
        } else {
            OpenAccess::Read
        };
        if flags.access() != Some(access) || flags.truncate() || flags.append() {
            return Err(Errno::EACCES);
        }
        Ok(())
    }
    fn read(
        &mut self,
        node: &Node,
        _: &mut (),
        offset: u64,
        count: u32,
    ) -> Result<ReadOutcome, Errno> {
        let bytes = self.bytes(*node)?;
        let i = usize::try_from(offset)
            .unwrap_or(usize::MAX)
            .min(bytes.len());
        let chunk = bytes[i..i.saturating_add(count as usize).min(bytes.len())].to_vec();
        if *node == Node::Result && !chunk.is_empty() {
            self.result_read = true;
        }
        Ok(ReadOutcome::Ready(chunk))
    }
    fn write(&mut self, node: &Node, _: &mut (), offset: u64, data: &[u8]) -> Result<u32, Errno> {
        if *node != Node::Request {
            return Err(Errno::EACCES);
        }
        if offset != 0 {
            return Err(Errno::EINVAL);
        }
        if !matches!(self.state, State::Empty) {
            return Err(Errno(16));
        }
        let request = Request::from_json(data).ok_or(Errno::EINVAL)?;
        let mut ticket = [0; 32];
        let n = rustix::rand::getrandom(&mut ticket, rustix::rand::GetRandomFlags::NONBLOCK)
            .map_err(|_| Errno::EAGAIN)?;
        if n != ticket.len() {
            return Err(Errno::EAGAIN);
        }
        self.state = State::Requested { ticket, request };
        Ok(data.len() as u32)
    }
    fn readdir(
        &mut self,
        _: &Node,
        _: &mut (),
        cookie: u64,
        max: usize,
    ) -> Result<Vec<DirEntry>, Errno> {
        Ok(FILES
            .iter()
            .enumerate()
            .skip(usize::try_from(cookie).unwrap_or(usize::MAX))
            .take(max)
            .map(|(i, (name, node))| DirEntry {
                name: name.to_vec(),
                entry: self.describe(node, None),
                next: i as u64 + 1,
            })
            .collect())
    }
    fn release(&mut self, _: Node, _: Option<()>) {}
}
