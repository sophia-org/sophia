use super::{Endpoint, SLOT_BYTES};
use std::io::{self, Read, Write};
use std::os::fd::{AsFd, BorrowedFd};
use std::os::unix::net::UnixStream;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Notification {
    EveryBatch,
    WaitingPeer,
}

/// Nonblocking stream of private protocol bytes over two shared queues.
/// The socket carries only doorbells; HUP also identifies the peer's exit.
pub struct RingStream {
    #[cfg(feature = "diagnostics")]
    census: super::census::Census,
    endpoint: Endpoint,
    bell: UnixStream,
    mode: Notification,
    ready: std::os::fd::OwnedFd,
    fragment: Box<[u8; SLOT_BYTES]>,
    remaining: std::ops::Range<usize>,
}

impl RingStream {
    pub fn new(endpoint: Endpoint, bell: UnixStream, mode: Notification) -> io::Result<Self> {
        bell.set_nonblocking(true)?;
        Ok(Self {
            #[cfg(feature = "diagnostics")]
            census: Default::default(),
            endpoint,
            bell,
            mode,
            ready: rustix::event::eventfd(
                1,
                rustix::event::EventfdFlags::CLOEXEC | rustix::event::EventfdFlags::NONBLOCK,
            )?,
            fragment: Box::new([0; SLOT_BYTES]),
            remaining: 0..0,
        })
    }

    /// When true, service the connection immediately. Otherwise the reactor
    /// can wait for IN/HUP on as_fd(), even when waiting for outbound credit.
    pub fn prepare_wait(&self, read: bool, write: bool) -> io::Result<bool> {
        Ok(self.endpoint.arm(read, write)? || (read && !self.remaining.is_empty()))
    }

    /// A level-triggered fd for an existing reactor: when work is already
    /// available, a permanently readable local eventfd avoids a self-wakeup.
    pub fn poll_source(&self, read: bool, write: bool) -> BorrowedFd<'_> {
        match self.prepare_wait(read, write) {
            Ok(false) => self.bell.as_fd(),
            Ok(true) | Err(_) => self.ready.as_fd(),
        }
    }

    /// Consume a real socket readiness observation. Work already in the
    /// shared queue can be serviced without a read syscall.
    pub fn consume_notification(&self) -> io::Result<()> {
        let mut hints = [0; 256];
        match (&self.bell).read(&mut hints) {
            Ok(0) if self.remaining.is_empty() && self.endpoint.occupied(false)? == 0 => {
                Err(io::ErrorKind::UnexpectedEof.into())
            }
            Ok(_) => {
                #[cfg(feature = "diagnostics")]
                self.census.hints.set(self.census.hints.get() + 1);
                Ok(())
            }
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                ) =>
            {
                Ok(())
            }
            Err(e) => Err(e),
        }
    }

    pub fn begin_service(&self) {
        self.endpoint.disarm();
    }

    fn notify(&mut self, waiting: bool) -> io::Result<()> {
        if !waiting && self.mode == Notification::WaitingPeer {
            return Ok(());
        }
        loop {
            match self.bell.write(b"w") {
                Ok(1) => {
                    #[cfg(feature = "diagnostics")]
                    {
                        self.census.bells += 1;
                    }
                    return Ok(());
                }
                Ok(_) => return Err(io::ErrorKind::WriteZero.into()),
                // The peer already has readable notification bytes.
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => return Ok(()),
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(e),
            }
        }
    }
}

impl AsFd for RingStream {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.bell.as_fd()
    }
}

impl Write for RingStream {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let mut written = 0;
        let mut waiting = false;
        for slot in bytes.chunks(SLOT_BYTES).take(super::SLOTS) {
            #[cfg(feature = "diagnostics")]
            {
                let used = self.endpoint.occupied(true)?;
                self.census.full += u64::from(used == super::SLOTS);
                self.census.peak = self.census.peak.max((used + 1).min(super::SLOTS));
            }
            match self.endpoint.push(slot) {
                Ok(wake) => {
                    waiting |= wake;
                    written += slot.len();
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock && written != 0 => break,
                Err(e) => return Err(e),
            }
        }
        if written != 0 {
            self.notify(waiting)?;
        }
        #[cfg(feature = "diagnostics")]
        {
            self.census.send.consume(&bytes[..written]);
            self.census.batches += u64::from(written != 0);
        }
        Ok(written)
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Read for RingStream {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        let mut count = 0;
        let mut popped = 0;
        let mut waiting = false;
        while count < bytes.len() {
            if self.remaining.is_empty() {
                if popped == super::SLOTS {
                    break;
                }
                match self.endpoint.pop(&mut self.fragment) {
                    Ok((n, wake)) => {
                        self.remaining = 0..n;
                        waiting |= wake;
                        popped += 1;
                    }
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock && count != 0 => break,
                    Err(e) => return Err(e),
                }
            }
            let used = (bytes.len() - count).min(self.remaining.len());
            let start = self.remaining.start;
            bytes[count..count + used].copy_from_slice(&self.fragment[start..start + used]);
            self.remaining.start += used;
            count += used;
        }
        if popped != 0 {
            self.notify(waiting)?;
        }
        #[cfg(feature = "diagnostics")]
        self.census.recv.consume(&bytes[..count]);
        Ok(count)
    }
}
