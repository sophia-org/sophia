//! A single-threaded driver for connections over Unix stream sockets.
//!
//! It owns no authority. A caller that admits peers itself -- Session, with
//! its protected endpoint -- hands over each admitted socket through
//! [`Server::adopt`]; a test harness may instead give it a listener. Either
//! way the export decides what each attach may reach.
//!
//! An export whose data changes outside a request (an event arriving for a
//! waiting read) calls [`Wake::wake`], and every waiting read is retried.
//! [`Wake::stop`] ends [`Server::run`] and closes every connection.
//!
//! An owner that also waits on other sources takes [`Server::poll_fds`] into
//! its own wait, then calls [`Server::turn`] with a zero timeout.

use std::io::{self, Read, Write};
use std::os::fd::{AsFd, AsRawFd, BorrowedFd, OwnedFd, RawFd};
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use rustix::event::{PollFd, PollFlags, Timespec, poll};
#[cfg(not(target_os = "macos"))]
use rustix::pipe::{PipeFlags, pipe_with};

use crate::connection::{Connection, ConnectionId, InPlaceTarget};
use crate::export::{Export, PeerCredentials};
use crate::records::Limits;

#[cfg(target_os = "macos")]
#[path = "darwin.rs"]
mod darwin;

/// Wakes a running [`Server`] from any thread.
#[derive(Clone)]
pub struct Wake {
    inner: Arc<WakeInner>,
}

struct WakeInner {
    writer: OwnedFd,
    stop: AtomicBool,
    #[cfg(test)]
    interrupts: AtomicU64,
}

impl Wake {
    /// Retry every waiting read.
    pub fn wake(&self) {
        // A full pipe already holds a wakeup; nothing is lost by dropping this.
        // Only a signal landing mid-write is retried.
        while self.write_wakeup() == Err(rustix::io::Errno::INTR) {}
    }

    fn write_wakeup(&self) -> rustix::io::Result<usize> {
        #[cfg(test)]
        if self
            .inner
            .interrupts
            .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1))
            .is_ok()
        {
            return Err(rustix::io::Errno::INTR);
        }
        rustix::io::write(&self.inner.writer, &[1])
    }

    /// End [`Server::run`], closing every connection.
    pub fn stop(&self) {
        self.inner.stop.store(true, Ordering::SeqCst);
        self.wake();
    }
}

/// A socket the server could not take: it already serves its connection
/// limit, or the socket could not be prepared.
pub struct Refused {
    pub stream: UnixStream,
    pub error: io::Error,
}

struct Slot<E: Export> {
    stream: UnixStream,
    #[cfg(all(
        feature = "panel-control-ring",
        target_os = "linux",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    ring: Option<sophia_ring_transport::RingStream>,
    connection: Connection<E>,
    ended: bool,
}

static NEXT_SERVER: AtomicU64 = AtomicU64::new(1);

/// One subscription to an admitted socket. It grants no authority and cannot
/// be reused after a service turn, flush or connection change.
#[derive(Eq, PartialEq)]
pub struct Subscription {
    server: u64,
    generation: u64,
    connection: ConnectionId,
    descriptors: [i32; 2],
    interests: [PollFlags; 2],
}

/// Readiness returned by an owner's actual wait, consumed by one input turn.
pub struct Observation {
    subscription: Subscription,
    flags: [PollFlags; 2],
}

impl Observation {
    /// Readiness is only a scheduling hint, never permission to use an export.
    pub fn is_ready(&self) -> bool {
        self.flags.iter().any(|flags| !flags.is_empty())
    }
}

