//! One reservation per channel. The trusted host must account for all
//! writer copies before exposure. Local readers keep their own references.
use super::{ImageBudget, ImageCharge};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

// Zero is terminal. A retired charge cannot cover a second channel.
// Every other value except LOCAL counts outstanding writer receipts.
const LOCAL: usize = usize::MAX;

/// A fixed producer has one source slot shared by its reader leases
/// and writer receipt. The byte charge can end before the final reader.
pub(super) struct SourceSlot {
    debit: Option<ImageCharge>,
    abandoned: AtomicBool,
}

impl Drop for SourceSlot {
    fn drop(&mut self) {
        if *self.abandoned.get_mut() {
            self.debit.take().unwrap().sent();
        }
    }
}

pub(crate) struct QueueCharge {
    source: Option<Arc<SourceSlot>>,
    charge: Option<ImageCharge>,
    pending: AtomicUsize,
}

impl QueueCharge {
    pub(crate) fn local(charge: ImageCharge) -> Arc<Self> {
        Arc::new(Self {
            charge: Some(charge),
            source: None,
            pending: AtomicUsize::new(LOCAL),
        })
    }

    /// Only a fresh single-source channel can bind a slot. Both images
    /// take a reference before the first writer can escape.
    #[cfg(any(
        test,
        all(
            target_os = "linux",
            target_arch = "x86_64",
            feature = "experimental-resident-transfer"
        )
    ))]
    pub(super) fn bind_source(
        queue: &mut Arc<Self>,
        debit: ImageCharge,
    ) -> Option<Arc<SourceSlot>> {
        let local = Arc::get_mut(queue)?;
        if local.source.is_some() || *local.pending.get_mut() != LOCAL {
            return None;
        }
        let slot = Arc::new(SourceSlot {
            debit: Some(debit),
            abandoned: AtomicBool::new(false),
        });
        local.source = Some(slot.clone());
        Some(slot)
    }

    /// Once a source has escaped, peer exit alone cannot rule out aliases.
    /// Without a final custody receipt this debit stays with all ancestors.
    #[cfg(any(
        all(test, feature = "experimental-output-bindings"),
        all(
            feature = "experimental-resident-transfer",
            target_os = "linux",
            target_arch = "x86_64"
        )
    ))]
    pub(super) fn expose(&self) -> bool {
        self.pending
            .compare_exchange(LOCAL, 1, Ordering::Relaxed, Ordering::Relaxed)
            .is_ok()
    }

    /// The launch owner still has both files. It can withdraw the first
    /// reservation if the second one fails, before either writer escapes.
    #[cfg(all(
        feature = "experimental-output-bindings",
        any(
            test,
            all(
                feature = "experimental-resident-transfer",
                target_os = "linux",
                target_arch = "x86_64"
            )
        )
    ))]
    pub(super) fn expose_pair([first, second]: [&Self; 2]) -> bool {
        if !first.expose() {
            return false;
        }
        if !second.expose() {
            first.pending.store(LOCAL, Ordering::Relaxed);
            return false;
        }
        true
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
            if let Some(source) = &self.source {
                source.abandoned.store(true, Ordering::Relaxed);
            }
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
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |n| {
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
