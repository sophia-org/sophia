//! Caller-driven provider on one authenticated, attached portal client root.
//! Retain the launch relay separately. Drop this owner to withdraw. Never
//! replay an uncertain answer on a replacement connection.
pub use crate::protocol::policy::{Decision, Question};
use sophia_9p_client::pipeline::{IoInterest, Pipeline, PipelineError, Reply};
use sophia_9p_records::{Errno, Fid, QidKind, Tag};
use std::os::fd::{AsFd, BorrowedFd};
use std::time::{Duration, Instant};

#[derive(Debug, Eq, PartialEq)]
pub enum Error {
    Invalid,
    Protocol,
    Remote(Errno),
    Wire(PipelineError),
    Deadline,
    Closed,
}

impl From<PipelineError> for Error {
    fn from(value: PipelineError) -> Self {
        Self::Wire(value)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Status {
    Waiting,
    Idle,
    Question(Question),
    Answered,
}

#[derive(Clone, Copy)]
enum Step {
    Walk,
    Open,
    Idle,
    Read(Instant),
    Held(Question),
    Write,
    Closed,
}

pub struct Provider {
    wire: Pipeline,
    grant: u64,
    file: Fid,
    step: Step,
    tag: Tag,
    last: u64,
    now: Option<Instant>,
    deadline: Option<Instant>,
}

impl Provider {
    /// The caller supplies the grant number from its provision result.
    pub fn start(mut wire: Pipeline, root: Fid, grant: u64) -> Result<Self, Error> {
        if grant == 0 || wire.msize() < 512 || !wire.is_quiescent() || !wire.owns_fid(root) {
            return Err(Error::Invalid);
        }
        let (tag, file) = wire.walk(root, &[b"policy-v1"])?;
        Ok(Self {
            wire,
            grant,
            file,
            step: Step::Walk,
            tag,
            last: 0,
            now: None,
            deadline: None,
        })
    }

    /// Call from Idle or Answered. Idle after a read means EAGAIN. Wait for
    /// the application's timer before requesting again.
    pub fn request(&mut self, now: Instant) -> Result<(), Error> {
        self.check_deadline(now)?;
        if !matches!(self.step, Step::Idle) {
            return Err(Error::Invalid);
        }
        self.step = Step::Closed;
        self.tag = self.wire.read(self.file, 0, 64)?;
        self.step = Step::Read(now);
        Ok(())
    }

    /// Supply the question used for this action so a stale callback cannot
    /// answer a later question. A queued answer needs a full acknowledgement.
    pub fn answer(
        &mut self,
        question: Question,
        decision: Decision,
        now: Instant,
    ) -> Result<(), Error> {
        self.check_deadline(now)?;
        if !matches!(self.step, Step::Held(q) if q == question) {
            return Err(Error::Invalid);
        }
        let bytes = question.answer(decision).map_err(|_| Error::Invalid)?;
        self.step = Step::Closed;
        self.tag = self.wire.write(self.file, 0, &bytes)?;
        self.step = Step::Write;
        Ok(())
    }

    pub fn deadline(&self) -> Option<Instant> {
        self.deadline
    }

    fn check_deadline(&mut self, now: Instant) -> Result<(), Error> {
        if matches!(self.step, Step::Closed) {
            return Err(Error::Closed);
        }
        if self.now.is_some_and(|previous| now < previous) {
            return Err(Error::Invalid);
        }
        self.now = Some(now);
        if self.deadline.is_some_and(|d| now >= d) {
            self.step = Step::Closed;
            return Err(Error::Deadline);
        }
        Ok(())
    }

    /// Bound the overall connection separately. Service at the earlier of
    /// the application's deadline and this question's deadline.
    pub fn poll(&mut self, now: Instant) -> Result<Status, Error> {
        self.check_deadline(now)?;
        self.advance(now).inspect_err(|_| self.step = Step::Closed)
    }

    fn advance(&mut self, now: Instant) -> Result<Status, Error> {
        self.wire.poll()?;
        let Some((tag, reply)) = self.wire.take_reply() else {
            return Ok(match self.step {
                Step::Held(q) => Status::Question(q),
                Step::Idle => Status::Idle,
                _ => Status::Waiting,
            });
        };
        if tag != self.tag {
            return Err(Error::Protocol);
        }
        match (self.step, reply) {
            (Step::Walk, Reply::Walk(qids)) if qids.len() == 1 && qids[0].kind == QidKind::File => {
                self.tag = self.wire.lopen(self.file, 2)?;
                self.step = Step::Open;
                Ok(Status::Waiting)
            }
            (Step::Open, Reply::Lopen { qid, iounit })
                if qid.kind == QidKind::File && (iounit == 0 || iounit >= 64) =>
            {
                self.step = Step::Idle;
                Ok(Status::Idle)
            }
            (Step::Read(_), Reply::Error(Errno::EAGAIN)) => {
                self.step = Step::Idle;
                Ok(Status::Idle)
            }
            (Step::Read(started), Reply::Read(bytes)) => {
                let q = Question::decode(&bytes).map_err(|_| Error::Protocol)?;
                if q.grant != self.grant || q.number <= self.last {
                    return Err(Error::Protocol);
                }
                self.deadline = Some(
                    started
                        .checked_add(Duration::from_millis(q.remaining_ms))
                        .ok_or(Error::Deadline)?,
                );
                self.check_deadline(now)?;
                self.last = q.number;
                self.step = Step::Held(q);
                Ok(Status::Question(q))
            }
            (Step::Write, Reply::Write(24)) => {
                self.deadline = None;
                self.step = Step::Idle;
                Ok(Status::Answered)
            }
            (_, Reply::Error(e)) => Err(Error::Remote(e)),
            _ => Err(Error::Protocol),
        }
    }

    pub fn io_interest(&self) -> Result<IoInterest, Error> {
        if matches!(self.step, Step::Closed) {
            return Err(Error::Closed);
        }
        Ok(self.wire.io_interest()?)
    }
}

impl AsFd for Provider {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.wire.as_fd()
    }
}