impl Subscription {
    /// Reject a different descriptor set. Call only after a successful poll of
    /// the unmodified subscription; an empty result is still an observation.
    pub fn observe(self, fds: &[PollFd<'_>]) -> Option<Observation> {
        if fds.len() != 2
            || fds
                .iter()
                .enumerate()
                .any(|(i, fd)| fd.as_fd().as_raw_fd() != self.descriptors[i])
        {
            return None;
        }
        Some(Observation {
            flags: [fds[0].revents(), fds[1].revents()],
            subscription: self,
        })
    }
}

#[cfg(target_os = "linux")]
fn peer_credentials(stream: &UnixStream) -> Option<PeerCredentials> {
    let credentials = rustix::net::sockopt::socket_peercred(stream).ok()?;
    Some(PeerCredentials {
        pid: rustix::process::Pid::as_raw(Some(credentials.pid)),
        uid: credentials.uid.as_raw(),
        gid: credentials.gid.as_raw(),
    })
}

#[cfg(any(target_os = "freebsd", target_os = "macos"))]
fn peer_credentials(stream: &UnixStream) -> Option<PeerCredentials> {
    let (pid, uid, gid) = sophia_linux_peer::socket_peer_credentials(stream.as_fd()).ok()?;
    Some(PeerCredentials { pid, uid, gid })
}

pub struct Server<E: Export> {
    limits: Limits,
    listener: Option<UnixListener>,
    slots: Vec<Slot<E>>,
    // Drop every mapped endpoint before the export releases its admission
    // charge, including when a caller drops the server on an I/O error.
    export: E,
    reader: OwnedFd,
    wake: Wake,
    next_id: u64,
    /// Shared by sequential connection reads, bounded by their input limits.
    read_buffer: Vec<u8>,
    identity: u64,
    generation: Option<u64>,
    #[cfg(test)]
    polls: std::cell::Cell<u64>,
    /// Pending polls to report as interrupted instead of calling `poll`.
    #[cfg(test)]
    interrupts: std::cell::Cell<u64>,
}

impl<E: Export> Server<E> {
    pub fn new(export: E, limits: Limits) -> io::Result<Self> {
        let identity = NEXT_SERVER
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
            .map_err(|_| io::Error::other("server identity exhausted"))?;
        #[cfg(not(target_os = "macos"))]
        let (reader, writer) = pipe_with(PipeFlags::CLOEXEC | PipeFlags::NONBLOCK)?;
        #[cfg(target_os = "macos")]
        let (reader, writer) = darwin::wake_pair()?;
        Ok(Self {
            export,
            limits,
            listener: None,
            slots: Vec::new(),
            reader,
            wake: Wake {
                inner: Arc::new(WakeInner {
                    writer,
                    stop: AtomicBool::new(false),
                    #[cfg(test)]
                    interrupts: AtomicU64::new(0),
                }),
            },
            next_id: 1,
            read_buffer: Vec::new(),
            identity,
            generation: Some(0),
            #[cfg(test)]
            polls: std::cell::Cell::new(0),
            #[cfg(test)]
            interrupts: std::cell::Cell::new(0),
        })
    }

    pub fn wake(&self) -> Wake {
        self.wake.clone()
    }

    pub fn export(&self) -> &E {
        &self.export
    }

    pub fn export_mut(&mut self) -> &mut E {
        &mut self.export
    }

    pub fn connection_count(&self) -> usize {
        self.slots.len()
    }

    /// Buffered wire work, including incomplete input and unwritten replies.
    /// Semantic waiting reads are excluded. A role owner may use this to bound
    /// a continuously blocked wire interval without treating it as execution.
    pub fn has_pending_wire_io(&self) -> bool {
        self.slots.iter().any(|slot| {
            slot.connection.has_pending_wire_input() || !slot.connection.output().is_empty()
        })
    }

    /// Accept connections from a listener, up to the connection limit. For
    /// harnesses; an owner with its own admission uses [`Self::adopt`].
    pub fn listen(&mut self, listener: UnixListener) -> io::Result<()> {
        self.invalidate();
        listener.set_nonblocking(true)?;
        self.listener = Some(listener);
        Ok(())
    }

