use super::{GrantRelay, Issuer, Recipient, Settlement, recipient::Peer};
use super::{Instant, LIFETIME, LaunchCustody, OwnedFd, Request, UnixStream};
use sophia_9p::{
    ConnectionId,
    export::*,
    records::{Errno, OpenAccess, OpenFlags},
};
use sophia_protocol::provision::Outcome;
use sophia_protocol::provision::{API, ATTACH};
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Node {
    Root,
    Api,
    Request,
    Ticket,
    Result,
    Relay,
    Rpc,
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
    Settled(Vec<u8>),
}

pub(super) struct Provision {
    base: u64,
    peer: Arc<Peer>,
    relay: Option<Box<dyn GrantRelay>>,
    switched: bool,
    attached: bool,
    rpc_open: bool,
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
            peer: Arc::new(Peer {
                pid,
                transport,
                custody,
                end: Arc::default(),
            }),
            relay: None,
            switched: false,
            attached: false,
            rpc_open: false,
            deadline: Instant::now() + LIFETIME,
            state: State::Empty,
            result_read: false,
            ended: false,
        }
    }
    pub(super) fn granted(&self) -> bool {
        self.relay.is_some()
    }
    pub(super) fn live(&self) -> bool {
        !self.ended
            && self.peer.live()
            && match self.relay.as_ref() {
                Some(relay) => relay.live(),
                None => Instant::now() < self.deadline,
            }
    }
    pub(super) fn settle(
        &mut self,
        which: &[u8; 32],
        operation: &Request,
        issuer: &mut dyn Issuer,
        wake: sophia_9p::unix::Wake,
    ) -> bool {
        if !matches!(&self.state,State::Requested{ticket,request} if ticket==which && request==operation)
            || !self.live()
        {
            return false;
        }
        let result = issuer.settle(operation, Recipient::new(&self.peer, wake), self.deadline);
        if !self.live() {
            self.ended = true;
            return true;
        }
        let outcome = match result {
            Settlement::Granted {
                grant,
                directory,
                lifetime,
                relay,
            } if matches!(operation, Request::Issue(_)) && relay.live() => {
                self.relay = Some(relay);
                Outcome::Granted {
                    grant,
                    directory,
                    lifetime,
                }
            }
            Settlement::Granted { .. } | Settlement::Unavailable => Outcome::Unavailable,
            Settlement::Denied => Outcome::Denied,
            Settlement::Unknown => Outcome::Unknown,
            Settlement::Done => Outcome::Done,
            Settlement::List(entries) => Outcome::List(entries),
        };
        self.state = State::Settled(outcome.encode());
        self.deadline = Instant::now() + LIFETIME;
        true
    }
    fn bytes(&self, node: Node) -> Result<&[u8], Errno> {
        match (node, &self.state) {
            (Node::Api, _) => Ok(API),
            (Node::Ticket, State::Requested { ticket, .. }) => Ok(ticket),
            (Node::Result, State::Settled(result)) => Ok(result.as_slice()),
            (Node::Ticket | Node::Result, _) => Err(Errno::EAGAIN),
            _ => Err(Errno::EACCES),
        }
    }
}
impl Export for Provision {
    type Node = Node;
    type Handle = ();
    fn attach(&mut self, ctx: &AttachContext<'_>) -> Result<Attachment<Node>, Errno> {
        if !self.live() {
            return Err(Errno::ESTALE);
        }
        let root = match ctx.aname {
            ATTACH if !self.switched => Node::Root,
            b"sophia-launch-relay-v1"
                if self.granted() && ctx.uname.is_empty() && ctx.n_uname == u32::MAX =>
            {
                if self.attached && !self.switched {
                    return Err(Errno(16));
                }
                self.switched = true;
                Node::Relay
            }
            _ => return Err(Errno::EACCES),
        };
        self.attached = true;
        Ok(Attachment {
            root,
            epoch: Epoch(self.base),
        })
    }
    fn wire_reset(&mut self, _: ConnectionId) {
        self.attached = false;
    }
    fn check(&mut self, a: &Access<'_, Node>) -> Result<(), Errno> {
        if a.epoch != Epoch(self.base) || !self.live() {
            return Err(Errno::ESTALE);
        }
        Ok(())
    }
    fn last_fid_clunked(&mut self, _: ConnectionId) {
        self.attached = false;
        self.ended |= self.result_read && !self.granted();
    }
    fn guard_read_delivery(&self, _: &Node) -> bool {
        true
    }
    fn lookup(&mut self, dir: &Node, name: WalkName<'_>) -> Result<Node, Errno> {
        if *dir == Node::Relay {
            return match name {
                WalkName::Child(b"rpc") => Ok(Node::Rpc),
                WalkName::Parent => Ok(Node::Relay),
                _ => Err(Errno::ENOENT),
            };
        }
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
            kind: if matches!(node, Node::Root | Node::Relay) {
                NodeKind::Directory
            } else {
                NodeKind::File
            },
            qid_path: self.base + *node as u64,
            qid_version: 0,
            permissions: match node {
                Node::Root | Node::Relay => 0o500,
                Node::Rpc => 0o600,
                Node::Request => 0o200,
                _ => 0o400,
            },
            size: self.bytes(*node).map_or(0, |b| b.len() as u64),
        }
    }
    fn open(&mut self, node: &Node, flags: OpenFlags) -> Result<(), Errno> {
        if *node == Node::Rpc {
            if flags != OpenFlags(2) {
                return Err(Errno::EACCES);
            }
            if self.rpc_open {
                return Err(Errno(16));
            }
            self.rpc_open = true;
            return Ok(());
        }
        if *node == Node::Relay {
            return Err(Errno::EACCES);
        }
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
        if *node == Node::Rpc {
            return self
                .relay
                .as_mut()
                .ok_or(Errno::ESTALE)?
                .read(offset, count);
        }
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
        if *node == Node::Rpc {
            return self
                .relay
                .as_mut()
                .ok_or(Errno::ESTALE)?
                .write(offset, data);
        }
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
    fn release(&mut self, node: Node, handle: Option<()>) {
        if node == Node::Rpc && handle.is_some() {
            self.rpc_open = false;
            if let Some(relay) = &mut self.relay {
                relay.release();
            }
        }
    }
}
