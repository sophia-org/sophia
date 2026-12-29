//! One capture lane on the clear worker. The owner never touches a driver
//! object. The caller must still hold published leases, journal credits,
//! authority and the current output binding. This layer never publishes.
use super::{ClearOwner, LIMIT, Observation, PROBE, State, Uncertain};
use sophia_wake::Notifier;
use std::{
    io,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender, TryRecvError},
    },
    thread,
    time::{Duration, Instant},
};

pub(crate) mod readers;
#[cfg(feature = "experimental-native-exchange")]
mod view;
use readers::Readers;
pub use readers::{Picture, ReadFence, Reading};
#[cfg(feature = "experimental-native-exchange")]
pub(crate) use view::Sample;
#[cfg(feature = "experimental-native-exchange")]
pub(crate) use view::Targets;
#[cfg(feature = "experimental-native-exchange")]
pub use view::{PanelView, Visibility};

const INTEREST: Duration = Duration::from_millis(500);

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum Slot {
    A,
    B,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct Job {
    pub serial: u64,
    pub slot: Slot,
}

/// Receipt for this lane's single pending job. All ages include readiness.
/// Unknown is never a receipt. A retired job does not prove end of a loan.
#[derive(Debug, Eq, PartialEq)]
pub enum Receipt {
    Copied(Picture),
    Late(Job),
    Withdrawn(Job),
}

pub trait Capture {
    /// One zero-time writable look, including prior readers.
    fn writable(&mut self, slot: Slot) -> Result<bool, Uncertain>;
    fn submit(&mut self, slot: Slot) -> Result<(), Uncertain>;
    /// Only success of this job's own copy fence is Complete.
    fn inspect_copy(&mut self) -> Observation;
}

struct Work {
    job: Job,
    start: Instant,
    withdrawn: Arc<AtomicBool>,
}
enum Report {
    Refused,
    Online,
    Done(Job, bool),
    Unknown,
}
pub struct Worker {
    until: Arc<std::sync::OnceLock<Instant>>,
    readers: Arc<Readers>,
    commands: Receiver<Work>,
    reports: SyncSender<Report>,
    wake: Notifier,
}

impl Worker {
    /// Same absolute opening limit as the owner, including target setup.
    pub fn opening_deadline(&self) -> Option<Instant> {
        self.until.get().copied()
    }

    fn report(&self, report: Report) -> bool {
        let sent = self.reports.try_send(report).is_ok();
        self.wake.notify();
        sent
    }

    /// No copy has been accepted. Announce refusal before closing the
    /// mailbox, independently of how long driver teardown takes.
    pub fn refuse(self) {
        self.report(Report::Refused);
    }

    /// Run only in the clear continuation, borrowing its non-Send driver.
    pub fn run(self, backend: &mut impl Capture, stop: &AtomicBool) -> Result<(), Uncertain> {
        if !self.report(Report::Online) {
            return Ok(());
        }
        // Owner stop disconnects the sender. A queued job drains first, so
        // a pre-submit cancellation still produces its matching withdrawal or late receipt.
        while let Ok(work) = self.commands.recv() {
            match execute(backend, &work, stop, &self.readers) {
                Ok(copied) => {
                    // Even after owner loss, wait for every generation that
                    // can still be read before returning the backing.
                    self.report(Report::Done(work.job, copied));
                }
                Err(unknown) => {
                    self.report(Report::Unknown);
                    return Err(unknown);
                }
            }
        }
        if self.readers.failed() {
            return Err(Uncertain);
        }
        Ok(())
    }
}

fn execute(
    backend: &mut impl Capture,
    work: &Work,
    stop: &AtomicBool,
    readers: &Readers,
) -> Result<bool, Uncertain> {
    let cancelled = || {
        stop.load(Ordering::Acquire)
            || readers.failed()
            || work.withdrawn.load(Ordering::Acquire)
            || work.start.elapsed() >= INTEREST
    };
    loop {
        if cancelled() {
            return Ok(false);
        }
        if backend.writable(work.job.slot)? {
            break;
        }
        thread::sleep(PROBE);
    }
    // The look itself may have blocked. A ready snapshot is not a fence.
    if cancelled() {
        return Ok(false);
    }
    backend.submit(work.job.slot)?;
    loop {
        if work.start.elapsed() >= LIMIT {
            return Err(Uncertain);
        }
        match backend.inspect_copy() {
            Observation::Complete => return Ok(true),
            Observation::Pending => thread::sleep(PROBE),
            Observation::Failed => return Err(Uncertain),
        }
    }
}

pub struct Lane {
    until: Arc<std::sync::OnceLock<Instant>>,
    readers: Arc<Readers>,
    clear: ClearOwner,
    commands: Option<SyncSender<Work>>,
    reports: Receiver<Report>,
    opening: Option<Instant>,
    online: bool,
    refused: bool,
    unknown: bool,
    expired: bool,
    serial: u64,
    pending: Option<Work>,
}

/// Bind the mailboxes to one clear. No shared mailbox across attempts.
pub fn launch(
    wake: Notifier,
    start: impl FnOnce(Worker) -> io::Result<ClearOwner>,
) -> io::Result<Lane> {
    let (commands, receive) = mpsc::sync_channel(1);
    let (send, reports) = mpsc::sync_channel(2);
    let readers = Arc::new(Readers::new(wake.clone()));
    let until = Arc::new(std::sync::OnceLock::new());
    let clear = start(Worker {
        until: until.clone(),
        readers: readers.clone(),
        commands: receive,
        reports: send,
        wake,
    })?;
    Ok(Lane {
        until,
        readers,
        clear,
        commands: Some(commands),
        reports,
        opening: None,
        online: false,
        refused: false,
        unknown: false,
        expired: false,
        serial: 0,
        pending: None,
    })
}

impl Lane {
    pub fn clear_state(&mut self, now: Instant) -> State {
        let state = self.clear.visit(now);
        if matches!(state, State::Unknown | State::Retired) {
            self.commands = None;
            self.opening = None;
        }
        state
    }
    pub fn proceed(&mut self) -> bool {
        let now = Instant::now();
        let until = now + LIMIT;
        if self.clear.visit(now) != State::Ready
            || self.until.set(until).is_err()
            || !self.clear.accept(now)
        {
            return false;
        }
        self.opening = Some(until);
        true
    }
    pub fn online(&self) -> bool {
        self.online && self.commands.is_some() && !self.unknown()
    }
    pub fn custody_deadline(&self) -> Option<Instant> {
        if self.unknown() {
            return None;
        }
        self.pending
            .as_ref()
            .map(|work| work.start + LIMIT)
            .or_else(|| self.clear.deadline().or(self.opening))
    }
    pub fn available(&self) -> bool {
        self.online
            && self.commands.is_some()
            && self.pending.is_none()
            && (self.readers.free(Slot::A) || self.readers.free(Slot::B))
    }
    pub fn available_for(&self, slot: Slot) -> bool {
        self.available() && self.readers.free(slot)
    }
    /// A refused setup can still have an unresolved cleanup. Inspect the
    /// clear owner for the independent lifetime of its reservation.
    pub fn refused(&self) -> bool {
        self.refused
    }
    pub fn unknown(&self) -> bool {
        self.unknown || self.readers.failed()
    }
    pub fn pending(&self) -> Option<Job> {
        self.pending.as_ref().map(|w| w.job)
    }
    pub fn held(&self) -> u64 {
        self.clear.held()
    }
    pub fn deadline(&self) -> Option<Instant> {
        if self.unknown() {
            return None;
        }
        if let Some(work) = &self.pending {
            return Some(work.start + if self.expired { LIMIT } else { INTEREST });
        }
        self.clear.deadline().or(self.opening)
    }

    /// False means no transfer of custody. Answer the request synchronously.
    pub fn offer(&mut self, job: Job) -> bool {
        self.offer_since(job, Instant::now())
    }

    /// Carry the age of a write through scheduling and queueing. The
    /// transport supplies its local acceptance time, never a peer clock.
    pub fn offer_since(&mut self, job: Job, start: Instant) -> bool {
        if Instant::now()
            .checked_duration_since(start)
            .is_none_or(|age| age >= INTEREST)
        {
            return false;
        }
        if !self.available_for(job.slot) || job.serial <= self.serial {
            return false;
        }
        let withdrawn = Arc::new(AtomicBool::new(false));
        let work = Work {
            job,
            start,
            withdrawn: withdrawn.clone(),
        };
        if self
            .commands
            .as_ref()
            .is_none_or(|q| q.try_send(work).is_err())
        {
            self.stop();
            return false;
        }
        self.expired = false;
        self.serial = job.serial;
        self.pending = Some(Work {
            job,
            start,
            withdrawn,
        });
        true
    }

    pub fn withdraw(&self) {
        if let Some(work) = &self.pending {
            work.withdrawn.store(true, Ordering::Release);
        }
    }
    pub fn stop(&mut self) {
        self.withdraw();
        self.clear.stop();
        self.commands = None;
        self.opening = None;
    }
    fn poison(&mut self) {
        self.unknown = true;
        // A worker can already have posted Done and be waiting in recv.
        // Mark the whole reservation uncertain before closing that mailbox,
        // so a missed custody deadline cannot become a clean retirement.
        if self.pending.is_some() {
            self.readers.quarantine();
        }
        self.stop();
    }

    /// One bounded owner visit. Even after stop a late proof can settle
    /// the original job. The caller must recheck grant and output before use.
    pub fn visit(&mut self, now: Instant) -> Option<Receipt> {
        let now = now.max(Instant::now());
        if self
            .pending
            .as_ref()
            .is_some_and(|work| now >= work.start + INTEREST)
        {
            self.expired = true;
        }
        if self.readers.failed() || self.deadline().is_some_and(|at| now >= at) {
            self.poison();
        }
        self.clear_state(now);
        self.collect_report()
    }

    fn collect_report(&mut self) -> Option<Receipt> {
        match self.reports.try_recv() {
            Ok(Report::Refused) if !self.online && self.pending.is_none() => {
                self.refused = true;
                self.commands = None;
                self.opening = None;
            }
            Ok(Report::Online) => {
                // Stop may race a final report. It never reopens the lane.
                self.commands.as_ref()?;
                // Started can have arrived after the first clear read. Take
                // it before a new job can supersede either opening clock.
                let until = self.opening;
                if self.clear_state(Instant::now()) != State::Continued
                    || until.is_none_or(|limit| Instant::now() >= limit)
                {
                    self.poison();
                    return None;
                }
                self.opening = None;
                self.online = true;
            }
            Ok(Report::Done(job, copied)) if self.pending() == Some(job) => {
                // Use the observation time, even if the owner was descheduled
                // between inspecting its deadline and taking the receipt.
                let age = self.pending.as_ref().expect("matching job").start.elapsed();
                if age >= LIMIT {
                    self.poison();
                }
                let work = self.pending.take().expect("matching job");
                return Some(
                    if self.commands.is_none() || work.withdrawn.load(Ordering::Acquire) {
                        Receipt::Withdrawn(job)
                    } else if self.expired || age >= INTEREST {
                        Receipt::Late(job)
                    } else if copied {
                        let sender = self.commands.as_ref().expect("active lane");
                        match self.readers.publish(job, sender) {
                            Some(picture) => Receipt::Copied(picture),
                            None => {
                                self.poison();
                                Receipt::Withdrawn(job)
                            }
                        }
                    } else {
                        Receipt::Withdrawn(job)
                    },
                );
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) if self.pending.is_none() => {
                // On an opening refusal, the clear worker publishes Retired
                // before dropping its unused continuation. Both can happen
                // after visit's first read. Sample again on this edge only.
                if self.commands.is_some() {
                    self.clear_state(Instant::now());
                    if self.commands.is_some() {
                        self.poison();
                    }
                }
            }
            _ => self.poison(),
        }
        None
    }
}
impl Drop for Lane {
    fn drop(&mut self) {
        self.stop();
    }
}

#[path = "../../tests/support/exchange_open.rs"]
mod tests;

#[path = "../../tests/support/exchange_readers.rs"]
mod read_tests;
