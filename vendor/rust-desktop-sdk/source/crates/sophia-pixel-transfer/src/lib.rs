//! Private t533 trial. No wire capability or authority is implied.
//!
//! A role owner checks custody, converts its control records to these
//! values and keeps servicing its journal. The sender consumes a connected
//! local stream. It never opens an endpoint or waits for a writable fd.
//! One source per target stays immutable until its exact terminal pair.
//! An unissued offer has no sender deadline. A lost channel releases local
//! storage on drop, without implying any result for pending offers.
//!
//! # Closed peers
//!
//! The caller must keep SIGPIPE ignored while sending, as Rust programs
//! normally do. The sender uses UnixStream::write_vectored and leaves
//! process signal handling alone. A broken write can precede the journal
//! status. On error discard the channel and its sources without replay.
//! Session records the cause independently of the producer's exit.
#![cfg(unix)]
#![deny(missing_docs)]
mod cursor;
use cursor::Cursor;
use std::io;
use std::os::fd::{AsFd, BorrowedFd};
use std::os::unix::net::UnixStream;

/// One tested transport epoch. All three parts are required.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Scope {
    /// Admitted connection.
    pub connection: u64,
    /// Grant on that connection.
    pub grant: u64,
    /// Distinguishes a new data channel in the same grant.
    pub channel: u64,
}

/// One authorized producer target in physical pixels. Rebind rather than
/// mutating these fields while there is outstanding work.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Target {
    /// Owner-supplied identity in this scope.
    pub id: u64,
    /// Identity lifetime.
    pub generation: u64,
    /// Packed BGRA width.
    pub width: u32,
    /// Packed BGRA height.
    pub height: u32,
}
impl Target {
    fn bytes(self) -> Option<usize> {
        if self.id == 0 || self.generation == 0 || self.width == 0 || self.height == 0 {
            return None;
        }
        (self.width as usize)
            .checked_mul(self.height as usize)?
            .checked_mul(4)
    }
}

/// Complete identity handed back by the control owner. Requests can
/// arrive out of offer order between different targets.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Key {
    /// Active grant and channel.
    pub scope: Scope,
    /// Increasing offer number within the scope.
    pub number: u64,
    /// Identifies the exact allocation or window.
    pub target: Target,
    /// Source identity assigned by the role.
    pub resource: u64,
    /// Distinguishes uses of one source.
    pub generation: u64,
}

/// Pixel coordinates relative to the source, with an exclusive far edge.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Area {
    /// Left edge.
    pub x: u32,
    /// Top edge.
    pub y: u32,
    /// Column count.
    pub width: u32,
    /// Row count.
    pub height: u32,
}
impl Area {
    fn valid(self, t: Target) -> bool {
        self.x.checked_add(self.width).is_some_and(|n| n <= t.width)
            && self
                .y
                .checked_add(self.height)
                .is_some_and(|n| n <= t.height)
    }
    fn covers(self, other: Self) -> bool {
        other.width == 0
            || other.height == 0
            || (self.x <= other.x
                && self.y <= other.y
                && self.x + self.width >= other.x + other.width
                && self.y + self.height >= other.y + other.height)
    }
}

/// The only terminal combinations in the supplied trial.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Outcome {
    /// All source bytes consumed. Presentation is separate.
    Accepted,
    /// Cancelled before Session issued a byte request.
    Cancelled,
    /// A transfer failed after dispatch. Retire the channel after settlement.
    Failed(u16),
}

/// Result of one nonblocking service turn.
#[derive(Debug, Eq, PartialEq)]
pub enum Progress {
    /// No data interest. Wait for a journal event.
    Idle,
    /// No progress. Return to the event loop.
    Waiting,
    /// Wrote part of the current transfer.
    More,
    /// All bytes have been written. Source release is still owed.
    Sent(Key),
}

