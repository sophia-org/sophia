//! The recipient identity is captured at accept, never by looking up a PID
//! supplied by a claimant. Only the transport owns the strong lifetime.
use super::*;
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use sophia_9p::{Errno, ReadOutcome};
use sophia_protocol::provision::ListedGrant;
use std::sync::{Arc, Weak};

pub(super) struct Peer {
    pub pid: OwnedFd,
    pub transport: UnixStream,
    pub custody: LaunchCustody,
}
impl Peer {
    pub fn live(&self) -> bool {
        let mut fds = [
            PollFd::new(&self.pid, PollFlags::IN),
            PollFd::new(&self.transport, PollFlags::RDHUP),
        ];
        self.custody.is_live().unwrap_or(false)
            && poll(&mut fds, Some(&Timespec::default())) == Ok(0)
    }
}
#[derive(Clone)]
pub struct Recipient(Weak<Peer>, sophia_9p::unix::Wake);
impl Recipient {
    pub(super) fn new(peer: &Arc<Peer>, wake: sophia_9p::unix::Wake) -> Self {
        Self(Arc::downgrade(peer), wake)
    }
    pub fn wake(&self) -> sophia_9p::unix::Wake {
        self.1.clone()
    }
    pub fn issuer_custody(&self) -> Option<LaunchCustody> {
        Some(self.0.upgrade()?.custody.clone())
    }
    pub fn live(&self) -> bool {
        self.0.upgrade().is_some_and(|peer| peer.live())
    }
}

/// Session owns the actual launch relay and its queue. A closed grant
/// transport must invalidate every retained role even before remote cleanup.
pub trait GrantRelay: Send {
    fn live(&self) -> bool;
    fn write(&mut self, offset: u64, data: &[u8]) -> Result<u32, Errno>;
    fn read(&mut self, offset: u64, count: u32) -> Result<ReadOutcome, Errno>;
    fn release(&mut self);
}
pub enum Settlement {
    Denied,
    Unknown,
    Unavailable,
    Done,
    List(Vec<ListedGrant>),
    Granted {
        grant: NonZeroU64,
        directory: String,
        lifetime: u64,
        relay: Box<dyn GrantRelay>,
    },
}

/// Installed once by the owner of this protected issuer, on its worker.
/// No operation is delivered here until every ticket binding has matched.
pub trait Issuer: Send {
    fn refresh(&mut self) -> bool {
        true
    }
    fn settle(&mut self, request: &Request, recipient: Recipient, deadline: Instant) -> Settlement;
}
