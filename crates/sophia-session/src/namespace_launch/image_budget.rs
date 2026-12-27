//! What the shared pixel memory of applications may cost: in all, for one
//! launch account and for one image grant. Contract:
//! `docs/sophia-shared-pixel-memory.md`, "Limits and accounting".
use sophia_protocol::pixel_ring::RingRefusedReason;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

/// Approved by niltempus on 2026-12-26.
pub const ALL_APPLICATIONS_BYTES: u64 = 1024 * 1024 * 1024;
pub const LAUNCH_ACCOUNT_BYTES: u64 = 512 * 1024 * 1024;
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
pub struct ImageBudget(Vec<Arc<Total>>);

impl ImageBudget {
    pub fn new(limit: u64) -> Self {
        Self(Vec::new()).within(limit)
    }

    /// A total of its own inside this one.
    pub fn within(&self, limit: u64) -> Self {
        let mut totals = self.0.clone();
        totals.push(Arc::new(Total {
            limit,
            used: AtomicU64::new(0),
            lasting: AtomicU64::new(0),
        }));
        Self(totals)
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

#[path = "../../tests/support/image_budget.rs"]
mod tests;
