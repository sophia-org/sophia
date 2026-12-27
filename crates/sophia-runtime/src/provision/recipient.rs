//! The recipient identity is captured at accept, never by looking up a PID
//! supplied by a claimant. Only the transport owns the strong lifetime.
use super::*;
use rustix::event::{PollFd, PollFlags};
use sophia_9p::{Errno, ReadOutcome};
use sophia_protocol::provision::ListedGrant;
use std::sync::{Arc, OnceLock, Weak};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RecipientEnd {
    Issuer,
    Opener,
    Channel,
    ObservationFailed,
}

pub(super) struct Peer {
    pub pid: OwnedFd,
    pub transport: UnixStream,
    pub custody: LaunchCustody,
    pub end: Arc<OnceLock<RecipientEnd>>,
}
/// Elsewhere no recipient exists, because no issuer can be reserved.
#[cfg(target_os = "linux")]
const CHANNEL_END: PollFlags = PollFlags::RDHUP;
#[cfg(not(target_os = "linux"))]
const CHANNEL_END: PollFlags = PollFlags::HUP;

impl Peer {
    pub fn live(&self) -> bool {
        if self.end.get().is_some() {
            return false;
        }
        let reason = match self.custody.poll_recipient(
            PollFd::new(&self.pid, PollFlags::IN),
            PollFd::new(&self.transport, CHANNEL_END),
        ) {
            Ok(None) => RecipientEnd::Issuer,
            Ok(Some([opener, channel])) if opener.is_empty() && channel.is_empty() => {
                return self.end.get().is_none();
            }
            Ok(Some([opener, _])) if opener.contains(PollFlags::IN) => RecipientEnd::Opener,
            Ok(Some([_, channel])) if !channel.is_empty() => RecipientEnd::Channel,
            _ => RecipientEnd::ObservationFailed,
        };
        let _ = self.end.set(reason);
        false
    }
}
#[derive(Clone)]
pub struct Recipient(
    Weak<Peer>,
    sophia_9p::unix::Wake,
    Arc<OnceLock<RecipientEnd>>,
);
impl Recipient {
    pub(super) fn new(peer: &Arc<Peer>, wake: sophia_9p::unix::Wake) -> Self {
        Self(Arc::downgrade(peer), wake, peer.end.clone())
    }
    pub fn wake(&self) -> sophia_9p::unix::Wake {
        self.1.clone()
    }
    pub fn issuer_custody(&self) -> Option<LaunchCustody> {
        Some(self.0.upgrade()?.custody.clone())
    }
    pub fn live(&self) -> bool {
        self.end().is_none()
    }
    /// Keep the observation for audit after the transport drops its last
    /// reference. This retains neither the socket nor the process handle.
    pub fn end(&self) -> Option<RecipientEnd> {
        if self.0.upgrade().is_some_and(|peer| peer.live()) {
            None
        } else {
            Some(self.2.get().copied().unwrap_or(RecipientEnd::Channel))
        }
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
