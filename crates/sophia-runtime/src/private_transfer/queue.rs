//! One reservation per channel. Local readers keep their own references.
//! Only a host owner that can attest to *all* writers may confirm retirement.
//! A local socket close, a process exit and an SDK acknowledgement are not
//! portable evidence of that property.
use super::{ImageBudget, ImageCharge};
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

const LOCAL: u8 = 0;
const EXPOSED: u8 = 1;

pub(crate) struct QueueCharge {
    charge: Option<ImageCharge>,
    state: AtomicU8,
}

impl QueueCharge {
    pub(crate) fn local(charge: ImageCharge) -> Arc<Self> {
        Arc::new(Self {
            charge: Some(charge),
            state: AtomicU8::new(LOCAL),
        })
    }

    pub(crate) fn covers_queue(&self, budget: &ImageBudget, bytes: u64) -> bool {
        self.state.load(Ordering::Relaxed) == LOCAL
            && self
                .charge
                .as_ref()
                .is_some_and(|debit| debit.covers_queue(budget, bytes))
    }
}

impl Drop for QueueCharge {
    fn drop(&mut self) {
        if *self.state.get_mut() == EXPOSED {
            self.charge.take().unwrap().sent();
        }
    }
}

#[path = "../../tests/support/queue_retirement.rs"]
pub(super) mod retirement;