/// Local refusal or terminal error.
#[derive(Debug, Eq, PartialEq)]
pub enum Error {
    /// Invalid local description. No bytes sent.
    Invalid,
    /// Already holding a source for this target.
    Busy,
    /// An inconsistent control record invalidated the channel.
    Protocol,
    /// Stream failed. Never replay a partial transfer.
    Io(io::ErrorKind),
    /// Connection has ended.
    Closed,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Offered,
    Sending,
    Sent,
    Terminal(Outcome),
}
struct Held<S> {
    key: Key,
    damage: Area,
    source: S,
    state: State,
}
struct Lane<S> {
    target: Target,
    held: Option<Held<S>>,
}
/// Owns the socket, the bounded table of sources and one write cursor.
/// The caller must provide a dedicated connected socket with no other users.
/// A source must expose the same immutable bytes for its entire custody.
pub struct Producer<S> {
    scope: Scope,
    socket: Option<UnixStream>,
    lanes: Vec<Lane<S>>,
    last: u64,
    sending: Option<(usize, Cursor)>,
    failed: bool,
}
impl<S: AsRef<[u8]>> Producer<S> {
    /// Enter the supplied epoch. The caller must first check authorization
    /// and account for all targets. The trial bounds the table at 32.
    pub fn new(scope: Scope, targets: &[Target], socket: UnixStream) -> Result<Self, Error> {
        if [scope.connection, scope.grant, scope.channel].contains(&0)
            || !(1..=32).contains(&targets.len())
            || targets.iter().enumerate().any(|(i, t)| {
                t.bytes().is_none() || targets[..i].iter().any(|other| other.id == t.id)
            })
        {
            return Err(Error::Invalid);
        }
        socket
            .set_nonblocking(true)
            .map_err(|e| Error::Io(e.kind()))?;
        let lanes = targets
            .iter()
            .map(|&target| Lane { target, held: None })
            .collect();
        Ok(Self {
            scope,
            socket: Some(socket),
            lanes,
            last: 0,
            sending: None,
            failed: false,
        })
    }
    /// Retain the immutable raster before submitting its metadata over 9P.
    /// A local refusal returns the unchanged source. An ambiguous control
    /// write must end the grant, never cause the offer to be submitted twice.
    pub fn offer(&mut self, key: Key, damage: Area, source: S) -> Result<(), (Error, S)> {
        if self.socket.is_none() || self.failed {
            return Err((Error::Closed, source));
        }
        let Some(lane) = self.lanes.iter_mut().find(|l| l.target == key.target) else {
            return Err((Error::Invalid, source));
        };
        if key.scope != self.scope
            || key.number <= self.last
            || key.resource == 0
            || key.generation == 0
            || Some(source.as_ref().len()) != key.target.bytes()
            || !damage.valid(key.target)
        {
            return Err((Error::Invalid, source));
        }
        if lane.held.is_some() {
            return Err((Error::Busy, source));
        }
        lane.held = Some(Held {
            key,
            damage,
            source,
            state: State::Offered,
        });
        self.last = key.number;
        Ok(())
    }
    fn lookup(&mut self, key: Key) -> Result<usize, Error> {
        if self.socket.is_none() {
            return Err(Error::Closed);
        }
        match self
            .lanes
            .iter()
            .position(|l| l.held.as_ref().is_some_and(|h| h.key == key))
        {
            Some(i) => Ok(i),
            None => self.stop(Error::Protocol),
        }
    }
    /// Check the exact source and requested repair before any write.
    /// A repair may cover more pixels than the damage.
    pub fn request(&mut self, key: Key, area: Area, bytes: u64) -> Result<(), Error> {
        let i = self.lookup(key)?;
        let h = self.lanes[i].held.as_mut().unwrap();
        if self.failed
            || self.sending.is_some()
            || h.state != State::Offered
            || !area.valid(key.target)
            || !area.covers(h.damage)
            || u64::from(area.width) * u64::from(area.height) * 4 != bytes
        {
            return self.stop(Error::Protocol);
        }
        self.sending = Some((i, Cursor::new(key, area, bytes)));
        h.state = State::Sending;
        Ok(())
    }
    /// Register writable interest only for an issued, unfinished request.
    pub fn writable(&self) -> Option<BorrowedFd<'_>> {
        self.sending.as_ref()?;
        Some(self.socket.as_ref()?.as_fd())
    }
    /// Attempt at most one vectored write. Return to the owner even if
    /// the socket remains writable.
    pub fn turn(&mut self) -> Result<Progress, Error> {
        let Some(stream) = &mut self.socket else {
            return Err(Error::Closed);
        };
        let Some((i, cursor)) = &mut self.sending else {
            return Ok(Progress::Idle);
        };
        let held = self.lanes[*i].held.as_mut().unwrap();
        let image = held.source.as_ref();
        if Some(image.len()) != held.key.target.bytes() {
            return self.stop(Error::Protocol);
        }
        match cursor.step(image, stream) {
            Ok(Progress::Sent(key)) => {
                held.state = State::Sent;
                self.sending = None;
                Ok(Progress::Sent(key))
            }
            Ok(step) => Ok(step),
            Err(e) => self.stop(Error::Io(e.kind())),
        }
    }
    /// Record the terminal status. This does not release a source.
    pub fn status(&mut self, key: Key, outcome: Outcome, admitted_bytes: u64) -> Result<(), Error> {
        let i = self.lookup(key)?;
        let h = self.lanes[i].held.as_mut().unwrap();
        match outcome {
            Outcome::Accepted
                if h.state == State::Sent
                    && usize::try_from(admitted_bytes).ok() == key.target.bytes() => {}
            Outcome::Cancelled if h.state == State::Offered && admitted_bytes == 0 => {}
            Outcome::Failed(reason)
                if reason != 0
                    && matches!(h.state, State::Sent | State::Sending)
                    && admitted_bytes == 0 =>
            {
                if h.state == State::Sending {
                    self.sending = None;
                }
                self.failed = true;
            }
            _ => return self.stop(Error::Protocol),
        }
        h.state = State::Terminal(outcome);
        Ok(())
    }
    /// Only the matching source release hands the stored raster back.
    pub fn release(&mut self, key: Key, outcome: Outcome) -> Result<S, Error> {
        let i = self.lookup(key)?;
        let lane = &mut self.lanes[i];
        if lane.held.as_ref().unwrap().state != State::Terminal(outcome) {
            return self.stop(Error::Protocol);
        }
        Ok(lane.held.take().unwrap().source)
    }
    fn stop<T>(&mut self, e: Error) -> Result<T, Error> {
        self.close();
        Err(e)
    }
    /// Retire the grant on revocation, shutdown or journal loss.
    /// An abandoned source never produces a successful receipt.
    pub fn close(&mut self) {
        self.socket = None;
        self.sending = None;
        for l in &mut self.lanes {
            l.held = None;
        }
    }
}
