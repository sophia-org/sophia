//! What the shared pixel memory may cost: in all, for one
//! launch account and for one image grant. Contract:
//! `docs/sophia-shared-pixel-memory.md`, "Limits and accounting".
use sophia_protocol::pixel_ring::RingRefusedReason;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

/// The backing of one source can reach the next boundary of this size. It also
/// bounds how many sources there are: 512 in all, 256 for one account.
const SOURCE_UNIT: u64 = 2 * 1024 * 1024;

struct Total {
    limit: u64,
    used: AtomicU64,
    /// The part of `used` that no host shows to be free again.
    lasting: AtomicU64,
}

/// A total with those above it. All of them must have room.
#[derive(Clone)]
pub struct ImageBudget(
    Vec<Arc<Total>>,
    // A debit can remain after a failed release. Keep worker ownership
    // out of the debit itself so it can still exit on owner shutdown.
    #[cfg(feature = "experimental-resident-transfer")]
    Arc<std::sync::OnceLock<crate::window_image::disposal::Worker>>,
);

impl ImageBudget {
    #[cfg(all(
        target_os = "linux",
        target_arch = "x86_64",
        feature = "experimental-resident-transfer"
    ))]
    pub(crate) fn same_account(&self, other: &Self) -> bool {
        self.0.len() == other.0.len() && self.0.iter().zip(&other.0).all(|(a, b)| Arc::ptr_eq(a, b))
    }

    pub fn new(limit: u64) -> Self {
        Self(
            Vec::new(),
            #[cfg(feature = "experimental-resident-transfer")]
            Arc::default(),
        )
        .within(limit)
    }

    /// A total of its own inside this one.
    pub fn within(&self, limit: u64) -> Self {
        let mut totals = self.0.clone();
        totals.push(Arc::new(Total {
            limit,
            used: AtomicU64::new(0),
            lasting: AtomicU64::new(0),
        }));
        Self(
            totals,
            #[cfg(feature = "experimental-resident-transfer")]
            self.1.clone(),
        )
    }

    /// Every sub-budget of this owner shares one worker. There is no
    /// worker for a grant that has never reserved resident storage.
    #[cfg(feature = "experimental-resident-transfer")]
    pub(crate) fn release_place(&self) -> Option<crate::window_image::disposal::Ticket> {
        self.1
            .get_or_init(crate::window_image::disposal::Worker::start)
            .reserve()
    }

    /// The first permanent release failure for the entire owner, once.
    /// Call from the owner loop. A healthy or unused owner has no fault.
    #[cfg(feature = "experimental-resident-transfer")]
    pub fn take_disposal_fault(&self) -> Option<&'static str> {
        self.1.get()?.take_fault()
    }

    #[cfg(all(
        feature = "experimental-resident-transfer",
        any(test, feature = "test-support")
    ))]
    #[doc(hidden)]
    pub fn check_disposals(&self) {
        if let Some(worker) = self.1.get() {
            worker.check_disposals();
        }
    }

    #[cfg(all(target_os = "linux", test, feature = "experimental-resident-transfer"))]
    pub(crate) fn disposal_started(&self) -> bool {
        self.1.get().is_some()
    }

    pub fn reserve_source(&self, bytes: u64) -> Result<ImageCharge, RingRefusedReason> {
        let bytes = bytes.checked_next_multiple_of(SOURCE_UNIT);
        self.reserve(bytes.ok_or(RingRefusedReason::LimitPermanent)?)
    }

    pub fn reserve(&self, bytes: u64) -> Result<ImageCharge, RingRefusedReason> {
        // Grows with each total that took it, so an early return gives back.
        let mut charge = ImageCharge {
            totals: Vec::with_capacity(self.0.len()),
            bytes,
        };
        for total in &self.0 {
            let fits = |used: u64| used.checked_add(bytes).filter(|sum| *sum <= total.limit);
            if fits(total.lasting.load(Ordering::Relaxed)).is_none() {
                return Err(RingRefusedReason::LimitPermanent);
            }
            total
                .used
                .fetch_update(Ordering::Relaxed, Ordering::Relaxed, fits)
                .map_err(|_| RingRefusedReason::LimitReached)?;
            charge.totals.push(total.clone());
        }
        Ok(charge)
    }
}

/// Bytes that count until this is dropped, on any thread.
pub struct ImageCharge {
    totals: Vec<Arc<Total>>,
    bytes: u64,
}

impl ImageCharge {
    /// A prepaid stream must cover the same accounts as the images, apart
    /// from an optional final limit applied to the destinations alone.
    #[cfg(any(
        test,
        feature = "test-support",
        feature = "experimental-panel-transfer"
    ))]
    pub(crate) fn covers_queue(&self, budget: &ImageBudget, bytes: u64) -> bool {
        self.bytes == bytes
            && matches!(budget.0.len().checked_sub(self.totals.len()), Some(0 | 1))
            && self
                .totals
                .iter()
                .zip(&budget.0)
                .all(|(a, b)| Arc::ptr_eq(a, b))
    }

    /// Move part of this existing debit into an independent lifetime.
    /// No total changes until the corresponding part is dropped.
    #[cfg(any(
        test,
        feature = "test-support",
        feature = "experimental-panel-transfer",
        feature = "experimental-panel-exchange"
    ))]
    pub(crate) fn split(&mut self, bytes: u64) -> Option<Self> {
        let remaining = self.bytes.checked_sub(bytes)?;
        let totals = self.totals.clone();
        self.bytes = remaining;
        Some(Self { totals, bytes })
    }

    /// Move an extent from a live reservation into the same totals' lasting
    /// charge. No gap or double count, even with a concurrent reservation.
    #[cfg(feature = "experimental-panel-exchange")]
    pub fn retain_external(&mut self, bytes: u64) -> bool {
        if bytes == 0 {
            return false;
        }
        let Some(source) = self.split(bytes) else {
            return false;
        };
        source.sent();
        true
    }

    /// The handle of this source was sent. No host shows when its memory is
    /// free again, so it counts until Session ends.
    pub fn sent(mut self) {
        for total in std::mem::take(&mut self.totals) {
            total.lasting.fetch_add(self.bytes, Ordering::Relaxed);
        }
    }
}

impl Drop for ImageCharge {
    fn drop(&mut self) {
        for total in &self.totals {
            total.used.fetch_sub(self.bytes, Ordering::Relaxed);
        }
    }
}

#[cfg(any(
    test,
    feature = "test-support",
    feature = "experimental-resident-transfer"
))]
impl ImageBudget {
    /// What the innermost total counts now.
    pub fn used(&self) -> u64 {
        self.0
            .last()
            .map_or(0, |total| total.used.load(Ordering::Relaxed))
    }
}

#[path = "../tests/support/image_budget.rs"]
mod tests;
