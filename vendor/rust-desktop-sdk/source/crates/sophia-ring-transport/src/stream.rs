use super::{Endpoint, SLOT_BYTES};
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use std::io::{self, Read, Write};
use std::os::fd::{AsFd, BorrowedFd};
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicU8, Ordering};

// Only the non-image trial has a per-visit cap. Unused private bytes
// already removed from a queue consume no further fragment credit.
const VISIT: u8 = 4;
struct Credit {
    input: AtomicU8,
    output: AtomicU8,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Notification {
    EveryBatch,
    WaitingPeer,
}

/// Nonblocking stream of private protocol bytes over two shared queues.
/// The socket carries only doorbells; HUP also identifies the peer's exit.
pub struct RingStream {
    endpoint: Endpoint,
    bell: UnixStream,
    mode: Notification,
    ready: std::os::fd::OwnedFd,
    fragment: Box<[u8; SLOT_BYTES]>,
    remaining: std::ops::Range<usize>,
    credit: Option<Credit>,
}

impl RingStream {
    pub fn new(endpoint: Endpoint, bell: UnixStream, mode: Notification) -> io::Result<Self> {
        bell.set_nonblocking(true)?;
        Ok(Self {
            endpoint,
            bell,
            mode,
            ready: rustix::event::eventfd(
                1,
                rustix::event::EventfdFlags::CLOEXEC | rustix::event::EventfdFlags::NONBLOCK,
            )?,
            fragment: Box::new([0; SLOT_BYTES]),
            remaining: 0..0,
            credit: None,
        })
    }

    pub fn local(endpoint: Endpoint, bell: UnixStream) -> io::Result<Self> {
        let mut stream = Self::new(endpoint, bell, Notification::WaitingPeer)?;
        stream.credit = Some(Credit {
            input: AtomicU8::new(VISIT),
            output: AtomicU8::new(VISIT),
        });
        Ok(stream)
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
        self.consume_hints(256).map(|_| ())
    }

    pub fn consume_hints(&self, limit: usize) -> io::Result<usize> {
        let mut hints = [0; 256];
        if limit == 0 {
            return Ok(0);
        }
        match (&self.bell).read(&mut hints[..limit.min(256)]) {
            Ok(0) if self.remaining.is_empty() && self.endpoint.occupied(false)? == 0 => {
                Err(io::ErrorKind::UnexpectedEof.into())
            }
            Ok(n) => Ok(n),
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                ) =>
            {
                Ok(0)
            }
            Err(e)
                if e.kind() == io::ErrorKind::ConnectionReset
                    && (!self.remaining.is_empty() || self.endpoint.occupied(false)? != 0) =>
            {
                Ok(0)
            }
            Err(e) => Err(e),
        }
    }

    pub fn begin_service(&self) {
        self.endpoint.disarm();
        if let Some(c) = &self.credit {
            c.input.store(VISIT, Ordering::Relaxed);
            c.output.store(VISIT, Ordering::Relaxed);
        }
    }

    fn notify(&mut self, waiting: bool) -> io::Result<()> {
        if !waiting && self.mode == Notification::WaitingPeer {
            return Ok(());
        }
        loop {
            match self.bell.write(b"w") {
                Ok(1) => return Ok(()),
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
        let bytes = if let Some(c) = &mut self.credit {
            let limit = usize::from(*c.output.get_mut()) * SLOT_BYTES;
            if limit == 0 && !bytes.is_empty() {
                return Err(io::ErrorKind::WouldBlock.into());
            }
            &bytes[..bytes.len().min(limit)]
        } else {
            bytes
        };
        let (written, waiting) = self.endpoint.push_bytes(bytes)?;
        if written != 0 {
            if let Some(c) = &mut self.credit {
                *c.output.get_mut() -= written.div_ceil(SLOT_BYTES) as u8;
            }
            self.notify(waiting)?;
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
                if let Some(c) = &mut self.credit
                    && *c.input.get_mut() == 0
                {
                    if count == 0 {
                        return Err(io::ErrorKind::WouldBlock.into());
                    }
                    break;
                }
                let n = match self.endpoint.next_len() {
                    Ok(n) => n,
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock && count != 0 => break,
                    Err(e) => return Err(e),
                };
                popped += 1;
                if let Some(c) = &mut self.credit {
                    *c.input.get_mut() -= 1;
                }
                if n <= bytes.len() - count {
                    waiting |= self.endpoint.take_slot(&mut bytes[count..count + n]);
                    count += n;
                    continue;
                }
                waiting |= self.endpoint.take_slot(&mut self.fragment[..n]);
                self.remaining = 0..n;
            }
            let used = (bytes.len() - count).min(self.remaining.len());
            let start = self.remaining.start;
            bytes[count..count + used].copy_from_slice(&self.fragment[start..start + used]);
            self.remaining.start += used;
            count += used;
        }
        if popped != 0
            && let Err(error) = self.notify(waiting)
        {
            if !matches!(
                error.kind(),
                io::ErrorKind::BrokenPipe | io::ErrorKind::ConnectionReset
            ) {
                return Err(error);
            }
            // After hangup the peer cannot use credit. Deliver its committed bytes first.
            let mut fd = [PollFd::new(&self.bell, PollFlags::empty())];
            rustix::io::retry_on_intr(|| poll(&mut fd, Some(&Timespec::default())))?;
            if !fd[0].revents().contains(PollFlags::HUP) {
                return Err(error);
            }
        }
        Ok(count)
    }
}
