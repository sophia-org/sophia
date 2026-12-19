//! One opaque retained payload, read directly into borrowed caller storage.
use crate::{
    snapshot::{Fetch, Operation},
    startup::Opened,
};
use sophia_9p_client::pipeline::{IoBudget, IoInterest, PipelineError, Reply};
use sophia_9p_records::{Fid, QidKind, Tag};
use std::os::fd::{AsFd, BorrowedFd};
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Error {
    Invalid,
    ClockRegression,
    Deadline,
    Closed,
    Wire(PipelineError),
    Snapshot(crate::snapshot::Error),
}
impl From<PipelineError> for Error {
    fn from(e: PipelineError) -> Self {
        Self::Wire(e)
    }
}
impl From<crate::snapshot::Error> for Error {
    fn from(e: crate::snapshot::Error) -> Self {
        Self::Snapshot(e)
    }
}
const PROFILE: &[u8] = b"clipboard-v2 max=1048576 range=16384 outstanding=1\n";
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Profile {
    V1,
    Walk(Fid),
    Open(Fid),
    Verify { fid: Fid, offset: usize, count: u32 },
    Holding(Fid),
    Reading(Fid),
    Closing,
    Released,
}
pub struct Transfer<'a> {
    profile: Profile,
    opened: Option<Opened>,
    fetch: Fetch<'a>,
    pending: Option<Tag>,
    now: u64,
    deadline: u64,
    error: Option<Error>,
}
impl<'a> Transfer<'a> {
    /// Takes exclusive role ownership; retain the launch relay separately.
    /// Storage needs at least 64 KiB and is not cleared. No allocation here;
    /// the transport's owned replies still allocate. Failure drops the role.
    pub fn new(
        opened: Opened,
        storage: &'a mut [u8],
        now: u64,
        deadline: u64,
    ) -> Result<Self, Error> {
        Self::start(opened, storage, now, deadline, Profile::V1)
    }
    /// Opt in to one larger paste. Keep the authenticated relay alive.
    /// Drive until profile_ready(), then call read_clipboard once the owner
    /// publishes the object. Both fids must close before result() succeeds.
    pub fn clipboard_v2(
        opened: Opened,
        storage: &'a mut [u8],
        now: u64,
        deadline: u64,
    ) -> Result<Self, Error> {
        Self::start(opened, storage, now, deadline, Profile::Walk(Fid::NOFID))
    }
    pub fn profile_ready(&self) -> bool {
        self.error.is_none() && matches!(self.profile, Profile::Holding(_))
    }
    pub fn read_clipboard(&mut self, now: u64) -> Result<(), Error> {
        if let Some(e) = &self.error {
            return Err(e.clone());
        }
        let Profile::Holding(fid) = self.profile else {
            return Err(Error::Invalid);
        };
        if now < self.now {
            return Err(Error::ClockRegression);
        }
        if now >= self.deadline {
            return Err(self.fail(Error::Deadline));
        }
        self.now = now;
        self.profile = Profile::Reading(fid);
        self.drive().map_err(|e| self.fail(e))
    }
    fn start(
        opened: Opened,
        storage: &'a mut [u8],
        now: u64,
        deadline: u64,
        profile: Profile,
    ) -> Result<Self, Error> {
        if now < opened.now {
            return Err(Error::ClockRegression);
        }
        let w = &opened.pipeline;
        if !w.is_quiescent()
            || w.fid_count() != 1
            || !w.owns_fid(opened.root)
            || !(512..=65536).contains(&w.msize())
            || w.limits().max_fids < if profile == Profile::V1 { 2 } else { 3 }
            || w.limits().max_outstanding < 2
            || w.limits().max_buffered_input < w.msize() as usize
        {
            return Err(Error::Invalid);
        }
        let mut s = Self {
            opened: Some(opened),
            profile,
            fetch: if profile == Profile::V1 {
                Fetch::transfer(storage, now, deadline)?
            } else {
                Fetch::clipboard_v2(storage, now, deadline)?
            },
            pending: None,
            now,
            deadline,
            error: None,
        };
        s.drive()?;
        Ok(s)
    }
    pub fn error(&self) -> Option<&Error> {
        self.error.as_ref()
    }
    /// Scratch progress, not a completed result or a grant.
    pub fn received(&self) -> usize {
        self.fetch.received()
    }
    pub fn result(&self) -> Option<&[u8]> {
        if self.error.is_none() && matches!(self.profile, Profile::V1 | Profile::Released) {
            self.fetch.result()
        } else {
            None
        }
    }
    pub fn deadline(&self) -> Option<u64> {
        (self.error.is_none() && self.result().is_none()).then_some(self.deadline)
    }
    pub fn fd(&self) -> Option<BorrowedFd<'_>> {
        self.opened.as_ref().map(|o| o.pipeline.as_fd())
    }
    pub fn io_interest(&self) -> Result<IoInterest, Error> {
        self.opened
            .as_ref()
            .ok_or(Error::Closed)?
            .pipeline
            .io_interest()
            .map_err(Into::into)
    }
    fn fail(&mut self, e: Error) -> Error {
        self.fetch.close();
        self.opened.take();
        self.error.get_or_insert(e).clone()
    }
    pub fn close(&mut self) {
        self.fail(Error::Closed);
    }
    /// Transfer the same root and the completed slice without a payload copy.
    /// A separately walked watch is not known to identify this payload.
    pub fn finish(mut self) -> Result<(Opened, &'a mut [u8]), Error> {
        if let Some(e) = self.error {
            return Err(e);
        }
        if self.result().is_none() {
            return Err(Error::Invalid);
        }
        let bytes = self.fetch.into_transfer()?;
        let mut opened = self.opened.take().ok_or(Error::Closed)?;
        opened.now = self.now;
        Ok((opened, bytes))
    }
    /// Caller-monotonic clock; one shared byte/syscall budget, at most 32 rounds.
    pub fn dispatch(&mut self, now: u64, bytes: usize) -> Result<(), Error> {
        if now < self.now {
            return Err(Error::ClockRegression);
        }
        if let Some(e) = &self.error {
            return Err(e.clone());
        }
        self.now = now;
        if self.result().is_some() {
            return Ok(());
        }
        if now >= self.deadline {
            return Err(self.fail(Error::Deadline));
        }
        let mut budget = IoBudget::new(bytes);
        for _ in 0..32 {
            let wire = &mut self.opened.as_mut().ok_or(Error::Closed)?.pipeline;
            if let Err(e) = wire.poll_with_budget(&mut budget) {
                return Err(self.fail(e.into()));
            }
            let Some((tag, reply)) = wire.take_reply() else {
                break;
            };
            if self.pending.take() != Some(tag) {
                return Err(self.fail(Error::Invalid));
            }
            if let Err(e) = self.accept(reply).and_then(|()| self.drive()) {
                return Err(self.fail(e));
            }
            if self.result().is_some() || self.profile_ready() || budget.exhausted() {
                break;
            }
        }
        Ok(())
    }
    fn accept(&mut self, reply: Reply) -> Result<(), Error> {
        self.profile = match (self.profile, reply) {
            (Profile::V1 | Profile::Reading(_), reply) => {
                return Ok(self.fetch.reply(reply, self.now)?);
            }
            (_, Reply::Error(e)) => return Err(crate::snapshot::Error::Remote(e.0).into()),
            (Profile::Walk(fid), Reply::Walk(qids))
                if qids.len() == 1 && qids[0].kind == QidKind::File =>
            {
                Profile::Open(fid)
            }
            (Profile::Open(fid), Reply::Lopen { qid, iounit }) if qid.kind == QidKind::File => {
                Profile::Verify {
                    fid,
                    offset: 0,
                    count: if iounit == 0 {
                        PROFILE.len() as u32 + 1
                    } else {
                        iounit.min(PROFILE.len() as u32 + 1)
                    },
                }
            }
            (Profile::Verify { fid, offset, count }, Reply::Read(data))
                if data.len() <= count as usize && PROFILE[offset..].starts_with(&data) =>
            {
                if data.is_empty() {
                    if offset != PROFILE.len() {
                        return Err(Error::Invalid);
                    }
                    Profile::Holding(fid)
                } else {
                    Profile::Verify {
                        fid,
                        offset: offset + data.len(),
                        count,
                    }
                }
            }
            (Profile::Closing, Reply::Clunk) => Profile::Released,
            _ => return Err(Error::Invalid),
        };
        Ok(())
    }
    fn drive(&mut self) -> Result<(), Error> {
        if self.pending.is_some() || self.result().is_some() || self.profile_ready() {
            return Ok(());
        }
        let o = self.opened.as_mut().ok_or(Error::Closed)?;
        let w = &mut o.pipeline;
        self.pending = match self.profile {
            Profile::Walk(_) => {
                let (tag, fid) = w.walk(o.root, &[b"clipboard-v2"])?;
                self.profile = Profile::Walk(fid);
                Some(tag)
            }
            Profile::Open(fid) => Some(w.lopen(fid, 0)?),
            Profile::Verify { fid, offset, count } => Some(w.read(fid, offset as u64, count)?),
            Profile::Reading(fid) if self.fetch.result().is_some() => {
                self.profile = Profile::Closing;
                Some(w.clunk(fid)?)
            }
            Profile::Reading(_) | Profile::V1 => None,
            _ => return Err(Error::Invalid),
        };
        if self.pending.is_some() {
            return Ok(());
        }
        let op = self
            .fetch
            .operation(self.now, w.msize())?
            .ok_or(Error::Invalid)?;
        let mut fid = Fid::NOFID;
        let tag = match op {
            Operation::Walk(file) => {
                let (t, f) = w.walk(
                    o.root,
                    &[if self.profile == Profile::V1 {
                        file.name()
                    } else {
                        b"transfer-v2"
                    }],
                )?;
                fid = f;
                t
            }
            Operation::Open(f) => w.lopen(f, 0)?,
            Operation::Read { fid, offset, count } => w.read(fid, offset, count)?,
            Operation::Clunk(f) => w.clunk(f)?,
        };
        self.fetch.issued(self.now, w.msize(), fid)?;
        self.pending = Some(tag);
        Ok(())
    }
}
