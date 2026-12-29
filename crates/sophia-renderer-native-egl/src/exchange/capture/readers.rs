//! A completed private copy has exactly one content generation. Its last
//! logical reference and each submitted GPU read independently delay reuse.
use super::{
    Arc, AtomicBool, Job, Notifier, Observation, Ordering, Slot, SyncSender, Uncertain, Work,
};

pub(super) struct Readers {
    #[cfg(feature = "experimental-native-exchange")]
    pub(super) targets: std::sync::OnceLock<std::sync::Weak<super::Targets>>,
    busy: [AtomicBool; 2],
    failed: AtomicBool,
    wake: Notifier,
}

impl Readers {
    pub(super) fn new(wake: Notifier) -> Self {
        Self {
            #[cfg(feature = "experimental-native-exchange")]
            targets: Default::default(),
            busy: Default::default(),
            failed: AtomicBool::new(false),
            wake,
        }
    }
    pub(super) fn failed(&self) -> bool {
        self.failed.load(Ordering::Acquire)
    }
    pub(super) fn quarantine(&self) {
        self.failed.store(true, Ordering::Release);
    }
    fn flag(&self, slot: Slot) -> &AtomicBool {
        &self.busy[match slot {
            Slot::A => 0,
            Slot::B => 1,
        }]
    }
    pub(super) fn free(&self, slot: Slot) -> bool {
        !self.flag(slot).load(Ordering::Acquire) && !self.failed()
    }
    pub(super) fn publish(self: &Arc<Self>, job: Job, keep: &SyncSender<Work>) -> Option<Picture> {
        if self.failed() || self.flag(job.slot).swap(true, Ordering::AcqRel) {
            return None;
        }
        Some(Picture(Arc::new(Generation {
            readers: self.clone(),
            job,
            _keep: keep.clone(),
        })))
    }
}

struct Generation {
    readers: Arc<Readers>,
    job: Job,
    // Keeps the worker in recv after owner stop. This endpoint is private
    // and cannot issue work. Its last drop lets the worker finish teardown.
    _keep: SyncSender<Work>,
}
impl Drop for Generation {
    fn drop(&mut self) {
        self.readers
            .flag(self.job.slot)
            .store(false, Ordering::Release);
        self.readers.wake.notify();
    }
}

/// Preserve this lease for the published image and all its logical readers.
/// Only the lane that completed the copy can create a generation.
#[derive(Clone)]
pub struct Picture(Arc<Generation>);

impl std::fmt::Debug for Picture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Picture").field(&self.job()).finish()
    }
}
impl PartialEq for Picture {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}
impl Eq for Picture {}

impl Picture {
    #[cfg(feature = "experimental-native-exchange")]
    pub(super) fn targets(&self) -> Option<&std::sync::Weak<super::Targets>> {
        self.0.readers.targets.get()
    }
    #[cfg(feature = "experimental-native-exchange")]
    pub(super) fn failed(&self) -> bool {
        self.0.readers.failed()
    }
    pub fn job(&self) -> Job {
        self.0.job
    }

    /// Arm before issuing work. The renderer binds this use to its own
    /// completion object. Failure or unwind leaves no reusable generation.
    pub fn read<F: ReadFence>(
        &self,
        issue: impl FnOnce() -> Result<F, Uncertain>,
    ) -> Result<Reading<F>, Uncertain> {
        if self.0.readers.failed() {
            return Err(Uncertain);
        }
        let mut read = Reading {
            picture: Some(self.clone()),
            fence: None,
        };
        read.fence = Some(issue()?);
        Ok(read)
    }
}

// Only renderer code can supply a fence. No API for submitting a completion
// value, serial or time in lieu of the actual proof.
pub(crate) mod sealed {
    pub trait Sealed {}
}
pub trait ReadFence: sealed::Sealed {
    fn inspect(&mut self) -> Observation;
}

#[must_use]
pub struct Reading<F: ReadFence> {
    picture: Option<Picture>,
    fence: Option<F>,
}

impl<F: ReadFence> Reading<F> {
    pub fn observe(&mut self) -> Observation {
        // Move custody into the stack guard before inspecting. Even a
        // caught unwind cannot retry a lost observation as a clean end.
        let mut pending = Self {
            picture: self.picture.take(),
            fence: self.fence.take(),
        };
        let Some(fence) = pending.fence.as_mut() else {
            return Observation::Failed;
        };
        let result = fence.inspect();
        match result {
            Observation::Pending => *self = pending,
            Observation::Complete => {
                pending.fence = None;
                pending.picture = None;
            }
            Observation::Failed => (),
        }
        result
    }
    fn abandon(&mut self) {
        if let Some(picture) = self.picture.take() {
            let readers = &picture.0.readers;
            readers.quarantine();
            readers.wake.notify();
        }
    }
}
impl<F: ReadFence> Drop for Reading<F> {
    fn drop(&mut self) {
        self.abandon();
    }
}