    /// Serve a socket a caller has already accepted and admitted.
    pub fn adopt(&mut self, stream: UnixStream) -> Result<ConnectionId, Refused> {
        self.invalidate();
        if self.slots.len() >= self.limits.max_connections() {
            return Err(Refused {
                stream,
                error: io::Error::other("connection limit reached"),
            });
        }
        if let Err(error) = stream.set_nonblocking(true) {
            return Err(Refused { stream, error });
        }
        let peer = peer_credentials(&stream);
        let id = ConnectionId(self.next_id);
        self.next_id += 1;
        self.slots.push(Slot {
            stream,
            #[cfg(all(
                feature = "panel-control-ring",
                target_os = "linux",
                target_pointer_width = "64",
                target_has_atomic = "64"
            ))]
            ring: None,
            connection: Connection::new(id, peer, self.limits),
            ended: false,
        });
        Ok(id)
    }

    /// Only the role owner can begin this sideband exchange on its admitted connection.
    #[cfg(all(
        feature = "panel-control-ring",
        target_os = "linux",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    pub fn barrier_socket(&self, id: ConnectionId) -> io::Result<&UnixStream> {
        self.slots
            .iter()
            .find(|slot| slot.connection.id() == id && slot.ring.is_none())
            .map(|slot| &slot.stream)
            .ok_or(io::ErrorKind::NotConnected.into())
    }

    #[cfg(all(
        feature = "panel-control-ring",
        target_os = "linux",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    pub fn barrier_output_drained(&self, id: ConnectionId) -> io::Result<bool> {
        let slot = self
            .slots
            .iter()
            .find(|s| s.connection.id() == id)
            .ok_or(io::ErrorKind::NotConnected)?;
        if slot.connection.has_pending_wire_input() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(slot.connection.output().is_empty())
    }

    /// The authenticated caller owns cutover: it must have stopped socket
    /// writes at a request boundary and acknowledged the final socket reply.
    /// Waiting reads and fids stay in this same Connection.
    #[cfg(all(
        feature = "panel-control-ring",
        target_os = "linux",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    pub fn install_ring_after_barrier(
        &mut self,
        id: ConnectionId,
        ring: sophia_ring_transport::RingStream,
    ) -> io::Result<()> {
        let slot = self
            .slots
            .iter_mut()
            .find(|slot| slot.connection.id() == id)
            .ok_or(io::ErrorKind::NotConnected)?;
        if !slot.connection.awaits_confirmation() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        if slot.ring.is_some() || slot.connection.has_pending_wire_input() {
            return Err(io::ErrorKind::WouldBlock.into());
        }
        if !slot.connection.output().is_empty() {
            return Err(io::ErrorKind::WouldBlock.into());
        }
        slot.ring = Some(ring);
        self.invalidate();
        Ok(())
    }

    /// Drop one failed admission without stopping the owner or its other peers.
    pub fn retire_connection(&mut self, id: ConnectionId) {
        self.invalidate();
        if let Some(index) = self.slots.iter().position(|s| s.connection.id() == id) {
            self.slots.remove(index).connection.close(&mut self.export);
        }
    }

    /// Serve until [`Wake::stop`].
    pub fn run(&mut self) -> io::Result<()> {
        while self.turn(None)? {}
        Ok(())
    }

    /// One wait for readiness and the work it allows. `false` once stopped,
    /// with every connection closed.
    pub fn turn(&mut self, timeout: Option<Duration>) -> io::Result<bool> {
        self.invalidate();
        let readiness = self.wait(timeout)?;
        self.serve(readiness)
    }

    /// One nonblocking visit for a sole mapped connection whose owner waits
    /// externally. Retry pending reads and drain the bell even when the queue
    /// is already readable. A second poll could select the local eventfd
    /// instead and leave the original notification for another visit.
    #[cfg(all(
        feature = "panel-control-ring",
        target_os = "linux",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    pub fn visit_ring(&mut self, id: ConnectionId) -> io::Result<bool> {
        let [slot] = self.slots.as_slice() else {
            return Err(io::ErrorKind::InvalidInput.into());
        };
        if self.listener.is_some() || slot.connection.id() != id {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let ring = slot.ring.as_ref().ok_or(io::ErrorKind::NotConnected)?;
        let bell = ring.as_fd().as_raw_fd();
        self.invalidate();
        self.serve(Readiness {
            wake: PollFlags::IN,
            listener: PollFlags::empty(),
            slots: SlotReadiness::Single([(bell, PollFlags::IN)]),
        })
    }

    /// Use the owner's wait when it still describes this exact service state.
    /// All other cases retain the ordinary nonblocking poll.
    pub fn turn_observed(&mut self, observation: Observation) -> io::Result<bool> {
        let valid = self.observation_is_current(&observation);
        if !valid {
            return self.turn(Some(Duration::ZERO));
        }
        self.invalidate();
        self.serve(Readiness {
            wake: observation.flags[0],
            listener: PollFlags::empty(),
            slots: SlotReadiness::Single([(
                observation.subscription.descriptors[1],
                observation.flags[1],
            )]),
        })
    }

    /// Allows an owner to skip a validated idle observation. Late arrivals
    /// remain level-ready for the next wait; consume observations only once.
    pub fn observation_is_current(&self, observation: &Observation) -> bool {
        let current = self.subscription_with(|slot| {
            // An arrival can switch poll_source to the local ready eventfd.
            // Keep the socket the owner actually polled, so service drains it.
            #[cfg(all(
                feature = "panel-control-ring",
                target_os = "linux",
                target_pointer_width = "64",
                target_has_atomic = "64"
            ))]
            if let Some(ring) = &slot.ring
                && observation.flags[1].intersects(PollFlags::IN | PollFlags::HUP | PollFlags::ERR)
                && ring.as_fd().as_raw_fd() == observation.subscription.descriptors[1]
            {
                return ring.as_fd().as_raw_fd();
            }
            Self::slot_poll_fd(slot).as_fd().as_raw_fd()
        });
        current.as_ref() == Some(&observation.subscription)
    }

    fn invalidate(&mut self) {
        self.generation = self.generation.and_then(|n| n.checked_add(1));
    }

    fn serve(&mut self, readiness: Readiness) -> io::Result<bool> {
        if readiness.wake.contains(PollFlags::IN) && !self.service_wake()? {
            return Ok(false);
        }
        if readiness.listener.contains(PollFlags::IN) {
            self.accept()?;
        }
        for (slot, &(_descriptor, flags)) in self.slots.iter_mut().zip(readiness.slots.as_slice()) {
            if flags.intersects(PollFlags::IN | PollFlags::HUP | PollFlags::ERR) {
                #[cfg(all(
                    feature = "panel-control-ring",
                    target_os = "linux",
                    target_pointer_width = "64",
                    target_has_atomic = "64"
                ))]
                if let Some(ring) = &slot.ring {
                    let interests = Self::slot_interests(slot);
                    let immediate = ring.prepare_wait(
                        interests.contains(PollFlags::IN),
                        interests.contains(PollFlags::OUT),
                    );
                    if immediate.is_err()
                        || ((_descriptor == ring.as_fd().as_raw_fd()
                            || matches!(immediate, Ok(false)))
                            && ring.consume_notification().is_err())
                    {
                        slot.ended = true;
                        continue;
                    }
                    ring.begin_service();
                }
                Self::read(&mut self.export, slot, &mut self.read_buffer);
            }
        }
        self.write_ready();
        Ok(true)
    }

    /// Flush a local export change without accepting or reading new requests.
    /// Readable sockets stay level-ready for the owner's next input pass.
    pub fn flush(&mut self) -> io::Result<bool> {
        self.invalidate();
        if !self.service_wake()? {
            return Ok(false);
        }
        self.write_ready();
        Ok(true)
    }

    fn service_wake(&mut self) -> io::Result<bool> {
        self.drain_wake()?;
        if self.wake.inner.stop.load(Ordering::SeqCst) {
            for slot in &mut self.slots {
                slot.connection.close(&mut self.export);
            }
            self.slots.clear();
            return Ok(false);
        }
        for slot in &mut self.slots {
            if slot.connection.retry_waiting(&mut self.export).is_err() {
                slot.ended = true;
            }
        }
        Ok(true)
    }

    fn write_ready(&mut self) {
        for slot in &mut self.slots {
            Self::write(&mut self.export, slot);
        }
        let export = &mut self.export;
        self.slots.retain_mut(|slot| {
            if slot.ended {
                slot.connection.close(export);
            }
            !slot.ended
        });
    }

    /// The descriptors and interest [`Self::turn`] waits on, for an owner
    /// that waits on this server beside its own sources. This only borrows:
    /// the owner's next turn consumes whatever readiness it reports.
    pub fn poll_fds(&self) -> Vec<PollFd<'_>> {
        self.poll_set()
    }

    /// Only the single admitted-socket case supports a readiness handoff.
    pub fn subscription(&self) -> Option<Subscription> {
        self.subscription_with(|slot| Self::slot_poll_fd(slot).as_fd().as_raw_fd())
    }

    fn subscription_with(
        &self,
        descriptor: impl FnOnce(&Slot<E>) -> RawFd,
    ) -> Option<Subscription> {
        let [slot] = self.slots.as_slice() else {
            return None;
        };
        if self.listener.is_some() {
            return None;
        }
        Some(Subscription {
            server: self.identity,
            generation: self.generation?,
            connection: slot.connection.id(),
            descriptors: [self.reader.as_raw_fd(), descriptor(slot)],
            interests: [PollFlags::IN, Self::slot_interests(slot)],
        })
    }

    /// Sample the admitted socket and a caller-owned descriptor together.
    /// None leaves service to the caller when the descriptor needs attention
    /// or the server cannot hand off an exact single-socket observation.
    pub fn observe_if_quiet(&self, guard: BorrowedFd<'_>) -> io::Result<Option<Observation>> {
        let Some(subscription) = self.subscription() else {
            return Ok(None);
        };
        let mut fds = [
            PollFd::new(&self.reader, PollFlags::IN),
            Self::slot_poll_fd(&self.slots[0]),
            PollFd::from_borrowed_fd(guard, PollFlags::IN),
        ];
        match poll(&mut fds, Some(&Timespec::default())) {
            Ok(_) if fds[2].revents().is_empty() => Ok(subscription.observe(&fds[..2])),
            Ok(_) | Err(rustix::io::Errno::INTR) => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    /// Visit the same borrowed interests without allocating an intermediate list.
    /// The wake reader is always visited first, exactly once; owners that
    /// label descriptors and [`Subscription`] rely on that position.
    pub fn visit_poll_fds<'a>(&'a self, mut visit: impl FnMut(PollFd<'a>)) {
        let listening = self.slots.len() < self.limits.max_connections();
        visit(PollFd::new(&self.reader, PollFlags::IN));
        if let Some(listener) = self.listener.as_ref().filter(|_| listening) {
            visit(PollFd::new(listener, PollFlags::IN));
        }
        for slot in &self.slots {
            visit(Self::slot_poll_fd(slot));
        }
    }

    /// The same input-room, output and listener-capacity policy as a turn.
    fn poll_set(&self) -> Vec<PollFd<'_>> {
        let mut fds = Vec::with_capacity(self.slots.len() + 2);
        self.visit_poll_fds(|fd| fds.push(fd));
        fds
    }

    fn slot_poll_fd(slot: &Slot<E>) -> PollFd<'_> {
        #[cfg(all(
            feature = "panel-control-ring",
            target_os = "linux",
            target_pointer_width = "64",
            target_has_atomic = "64"
        ))]
        if let Some(ring) = &slot.ring {
            let interests = Self::slot_interests(slot);
            return PollFd::from_borrowed_fd(
                ring.poll_source(
                    interests.contains(PollFlags::IN),
                    interests.contains(PollFlags::OUT),
                ),
                PollFlags::IN,
            );
        }
        PollFd::new(&slot.stream, Self::slot_interests(slot))
    }

    fn slot_interests(slot: &Slot<E>) -> PollFlags {
        let mut flags = PollFlags::empty();
        if slot.connection.input_room() > 0 {
            flags |= PollFlags::IN;
        }
        if !slot.connection.output().is_empty() {
            flags |= PollFlags::OUT;
        }
        flags
    }

    fn wait(&self, timeout: Option<Duration>) -> io::Result<Readiness> {
        #[cfg(test)]
        self.polls.set(self.polls.get() + 1);
        let timeout = timeout
            .map(Timespec::try_from)
            .transpose()
            .map_err(|_| io::Error::other("timeout out of range"))?;
        // Admitted role exports normally own one socket and no listener. Keep
        // their repeated empty polls off the heap, with the same interest rules.
        if self.listener.is_none()
            && let [slot] = self.slots.as_slice()
        {
            let mut fds = [
                PollFd::new(&self.reader, PollFlags::IN),
                Self::slot_poll_fd(slot),
            ];
            self.poll_once(&mut fds, timeout.as_ref())?;
            return Ok(Readiness {
                wake: fds[0].revents(),
                listener: PollFlags::empty(),
                slots: SlotReadiness::Single([slot_observation(&fds[1])]),
            });
        }
        let mut fds = self.poll_set();
        let offset = fds.len() - self.slots.len();
        self.poll_once(&mut fds, timeout.as_ref())?;
        Ok(Readiness {
            wake: fds[0].revents(),
            listener: if offset == 2 {
                fds[1].revents()
            } else {
                PollFlags::empty()
            },
            slots: SlotReadiness::Many(fds[offset..].iter().map(slot_observation).collect()),
        })
    }

    /// A poll cut short by a signal found nothing ready: it returns at once
    /// with every revents cleared, and the caller's next wait catches up.
    fn poll_once(&self, fds: &mut [PollFd<'_>], timeout: Option<&Timespec>) -> io::Result<()> {
        #[cfg(test)]
        let result = if self.interrupts.get() > 0 {
            self.interrupts.set(self.interrupts.get() - 1);
            Err(rustix::io::Errno::INTR)
        } else {
            poll(fds, timeout)
        };
        #[cfg(not(test))]
        let result = poll(fds, timeout);
        match result {
            Ok(_) => Ok(()),
            Err(rustix::io::Errno::INTR) => {
                fds.iter_mut().for_each(PollFd::clear_revents);
                Ok(())
            }
            Err(error) => Err(error.into()),
        }
    }

    fn drain_wake(&self) -> io::Result<()> {
        let mut buffer = [0; 64];
        loop {
            match rustix::io::read(&self.reader, &mut buffer) {
                // A later publication remains readable for the next wait.
                Ok(n) if n < buffer.len() => return Ok(()),
                Err(rustix::io::Errno::AGAIN) => return Ok(()),
                Ok(_) | Err(rustix::io::Errno::INTR) => {}
                Err(error) => return Err(error.into()),
            }
        }
    }

    fn accept(&mut self) -> io::Result<()> {
        while self.slots.len() < self.limits.max_connections() {
            let Some(listener) = &self.listener else {
                return Ok(());
            };
            match listener.accept() {
                // A socket that cannot be prepared is dropped, closing it.
                Ok((stream, _)) => drop(self.adopt(stream)),
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => return Ok(()),
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(error) => return Err(error),
            }
        }
        Ok(())
    }

    /// Reads up to one message's worth for the connection. A read that
    /// fills what it asked for is followed by another, so the header and the
    /// data of a write received in place, read apart, arrive in one turn.
    fn read(export: &mut E, slot: &mut Slot<E>, buffer: &mut Vec<u8>) {
        let budget = slot.connection.read_budget();
        let mut taken = 0;
        while !slot.ended && taken < budget {
            match Self::read_once(export, slot, buffer, budget - taken) {
                Some((count, asked)) => {
                    taken += count;
                    if count < asked {
                        break;
                    }
                }
                None => break,
            }
        }
    }

    /// One read of at most `limit` bytes: how many it took and how many it
    /// asked for, or `None` when it took none.
    fn read_once(
        export: &mut E,
        slot: &mut Slot<E>,
        buffer: &mut Vec<u8>,
        limit: usize,
    ) -> Option<(usize, usize)> {
        // A write received in place reads straight into its destination.
        #[cfg(all(
            feature = "panel-control-ring",
            target_os = "linux",
            target_pointer_width = "64",
            target_has_atomic = "64"
        ))]
        let stream: &mut dyn Read = match &mut slot.ring {
            Some(ring) => ring,
            None => &mut slot.stream,
        };
        #[cfg(not(all(
            feature = "panel-control-ring",
            target_os = "linux",
            target_pointer_width = "64",
            target_has_atomic = "64"
        )))]
        let stream = &mut slot.stream;
        if let Some(target) = slot.connection.in_place_target(export) {
            let (result, asked) = match target {
                InPlaceTarget::Destination(destination) => {
                    let asked = destination.len().min(limit);
                    (stream.read(&mut destination[..asked]), asked)
                }
                InPlaceTarget::Discard(rest) => {
                    let asked = rest.min(limit);
                    if buffer.len() < asked {
                        buffer.resize(asked, 0);
                    }
                    (stream.read(&mut buffer[..asked]), asked)
                }
            };
            return match result {
                Ok(0) => {
                    slot.ended = true;
                    None
                }
                Ok(count) => {
                    if slot.connection.received_in_place(export, count).is_err() {
                        slot.ended = true;
                        return None;
                    }
                    Some((count, asked))
                }
                Err(error)
                    if matches!(
                        error.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                    ) =>
                {
                    None
                }
                Err(_) => {
                    slot.ended = true;
                    None
                }
            };
        }
        let room = slot.connection.input_room().min(limit);
        if room == 0 {
            return None;
        }
        if buffer.len() < room {
            buffer.resize(room, 0);
        }
        match stream.read(&mut buffer[..room]) {
            Ok(0) => {
                slot.ended = true;
                None
            }
            // The buffer is sized to the room, so every byte read is taken.
            Ok(count) => match slot.connection.receive(export, &buffer[..count]) {
                Ok(taken) if taken == count => Some((count, room)),
                Ok(_) | Err(_) => {
                    slot.ended = true;
                    None
                }
            },
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                ) =>
            {
                None
            }
            Err(_) => {
                slot.ended = true;
                None
            }
        }
    }

    /// Writes what the socket takes, then lets held requests and waiting
    /// reads use the room that made.
    fn write(export: &mut E, slot: &mut Slot<E>) {
        while !slot.ended && !slot.connection.output().is_empty() {
            let result = slot.connection.write_output(export, |bytes| {
                #[cfg(all(
                    feature = "panel-control-ring",
                    target_os = "linux",
                    target_pointer_width = "64",
                    target_has_atomic = "64"
                ))]
                if let Some(ring) = &mut slot.ring {
                    return ring.write(bytes);
                }
                slot.stream.write(bytes)
            });
            let Ok(result) = result else {
                slot.ended = true;
                return;
            };
            match result {
                Ok(0) => slot.ended = true,
                Ok(count) => {
                    slot.connection.sent(count);
                    let resumed = slot
                        .connection
                        .resume(export)
                        .and_then(|()| slot.connection.retry_waiting(export));
                    if resumed.is_err() {
                        slot.ended = true;
                    }
                }
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => return,
                Err(_) => slot.ended = true,
            }
        }
    }
}

struct Readiness {
    wake: PollFlags,
    listener: PollFlags,
    slots: SlotReadiness,
}

enum SlotReadiness {
    Single([(RawFd, PollFlags); 1]),
    Many(Vec<(RawFd, PollFlags)>),
}

impl SlotReadiness {
    fn as_slice(&self) -> &[(RawFd, PollFlags)] {
        match self {
            Self::Single(flags) => flags,
            Self::Many(flags) => flags,
        }
    }
}

fn slot_observation(fd: &PollFd<'_>) -> (RawFd, PollFlags) {
    (fd.as_fd().as_raw_fd(), fd.revents())
}

#[cfg(test)]
#[path = "../tests/support/observed_readiness.rs"]
mod observed_tests;
