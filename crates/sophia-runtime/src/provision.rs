//! Session-owned provisioning transport for one explicitly authorized protected
//! launch. The namespace publisher owns the private listener pathname.
use crate::namespace_publication::{
    NamespacePublisher, NamespaceViewLease, PreparedNamespace, PublishedNamespace,
};
use crate::{
    LaunchChannel, LaunchCustody, LaunchReservation, ProcessSupervisor, ProtectionDomainRole,
};
use rustix::net::{RecvFlags, recv};
use sophia_9p::{records::Limits, unix::Server};
use sophia_protocol::provision::{MAX_PACKET, Request};
use std::{
    io,
    num::NonZeroU64,
    os::{
        fd::{AsFd, OwnedFd},
        unix::net::{UnixListener, UnixStream},
    },
    time::{Duration, Instant},
};

mod files;
mod recipient;
use files::Provision;
pub use recipient::{GrantRelay, Issuer, Recipient, RecipientEnd, Settlement};

const SLOTS: usize = 8;
// A transport guard independent of the tighter Session and issuer budgets.
const MAX_GRANTS: usize = 16;
const LIFETIME: Duration = Duration::from_secs(5);

/// Kept by Session until the exact launch has entered its protection domain.
pub struct IssuerReservation {
    receiver: OwnedFd,
    launch: LaunchReservation,
}
impl IssuerReservation {
    pub fn reserve(generation: u64) -> io::Result<(Self, UnixStream, LaunchChannel)> {
        let (auth, receiver, child) = LaunchChannel::reserve_for_issuer(generation)?;
        // Refuse before a listener is published on kernels without peer pidfds.
        sophia_linux_peer::socket_peer_pidfd(auth.as_fd())?;
        Ok((
            Self {
                receiver,
                launch: child.reservation(),
            },
            auth,
            child,
        ))
    }
    pub fn launch_generation(&self) -> u64 {
        self.launch.generation()
    }

    /// Commit the socket and its generation directory together. The launch
    /// owner retains the result until the protected child can prove custody.
    pub fn publish(
        self,
        publisher: &mut NamespacePublisher,
        prepared: PreparedNamespace,
    ) -> io::Result<(PublishedNamespace, PublishedIssuer)> {
        let listener = prepared.bind_provision()?;
        let namespace = publisher.publish(prepared)?;
        let issuer = PublishedIssuer {
            reservation: self,
            listener,
            lease: namespace.lease.clone(),
        };
        Ok((namespace, issuer))
    }
}

pub struct PublishedIssuer {
    reservation: IssuerReservation,
    listener: UnixListener,
    lease: NamespaceViewLease,
}

impl PublishedIssuer {
    pub fn start(self, supervisor: &mut ProcessSupervisor) -> io::Result<IssuerListener> {
        self.start_with(supervisor, Box::new(Disabled))
    }

    pub fn start_with(
        self,
        supervisor: &mut ProcessSupervisor,
        issuer: Box<dyn Issuer>,
    ) -> io::Result<IssuerListener> {
        let Self {
            reservation,
            listener,
            lease,
        } = self;
        let view = NonZeroU64::new(lease.view().revision).ok_or(io::ErrorKind::InvalidData)?;
        let custody = supervisor
            .launch_custody(&reservation.launch, ProtectionDomainRole::NamespaceClient)?
            .ok_or(io::ErrorKind::PermissionDenied)?;

        Ok(IssuerListener {
            live: Some(Live {
                listener,
                receiver: reservation.receiver,
                _lease: lease,
                custody,
                view,
                issuer,
                issuer_closed: false,
                peers: Vec::new(),
                next_qid: 1,
            }),
            dropped: 0,
        })
    }
}
pub struct IssuerListener {
    live: Option<Live>,
    dropped: u64,
}
struct Live {
    _lease: NamespaceViewLease,
    listener: UnixListener,
    receiver: OwnedFd,
    custody: LaunchCustody,
    view: NonZeroU64,
    issuer: Box<dyn Issuer>,
    issuer_closed: bool,
    peers: Vec<Server<Provision>>,
    next_qid: u64,
}
impl IssuerListener {
    pub fn dropped_datagrams(&self) -> u64 {
        self.dropped
    }
    /// Bounded worker wait. A closed issuer descriptor isn't a grant
    /// cancellation and must not keep the worker spinning on hangup.
    pub fn wait(&self, limit: Duration) -> io::Result<()> {
        use rustix::event::{PollFd, PollFlags, Timespec, poll};
        let Some(live) = &self.live else {
            return Ok(());
        };
        let mut fds = vec![PollFd::new(&live.listener, PollFlags::IN)];
        if !live.issuer_closed {
            fds.push(PollFd::new(&live.receiver, PollFlags::IN));
        }
        live.custody.visit_poll_fds(&mut |fd| fds.push(fd));
        for peer in &live.peers {
            peer.visit_poll_fds(|fd| fds.push(fd));
        }
        let interval = Timespec::try_from(limit).map_err(io::Error::other)?;
        match poll(&mut fds, Some(&interval)) {
            Ok(_) | Err(rustix::io::Errno::INTR) => Ok(()),
            Err(e) => Err(e.into()),
        }
    }
    pub fn connections(&self) -> usize {
        self.live.as_ref().map_or(0, |live| live.peers.len())
    }

