//! One reservation per channel. The trusted host must account for all
//! writer copies before exposure. Local readers keep their own references.
use super::{ImageBudget, ImageCharge};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

// Zero is terminal. A retired charge cannot cover a second channel.
// Every other value except LOCAL counts outstanding writer receipts.
const LOCAL: usize = usize::MAX;

pub(crate) struct QueueCharge {
    charge: Option<ImageCharge>,
    pending: AtomicUsize,
}

impl QueueCharge {
    pub(crate) fn local(charge: ImageCharge) -> Arc<Self> {
        Arc::new(Self {
            charge: Some(charge),
            pending: AtomicUsize::new(LOCAL),
        })
    }

    pub(crate) fn covers_queue(&self, budget: &ImageBudget, bytes: u64) -> bool {
        self.pending.load(Ordering::Relaxed) == LOCAL
            && self
                .charge
                .as_ref()
                .is_some_and(|debit| debit.covers_queue(budget, bytes))
    }

    #[cfg(any(test, feature = "test-support"))]
    pub(super) fn before_handoff(queue: &Arc<Self>, limit: usize) -> Option<Writer> {
        if limit == 0 || limit == LOCAL {
            return None;
        }
        queue
            .pending
            .compare_exchange(LOCAL, 1, Ordering::Relaxed, Ordering::Relaxed)
            .ok()?;
        Some(Writer {
            queue: queue.clone(),
            limit,
        })
    }
}

impl Drop for QueueCharge {
    fn drop(&mut self) {
        if !matches!(*self.pending.get_mut(), LOCAL | 0) {
            self.charge.take().unwrap().sent();
        }
    }
}

/// One non-cloneable obligation per writer the test launcher allows.
/// A lost receipt continues to occupy its place. This counter cannot
/// detect copies outside the host owner's control.
#[cfg(any(test, feature = "test-support"))]
#[must_use]
pub struct Writer {
    queue: Arc<QueueCharge>,
    limit: usize,
}

#[cfg(any(test, feature = "test-support"))]
impl Writer {
    /// Call before making a copy. On failure to copy, retire this
    /// obligation only after establishing that no writer escaped.
    pub fn before_copy(&self) -> Option<Self> {
        // A live Writer keeps the count positive. The immutable limit
        // excludes LOCAL. Arc keeps the reservation alive through the last use.
        self.queue
            .pending
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| {
                (n < self.limit).then(|| n + 1)
            })
            .ok()?;
        Some(Self {
            queue: self.queue.clone(),
            limit: self.limit,
        })
    }

    /// The owner has independently confirmed this particular retirement.
    /// Dropping a Writer without confirmation never reduces the count.
    pub fn retired(self) {
        self.queue.pending.fetch_sub(1, Ordering::Relaxed);
    }
}

#[path = "../../tests/support/queue_retirement.rs"]
mod retirement;
