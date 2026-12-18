//! Owner-driven non-image upgrade for a single admitted 9P connection.
//! There is no listener here. A role must authenticate both channels before
//! creating this state and hold its own delivery guard across every write.
use rustix::event::{PollFd, PollFlags, Timespec, poll};
#[cfg(feature = "observer-transport")]
pub mod grant;
use sophia_9p::{ConnectionId, Errno, Export, ReadOutcome, unix::Server};
use sophia_ring_transport::{
    Endpoint, Local, RingStream,
    local::{Binding, Packet, key, same_peer},
};
use std::{
    fs::File,
    io,
    os::{
        fd::{AsFd, OwnedFd},
        unix::net::UnixStream,
    },
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

type FileId = (u64, u64);
fn socket_key(stream: &UnixStream) -> io::Result<FileId> {
    let stat = rustix::fs::fstat(stream)?;
    Ok((stat.st_dev, stat.st_ino))
}
struct Charge {
    serial: u64,
    grant: u64,
    socket: FileId,
    files: Option<[FileId; 2]>,
}
#[derive(Default)]
struct Table {
    next: u64,
    live: Vec<Charge>,
}
/// One instance per Session, shared by every eligible export. No queue
/// storage or role access is shared. Only admission and disposal lock it.
#[derive(Default, Clone)]
pub struct Pool(Arc<Mutex<Table>>);
struct Permit {
    pool: Pool,
    serial: u64,
}
impl Drop for Permit {
    fn drop(&mut self) {
        self.pool
            .0
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .live
            .retain(|c| c.serial != self.serial);
    }
}
fn invalid() -> io::Error {
    io::ErrorKind::InvalidData.into()
}
impl Pool {
    pub fn reservations(&self) -> usize {
        self.0.lock().unwrap_or_else(|p| p.into_inner()).live.len()
    }
    /// A missing reservation leaves the caller's stream untouched. The
    /// dedicated side is consumed on every path, before any disclosure.
    pub fn prebind(
        &self,
        stream: &UnixStream,
        side: OwnedFd,
        grant: u64,
    ) -> io::Result<Option<Switch>> {
        if grant == 0 {
            return Err(invalid());
        }
        same_peer(stream.as_fd(), side.as_fd())?;
        let socket = socket_key(stream)?;
        let started = Instant::now();
        let mut table = self.0.lock().map_err(|_| invalid())?;
        if table.live.len() >= 32
            || table.live.iter().any(|c| c.socket == socket)
            || table.live.iter().filter(|c| c.grant == grant).count() >= 8
        {
            return Ok(None);
        }
        let serial = table.next.checked_add(1).ok_or_else(invalid)?;
        table.next = serial;
        table.live.push(Charge {
            socket,
            serial,
            grant,
            files: None,
        });
        drop(table);
        Ok(Some(Switch {
            permit: Some(Permit {
                pool: self.clone(),
                serial,
            }),
            socket,
            stream: Some(stream.try_clone()?),
            side: Some(side),
            grant,
            deadline: Some(started + Duration::from_secs(2)),
            state: State::Bound,
        }))
    }
}

enum State {
    Socket,
    Bound,
    Open,
    Offered(Binding, Local, File),
    Sending(Binding, Endpoint, File),
    Ready(Endpoint),
    Draining(Endpoint),
    Confirming,
    Reply,
    Active,
    Closed,
}
pub struct Switch {
    socket: FileId,
    stream: Option<UnixStream>,
    side: Option<OwnedFd>,
    grant: u64,
    deadline: Option<Instant>,
    state: State,
    // Release last, after files and any uninstalled endpoint.
    permit: Option<Permit>,
}
impl Switch {
    pub fn deadline(&self) -> Option<Instant> {
        self.deadline
    }
    pub fn active(&self) -> bool {
        matches!(self.state, State::Active)
    }
    pub fn paused(&self) -> bool {
        matches!(
            self.state,
            State::Draining(_) | State::Reply | State::Closed
        )
    }
    pub fn discoverable(&self) -> bool {
        matches!(self.state, State::Bound) && self.deadline.is_some_and(|d| Instant::now() < d)
    }
    pub fn open(&mut self) -> Result<(), Errno> {
        if !self.discoverable() {
            return Err(Errno(16));
        }
        self.state = State::Open;
        Ok(())
    }
    pub fn poll_source(&self) -> Option<PollFd<'_>> {
        let flags = if matches!(self.state, State::Sending(..)) {
            PollFlags::OUT | PollFlags::IN
        } else {
            PollFlags::IN
        };
        Some(PollFd::new(self.side.as_ref()?, flags))
    }
    fn check(&self) -> io::Result<()> {
        if self.deadline.is_some_and(|d| Instant::now() >= d) {
            return Err(io::ErrorKind::TimedOut.into());
        }
        if let (Some(stream), Some(side)) = (&self.stream, &self.side) {
            same_peer(stream.as_fd(), side.as_fd())?;
        }
        Ok(())
    }
    /// Called on the exact opened discovery fid after the role checked
    /// access. A failed allocation offers no mapping or credential.
    pub fn read(&mut self, offset: u64, count: u32) -> Result<ReadOutcome, Errno> {
        self.check().map_err(|_| Errno::ESTALE)?;
        if offset == 0 && count == 72 && matches!(self.state, State::Open) {
            let mut random = [0; 32];
            if rustix::rand::getrandom(&mut random, rustix::rand::GetRandomFlags::NONBLOCK)
                .map_err(|_| Errno::EAGAIN)?
                != 32
            {
                return Err(Errno::EAGAIN);
            }
            let (local, file) = Local::create().map_err(|_| Errno::EAGAIN)?;
            // One dedicated side and one attempt in each connection lifetime.
            // These three generation domains can advance in lockstep.
            let n = self.permit.as_ref().ok_or(Errno::ESTALE)?.serial;
            let binding = Binding::new([n, self.grant, n, n], random).map_err(|_| Errno::EIO)?;
            let bytes = binding.prepare().to_vec();
            self.state = State::Offered(binding, local, file);
            return Ok(ReadOutcome::Ready(bytes));
        }
        if offset == 1 && count == 1 && matches!(self.state, State::Ready(_)) {
            let State::Ready(ep) = std::mem::replace(&mut self.state, State::Closed) else {
                unreachable!()
            };
            self.state = State::Draining(ep);
            return Ok(ReadOutcome::Ready(vec![b'R']));
        }
        self.state = State::Closed;
        Err(Errno::EINVAL)
    }
    /// Return true only for a clean pre-offer decline. Drop the switch
    /// immediately in that case. The core checks the confirming clunk fid.
    pub fn release(&mut self) -> bool {
        match self.state {
            State::Open | State::Offered(..) => {
                // A datagram can be queued even if the socket clunk was
                // dispatched first. Never treat that case as a decline.
                if self.check().is_ok()
                    && self
                        .poll_source()
                        .is_some_and(|fd| poll(&mut [fd], Some(&Timespec::default())) == Ok(0))
                {
                    return true;
                }
                self.state = State::Closed;
                false
            }
            State::Confirming => {
                self.state = State::Reply;
                false
            }
            _ => {
                self.state = State::Closed;
                false
            }
        }
    }
    fn claim_files(&self, local: &File, peer: &File) -> io::Result<()> {
        let ids = [key(local)?, key(peer)?];
        let permit = self.permit.as_ref().ok_or_else(invalid)?;
        let mut table = permit.pool.0.lock().map_err(|_| invalid())?;
        if table
            .live
            .iter()
            .filter_map(|c| c.files)
            .flatten()
            .any(|id| ids.contains(&id))
        {
            return Err(invalid());
        }
        table
            .live
            .iter_mut()
            .find(|c| c.serial == permit.serial)
            .ok_or_else(invalid)?
            .files = Some(ids);
        Ok(())
    }
    /// Call after a bounded role visit, on side readiness and at deadline.
    /// The owner must drop this connection on any error. Never resume the
    /// stream after a possibly successful descriptor transfer.
    fn progress(&mut self, drained: bool) -> io::Result<Option<RingStream>> {
        if matches!(self.state, State::Active | State::Socket) {
            return Ok(None);
        }
        let side = self.side.as_ref().ok_or_else(invalid)?;
        let mut fds = [self.poll_source().ok_or_else(invalid)?];
        poll(&mut fds, Some(&Timespec::default()))?;
        let flags = fds[0].revents();
        // A legacy peer makes no attempt. Retire only the unused offer,
        // so enabling discovery cannot impose a lifetime on its stream.
        if matches!(self.state, State::Bound)
            && (!self.discoverable() || flags.contains(PollFlags::HUP))
        {
            self.state = State::Socket;
            self.stream = None;
            self.side = None;
            self.deadline = None;
            self.permit = None;
            return Ok(None);
        }
        self.check()?;
        // The peer can consume Rclunk and close its dedicated channel
        // before our next visit. Reject any queued second datagram.
        if matches!(self.state, State::Reply) && drained {
            let mut byte = [0u8; 1];
            if flags.contains(PollFlags::IN) {
                let (_, n) = rustix::net::recv(
                    side,
                    &mut byte[..],
                    rustix::net::RecvFlags::DONTWAIT | rustix::net::RecvFlags::PEEK,
                )?;
                if n != 0 || !flags.contains(PollFlags::HUP) {
                    return Err(invalid());
                }
            }
            self.deadline = None;
            self.side = None;
            self.state = State::Active;
            return Ok(None);
        }
        if flags.intersects(PollFlags::HUP | PollFlags::ERR | PollFlags::NVAL)
            || (flags.contains(PollFlags::IN) && !matches!(self.state, State::Offered(..)))
        {
            return Err(invalid());
        }
        if let State::Offered(binding, _, file) = &self.state
            && flags.contains(PollFlags::IN)
        {
            let peer = binding.receive(side.as_fd(), Packet::Offer, file)?;
            self.claim_files(file, &peer)?;
            let State::Offered(id, local, file) = std::mem::replace(&mut self.state, State::Closed)
            else {
                unreachable!()
            };
            self.state = State::Sending(id, local.connect(&peer)?, file);
        }
        if let State::Sending(id, _, file) = &self.state {
            self.check()?;
            match id.send(side.as_fd(), Packet::Ready, file) {
                Ok(()) => {}
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => return Ok(None),
                Err(e) => return Err(e),
            }
            let State::Sending(_, ep, _) = std::mem::replace(&mut self.state, State::Closed) else {
                unreachable!()
            };
            self.state = State::Ready(ep);
        }
        match self.state {
            State::Draining(_) if drained => {
                let State::Draining(ep) = std::mem::replace(&mut self.state, State::Confirming)
                else {
                    unreachable!()
                };
                let socket = self.stream.take().ok_or_else(invalid)?;
                return RingStream::local(ep, socket).map(Some);
            }
            State::Closed => return Err(invalid()),
            _ => {}
        }
        Ok(None)
    }
}

/// The role owner supplies one switch for one admitted connection.
pub trait TransportOwner: Export {
    fn authorized_switch(&mut self) -> io::Result<Option<&mut Switch>>;
}

pub fn progress<E: TransportOwner>(server: &mut Server<E>, id: ConnectionId) -> io::Result<()> {
    let Some(switch) = server.export_mut().authorized_switch()? else {
        return Ok(());
    };
    if matches!(switch.state, State::Active | State::Socket) {
        return Ok(());
    }
    let expected = switch.stream.as_ref().map(|_| switch.socket);
    let draining = matches!(switch.state, State::Draining(_) | State::Reply);
    if let Some(expected) = expected
        && socket_key(server.barrier_socket(id)?)? != expected
    {
        return Err(invalid());
    }
    let drained = if draining {
        server.barrier_output_drained(id)?
    } else {
        false
    };
    if let Some(switch) = server.export_mut().authorized_switch()?
        && let Some(stream) = switch.progress(drained)?
    {
        server.install_ring_after_barrier(id, stream)?;
    }
    Ok(())
}
