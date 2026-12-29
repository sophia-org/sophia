//! A single pre-funded capture attempt. Grant and device selection belong
//! to Session. This adapter neither approves a login nor exports an image.
pub use sophia_renderer_native_egl::{
    CopyBudget, SheetRequest,
    exchange::{Layout, handoff::Endpoint},
};
use sophia_renderer_native_egl::{
    exchange::{Attempt, Reservation, capture::Lane},
    start_native_copy,
};
use sophia_runtime::image_budget::{ImageBudget, ImageCharge};
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

mod opening;
pub use opening::{Opening, Request};

const MAX: u64 = 4 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Refusal {
    Spent,
    Limit,
    Budget,
    Worker,
}

/// Keep the account on the owner even after the worker is gone.
/// retained() is part of the live reservation until the worker retires.
pub struct Record {
    _account: ImageBudget,
    retained: Arc<AtomicU64>,
}

impl Record {
    pub fn spent() -> bool {
        Attempt::spent()
    }
    pub fn retained(&self) -> u64 {
        self.retained.load(Ordering::Acquire)
    }
}

struct Debit {
    charge: ImageCharge,
    total: u64,
    source: u64,
    retained: Arc<AtomicU64>,
}

impl Reservation for Debit {
    fn bytes(&self) -> u64 {
        self.total
    }
    fn retain_source(&mut self, bytes: u64) -> bool {
        if bytes == 0 || bytes > self.source || self.retained.load(Ordering::Relaxed) != 0 {
            return false;
        }
        // This is a single worker's non-clonable guard. Once transferred,
        // the source no longer has a worker-owned destructor.
        if !self.charge.retain_external(bytes) {
            return false;
        }
        self.retained.store(bytes, Ordering::Release);
        true
    }
}

fn reserve(
    account: &ImageBudget,
    source: u64,
    budget: &CopyBudget,
) -> Result<(Debit, Record), Refusal> {
    if !(1..=MAX).contains(&source)
        || !(1..=MAX).contains(&budget.per_target)
        || !(source..=3 * MAX).contains(&budget.total)
    {
        return Err(Refusal::Limit);
    }
    let charge = account.reserve(budget.total).map_err(|_| Refusal::Budget)?;
    let retained = Arc::new(AtomicU64::new(0));
    Ok((
        Debit {
            charge,
            total: budget.total,
            source,
            retained: retained.clone(),
        },
        Record {
            _account: account.clone(),
            retained,
        },
    ))
}

pub struct Launch {
    attempt: Attempt,
    request: SheetRequest,
    budget: CopyBudget,
    debit: Debit,
}

impl Launch {
    pub fn prepare(
        account: &ImageBudget,
        request: SheetRequest,
        budget: CopyBudget,
    ) -> Result<(Self, Record), Refusal> {
        let attempt = Attempt::take().ok_or(Refusal::Spent)?;
        let (debit, record) = reserve(account, request.reserved_bytes, &budget)?;
        Ok((
            Self {
                attempt,
                request,
                budget,
                debit,
            },
            record,
        ))
    }

    pub fn start(self, wake: sophia_wake::Notifier) -> Result<(Lane, Opening), Refusal> {
        let (opening, worker) = opening::channel(wake.clone());
        let lane = start_native_copy(
            self.attempt,
            self.request,
            self.budget,
            self.debit,
            wake,
            move |layout, until| worker.wait(layout, until),
        )
        .map_err(|_| Refusal::Worker)?;
        Ok((lane, opening))
    }
}

#[cfg(test)]
#[path = "../tests/support/panel_exchange.rs"]
mod tests;

#[cfg(all(
    feature = "experimental-panel-loan",
    target_pointer_width = "64",
    target_has_atomic = "64"
))]
mod owner;
#[cfg(all(
    feature = "experimental-panel-loan",
    target_pointer_width = "64",
    target_has_atomic = "64"
))]
mod timing;
#[cfg(all(
    feature = "experimental-panel-loan",
    target_pointer_width = "64",
    target_has_atomic = "64"
))]
pub use owner::{Controller, Frame, InitialClaim, PanelSources, Placement, Statistics};
#[cfg(all(
    feature = "experimental-panel-loan",
    target_pointer_width = "64",
    target_has_atomic = "64"
))]
pub use timing::Timing as PanelClock;
