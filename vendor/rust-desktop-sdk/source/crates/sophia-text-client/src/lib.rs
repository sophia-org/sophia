//! Caller-driven native text v1 over a dedicated, already attached 9P pipeline.
//! The client owns the connection. Dropping it cancels the lease. A transport
//! failure or End means discard preedit and all held keys before reconnecting.

use std::os::fd::{AsFd, BorrowedFd};
use std::time::Duration;

use sophia_9p_client::pipeline::{IoInterest, Pipeline, PipelineError, Reply};
use sophia_9p_client::records::{Errno, Fid, QidKind, Tag};
pub use sophia_text_protocol::*;

#[derive(Debug, Eq, PartialEq)]
pub enum Error {
    Invalid,
    Protocol,
    Remote(Errno),
    Wire(PipelineError),
    Closed,
}

impl From<PipelineError> for Error {
    fn from(value: PipelineError) -> Self {
        Self::Wire(value)
    }
}

enum Step {
    Walk,
    Open,
    Bind,
    Read,
    Held,
    Answer(u32),
    Closed,
}

pub struct Client {
    wire: Pipeline,
    file: Fid,
    role: Role,
    flags: u16,
    step: Step,
    tag: Tag,
    last: Identity,
    context: String,
    held: Option<Record>,
}

impl Client {
    /// Takes sole custody of the wire, including on failure. The caller owns
    /// the overall deadline and supplies an idle connection for this lease.
    pub fn start(mut wire: Pipeline, root: Fid, role: Role, flags: u16) -> Result<Self, Error> {
        if !role.allows(flags)
            || wire.msize() < 1024
            || !wire.is_quiescent()
            || !wire.owns_fid(root)
        {
            return Err(Error::Invalid);
        }
        let (tag, file) = wire.walk(root, &[role.file()])?;
        Ok(Self {
            wire,
            file,
            role,
            flags,
            step: Step::Walk,
            tag,
            last: Identity::default(),
            context: String::new(),
            held: None,
        })
    }

    /// Makes bounded nonblocking progress. An event stays borrowed until
    /// exactly one answer is queued. End is terminal and needs no answer.
    pub fn poll(&mut self) -> Result<Option<&Record>, Error> {
        if matches!(self.step, Step::Closed) {
            return Err(Error::Closed);
        }
        if let Err(error) = self.advance() {
            self.close();
            return Err(error);
        }
        Ok(self.held.as_ref())
    }

    fn close(&mut self) {
        self.step = Step::Closed;
        self.held = None;
        std::mem::take(&mut self.context).into_bytes().fill(0);
    }

    fn advance(&mut self) -> Result<(), Error> {
        self.wire.poll()?;
        let Some((tag, reply)) = self.wire.take_reply() else {
            return Ok(());
        };
        if tag != self.tag {
            return Err(Error::Protocol);
        }
        match (&self.step, reply) {
            (_, Reply::Error(errno)) => return Err(Error::Remote(errno)),
            (Step::Walk, Reply::Walk(qids)) if qids.len() == 1 && qids[0].kind == QidKind::File => {
                self.tag = self.wire.lopen(self.file, 2)?;
                self.step = Step::Open;
            }
            (Step::Open, Reply::Lopen { qid, iounit })
                if qid.kind == QidKind::File && (iounit == 0 || iounit >= MAX_FRAME as u32) =>
            {
                let mut bind = Record::new(Kind::Bind, Identity::default());
                bind.flags = self.flags;
                self.tag =
                    self.wire
                        .write(self.file, 0, &bind.encode().map_err(|_| Error::Invalid)?)?;
                self.step = Step::Bind;
            }
            (Step::Bind, Reply::Write(n)) if n == HEADER as u32 => self.read_next()?,
            (Step::Answer(expected), Reply::Write(n)) if n == *expected => self.read_next()?,
            (Step::Read, Reply::Read(bytes)) => {
                let record = Record::decode(&bytes).map_err(|_| Error::Protocol)?;
                if !self.expected(&record) {
                    return Err(Error::Protocol);
                }
                self.last = record.id;
                if record.kind == Kind::End {
                    self.close();
                } else {
                    self.step = Step::Held;
                }
                self.held = Some(record);
            }
            _ => return Err(Error::Protocol),
        }
        Ok(())
    }

    fn read_next(&mut self) -> Result<(), Error> {
        self.tag = self.wire.read(self.file, 0, MAX_FRAME as u32)?;
        self.step = Step::Read;
        Ok(())
    }

    fn expected(&self, record: &Record) -> bool {
        use Kind::*;
        let id = record.id;
        if (self.last.lease != 0 && id.lease != self.last.lease)
            || id.event <= self.last.event
            || id.revision < self.last.revision
        {
            return false;
        }
        if record.kind == End {
            return true;
        }
        if self.role == Role::Method {
            return record.kind == Compose && id.revision > self.last.revision;
        }
        if self.last.revision.checked_add(1) != Some(id.revision) {
            return false;
        }
        if self.last.lease == 0 {
            return record.kind == Focus && record.flags == self.flags;
        }
        match record.kind {
            Key => self.flags & KEYS != 0,
            Commit => {
                record.flags & REPLACE == 0
                    || (self.flags & METHOD != 0 && record.selection.fits(&self.context))
            }
            Preedit => self.flags & METHOD != 0,
            Cancel | Edit => true,
            _ => false,
        }
    }

    /// Local validation failure leaves the event outstanding. Once a write
    /// is queued its outcome is uncertain until the following server turn.
    pub fn answer(&mut self, answer: &Record) -> Result<(), Error> {
        let event = self.held.as_ref().ok_or(Error::Invalid)?;
        if !event.accepts(answer, self.flags) {
            return Err(Error::Invalid);
        }
        let mut bytes = answer.encode().map_err(|_| Error::Invalid)?;
        let result = self.wire.write_secret(self.file, 0, &bytes);
        bytes.fill(0);
        self.tag = result.inspect_err(|_| self.close())?;
        self.step = Step::Answer(bytes.len() as u32);
        self.held = None;
        std::mem::take(&mut self.context).into_bytes().fill(0);
        self.context = answer.context.clone();
        Ok(())
    }

    pub fn io_interest(&self) -> Result<IoInterest, Error> {
        if matches!(self.step, Step::Closed) {
            return Err(Error::Closed);
        }
        let mut interest = self.wire.io_interest()?;
        interest.immediate |= self.held.is_some();
        Ok(interest)
    }

    pub fn wait_for_io(&self, maximum: Duration) -> Result<(), Error> {
        if !self.io_interest()?.immediate {
            self.wire.wait_for_io(maximum)?;
        }
        Ok(())
    }
}

impl AsFd for Client {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.wire.as_fd()
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        self.close();
    }
}
