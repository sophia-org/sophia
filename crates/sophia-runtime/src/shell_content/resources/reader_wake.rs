//! A retired store holds one lease until ResourceReleased is journaled.
//! Waiting for the store's own lease to drop would deadlock collection.
use sophia_wake::Notifier;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

const ARMED: usize = 1;
const LEASE: usize = 2;

struct Readers {
    // One bit for the collector and the remaining bits for the count.
    state: AtomicUsize,
    wake: Notifier,
}

/// Held after the pixel Arc in the lease, so a release is always visible
/// before a renderer can signal the owner.
pub(super) struct ReaderWake(Arc<Readers>);

impl ReaderWake {
    pub(super) fn new(wake: Notifier) -> Self {
        Self(Arc::new(Readers {
            state: AtomicUsize::new(LEASE),
            wake,
        }))
    }

    pub(super) fn arm(&self) {
        // Follow this with the real Arc check. A preceding release is
        // acquired here. A following last release observes ARMED.
        self.0.state.fetch_or(ARMED, Ordering::AcqRel);
    }
}

impl Clone for ReaderWake {
    fn clone(&self) -> Self {
        self.0.state.fetch_add(LEASE, Ordering::Relaxed);
        Self(self.0.clone())
    }
}

impl Drop for ReaderWake {
    fn drop(&mut self) {
        let old = self.0.state.fetch_sub(LEASE, Ordering::AcqRel);
        if old == 2 * LEASE + ARMED {
            self.0.wake.notify();
        }
    }
}
