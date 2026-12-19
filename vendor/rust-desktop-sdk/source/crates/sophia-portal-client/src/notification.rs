//! Caller-driven sender or presenter on a dedicated, authenticated portal root.
//! Keep the launch relay alive. Drop the client to withdraw its single grant.
use crate::protocol::notification::READ_BYTES;
pub use crate::protocol::notification::{DISMISS, Display, Identity, Notice, Outcome, Publication};
use sophia_9p_client::pipeline::{IoInterest, Pipeline, PipelineError, Reply};
use sophia_9p_records::{Errno, Fid, QidKind, Tag};
use std::os::fd::{AsFd, BorrowedFd};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Role {
    Sender,
    Presenter,
}

#[derive(Debug, Eq, PartialEq)]
pub enum Error {
    Invalid,
    Protocol,
    Remote(Errno),
    Wire(PipelineError),
    Deadline,
    Clock,
    Closed,
}

impl From<PipelineError> for Error {
    fn from(error: PipelineError) -> Self {
        Self::Wire(error)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Status {
    Waiting,
    Ready,
    Published,
    Idle,
    Display,
    Result(Outcome),
}

#[derive(Clone, Copy)]
enum Step {
    Walk,
    Open,
    Ready,
    Read(Instant),
    Write(u32),
    Closed,
}

pub struct Client {
    wire: Pipeline,
    file: Fid,
    role: Role,
    grant: u64,
    step: Step,
    tag: Tag,
    now: Instant,
    end: Instant,
    sent: Option<(Identity, usize)>,
    last_ticket: u64,
    shown: Option<(Display, Instant)>,
}

impl Client {
    /// Supply the provisioned grant and the caller's hard time limit.
    pub fn start(
        mut wire: Pipeline,
        root: Fid,
        role: Role,
        grant: u64,
        now: Instant,
        end: Instant,
    ) -> Result<Self, Error> {
        if grant == 0
            || end <= now
            || wire.msize() < 4096
            || !wire.is_quiescent()
            || wire.fid_count() != 1
            || !wire.owns_fid(root)
        {
            return Err(Error::Invalid);
        }
        let name = match role {
            Role::Sender => b"notify-v1".as_slice(),
            Role::Presenter => b"notices-v1",
        };
        let (tag, file) = wire.walk(root, &[name])?;
        Ok(Self {
            wire,
            file,
            role,
            grant,
            now,
            end,
            step: Step::Walk,
            tag,
            sent: None,
            last_ticket: 0,
            shown: None,
        })
    }

    fn close(&mut self) {
        self.step = Step::Closed;
        self.shown = None;
    }

    fn check(&mut self, now: Instant) -> Result<(), Error> {
        if matches!(self.step, Step::Closed) {
            return Err(Error::Closed);
        }
        if now < self.now {
            self.close();
            return Err(Error::Clock);
        }
        self.now = now;
        if now >= self.end {
            self.close();
            return Err(Error::Deadline);
        }
        if self.shown.as_ref().is_some_and(|(_, until)| now >= *until) {
            self.shown = None;
        }
        Ok(())
    }

    /// Queue the first generation or replace the exact previous publication.
    pub fn publish(&mut self, publication: &Publication, now: Instant) -> Result<(), Error> {
        self.check(now)?;
        if self.role != Role::Sender
            || !matches!(self.step, Step::Ready)
            || publication.id.grant != self.grant
            || !publication.id.follows(self.sent.map(|(id, _)| id))
        {
            return Err(Error::Invalid);
        }
        let bytes = publication.encode().map_err(|_| Error::Invalid)?;
        self.step = Step::Closed;
        self.tag = self.wire.write(self.file, 0, &bytes)?;
        self.sent = Some((publication.id, publication.notice.actions.len()));
        self.step = Step::Write(bytes.len() as u32);
        Ok(())
    }

    /// Start a read. Schedule the next one with a timer after Idle or Display.
    pub fn request(&mut self, now: Instant) -> Result<(), Error> {
        self.check(now)?;
        if !matches!(self.step, Step::Ready) || (self.role == Role::Sender && self.sent.is_none()) {
            return Err(Error::Invalid);
        }
        self.tag = self
            .wire
            .read(self.file, 0, READ_BYTES)
            .inspect_err(|_| self.close())?;
        self.step = Step::Read(now);
        Ok(())
    }

    /// Remove the old presentation if this returns None, including while a read waits.
    pub fn display(&mut self, now: Instant) -> Option<&Display> {
        self.check(now).ok()?;
        self.shown.as_ref().map(|(display, _)| display)
    }

    pub fn deadline(&self) -> Instant {
        self.shown.as_ref().map_or(self.end, |(_, until)| *until)
    }

    pub fn io_interest(&self) -> Result<IoInterest, Error> {
        if matches!(self.step, Step::Closed) {
            return Err(Error::Closed);
        }
        Ok(self.wire.io_interest()?)
    }

    pub fn poll(&mut self, now: Instant) -> Result<Status, Error> {
        self.check(now)?;
        self.advance(now).inspect_err(|_| self.close())
    }

    fn advance(&mut self, now: Instant) -> Result<Status, Error> {
        self.wire.poll()?;
        let Some((tag, reply)) = self.wire.take_reply() else {
            return Ok(if matches!(self.step, Step::Ready) {
                Status::Ready
            } else {
                Status::Waiting
            });
        };
        if tag != self.tag {
            return Err(Error::Protocol);
        }
        self.step = match (self.step, reply) {
            (Step::Walk, Reply::Walk(qids)) if qids.len() == 1 && qids[0].kind == QidKind::File => {
                self.tag = self
                    .wire
                    .lopen(self.file, if self.role == Role::Sender { 2 } else { 0 })?;
                Step::Open
            }
            (Step::Open, Reply::Lopen { qid, iounit })
                if qid.kind == QidKind::File && (iounit == 0 || iounit >= READ_BYTES) =>
            {
                self.step = Step::Ready;
                return Ok(Status::Ready);
            }
            (Step::Write(expected), Reply::Write(n)) if n == expected => {
                self.step = Step::Ready;
                return Ok(Status::Published);
            }
            (Step::Read(_), Reply::Error(Errno::EAGAIN)) => {
                self.shown = None;
                self.step = Step::Ready;
                return Ok(Status::Idle);
            }
            (Step::Read(start), Reply::Read(bytes)) => {
                if let Some((id, count)) = self.sent {
                    let result = Outcome::decode(&bytes, id, count).map_err(|_| Error::Protocol)?;
                    self.close();
                    return Ok(Status::Result(result));
                }
                let item = Display::decode(&bytes).map_err(|_| Error::Protocol)?;
                self.install(item, start, now)?;
                self.step = Step::Ready;
                return Ok(if self.shown.is_some() {
                    Status::Display
                } else {
                    Status::Idle
                });
            }
            (_, Reply::Error(e)) => return Err(Error::Remote(e)),
            _ => return Err(Error::Protocol),
        };
        Ok(Status::Waiting)
    }

    fn install(&mut self, item: Display, start: Instant, now: Instant) -> Result<(), Error> {
        if item.grant != self.grant || item.ticket < self.last_ticket {
            return Err(Error::Protocol);
        }
        let duration = Duration::from_millis(item.remaining_ms.into());
        let mut until = self
            .end
            .min(start.checked_add(duration).ok_or(Error::Deadline)?);
        if item.ticket == self.last_ticket {
            let Some((old, limit)) = self.shown.as_ref() else {
                // A reply buffered before withdrawal cannot restore the ticket.
                return Ok(());
            };
            if item.generation != old.generation
                || item.source != old.source
                || item.notice != old.notice
            {
                return Err(Error::Protocol);
            }
            until = until.min(*limit);
        }
        self.last_ticket = item.ticket;
        self.shown = (now < until).then_some((item, until));
        Ok(())
    }
}

impl AsFd for Client {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.wire.as_fd()
    }
}