    /// A provisioning worker supplies the current policy view on each visit.
    /// Loss of policy or custody permanently closes this listener and its peers.
    pub fn service(&mut self, current: Option<NonZeroU64>) -> io::Result<bool> {
        let Some(live) = self.live.as_mut() else {
            return Ok(false);
        };
        let result = if current == Some(live.view) {
            live.turn(&mut self.dropped)
        } else {
            Ok(false)
        };
        if !matches!(result, Ok(true)) {
            self.live = None;
        }
        result
    }
}
impl Live {
    fn turn(&mut self, dropped: &mut u64) -> io::Result<bool> {
        if !self.custody.is_live()? || !self.issuer.refresh() {
            return Ok(false);
        }
        self.peers.retain_mut(|peer| {
            peer.export().live()
                && peer.turn(Some(Duration::ZERO)).unwrap_or(false)
                && peer.connection_count() != 0
                && peer.export().live()
        });
        for _ in 0..SLOTS {
            let (stream, _) = match self.listener.accept() {
                Ok(pair) => pair,
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(e),
            };
            if self.peers.len() >= MAX_GRANTS + SLOTS
                || self.peers.iter().filter(|p| !p.export().granted()).count() >= SLOTS
            {
                continue;
            }
            let Ok(pid) = sophia_linux_peer::socket_peer_pidfd(stream.as_fd()) else {
                continue;
            };
            let base = self.next_qid;
            self.next_qid = base
                .checked_add(7)
                .ok_or_else(|| io::Error::other("provisioning qid exhaustion"))?;
            let export = Provision::new(base, pid, stream.try_clone()?, self.custody.clone());
            let limits = Limits::new(64 * 1024, 512, 8, 16, 128 * 1024, 1)
                .expect("fixed provisioning limits");
            let mut peer = Server::new(export, limits)?;
            if peer.adopt(stream).is_ok() {
                self.peers.push(peer);
            }
        }
        // One extra byte rejects an oversized packet even if recv truncated it.
        if self.issuer_closed {
            return Ok(true);
        }
        let mut buf = [0; MAX_PACKET + 1];
        for _ in 0..SLOTS {
            let n = match recv(&self.receiver, &mut buf[..], RecvFlags::DONTWAIT) {
                Ok((_, n)) => n,
                Err(rustix::io::Errno::AGAIN) => break,
                Err(rustix::io::Errno::INTR) => continue,
                Err(e) => return Err(e.into()),
            };
            if n == 0 {
                // A zero-length datagram can also be sent by a live writer.
                let mut fds = [rustix::event::PollFd::new(
                    &self.receiver,
                    rustix::event::PollFlags::HUP,
                )];
                rustix::event::poll(&mut fds, Some(&rustix::event::Timespec::default()))?;
                if !fds[0].revents().is_empty() {
                    self.issuer_closed = true;
                    // Closing the issuer descriptor after sending does not cancel the result.
                    break;
                }
            }
            if let Some((ticket, request)) = Request::from_packet(&buf[..n])
                && self.peers.iter_mut().any(|p| {
                    let wake = p.wake();
                    p.export_mut()
                        .settle(ticket, &request, self.issuer.as_mut(), wake)
                })
            {
                continue;
            }
            *dropped = dropped.saturating_add(1);
        }
        Ok(true)
    }
}

// An owner without a grant allocator can only report an empty set.
struct Disabled;
impl Issuer for Disabled {
    fn settle(&mut self, request: &Request, _: Recipient, _: Instant) -> Settlement {
        match request {
            Request::Issue(_) => Settlement::Unavailable,
            Request::Renew(_) | Request::Revoke(_) => Settlement::Unknown,
            Request::List => Settlement::List(Vec::new()),
            Request::RevokeAll => Settlement::Done,
        }
    }
}
