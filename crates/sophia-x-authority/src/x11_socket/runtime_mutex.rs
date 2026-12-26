//! The runtime's lock, which knows whether somebody waits for it (t437).

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{LockResult, Mutex, MutexGuard, TryLockError, TryLockResult};

use crate::XAuthorityRuntime;

/// The service does long work in several holds of this lock. It leaves the
/// lock alone in between for whoever waits, and goes on at once if nobody does.
#[derive(Debug)]
pub(crate) struct XRuntimeMutex {
    runtime: Mutex<XAuthorityRuntime>,
    waiting: AtomicUsize,
}

/// One who waits, counted until it has the lock or is gone, however it goes.
struct Waiting<'a>(&'a AtomicUsize);

impl<'a> Waiting<'a> {
    fn new(waiting: &'a AtomicUsize) -> Self {
        waiting.fetch_add(1, Ordering::Relaxed);
        Self(waiting)
    }
}

impl Drop for Waiting<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

impl XRuntimeMutex {
    pub(crate) fn new(runtime: XAuthorityRuntime) -> Self {
        Self {
            runtime: Mutex::new(runtime),
            waiting: AtomicUsize::new(0),
        }
    }

    /// Counts only who really has to wait: a free lock costs what it did.
    pub(crate) fn lock(&self) -> LockResult<MutexGuard<'_, XAuthorityRuntime>> {
        match self.runtime.try_lock() {
            Ok(runtime) => Ok(runtime),
            Err(TryLockError::Poisoned(poisoned)) => Err(poisoned),
            Err(TryLockError::WouldBlock) => {
                let _waiting = Waiting::new(&self.waiting);
                self.runtime.lock()
            }
        }
    }

    pub(crate) fn try_lock(&self) -> TryLockResult<MutexGuard<'_, XAuthorityRuntime>> {
        self.runtime.try_lock()
    }

    /// Whether somebody waits for the lock now. Whoever begins to wait just
    /// after is seen at the end of the next hold.
    pub(crate) fn is_waited_for(&self) -> bool {
        self.waiting.load(Ordering::Relaxed) > 0
    }
}
