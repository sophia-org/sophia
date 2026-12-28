//! Accounting and a local receipt for the disposable owner. No public
//! capability, wire value or producer-supplied storage is involved.
use super::Failure;
#[cfg(target_os = "linux")]
use std::os::unix::net::UnixStream;
use std::sync::{Arc, OnceLock};

/// Requirements for all the actual allocations on one byte stream. Sizes
/// come from the live allocation registry. The queue allowance is counted
/// once, separately from the mappings. It is not a kernel memory bound.
#[cfg(target_os = "linux")]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct PanelPlan {
    pub images: usize,
    pub locked: u64,
    pub charge: u64,
    pub queue: u64,
}

#[cfg(target_os = "linux")]
impl PanelPlan {
    pub fn queue(socket: &UnixStream) -> Result<u64, Failure> {
        // Keep the original rehearsal allowance as a floor. Read the local
        // option without changing it. It cannot attest to peer-side costs.
        let size =
            rustix::net::sockopt::socket_recv_buffer_size(socket).map_err(|_| Failure::Link)?;
        Ok((size as u64).max(128 * 1024))
    }

    pub fn new(sizes: impl IntoIterator<Item = (u32, u32)>, queue: u64) -> Result<Self, Failure> {
        let mut plan = Self {
            images: 0,
            locked: 0,
            charge: queue,
            queue,
        };
        for (width, height) in sizes {
            let bytes = width
                .checked_mul(height)
                .and_then(|n| n.checked_mul(4))
                .filter(|n| (1..=4_194_304).contains(n))
                .ok_or(Failure::Invalid)? as usize;
            let extent =
                sophia_linux_peer::ResidentPixels::extent(bytes).map_err(|_| Failure::Unbacked)?;
            plan.images = plan.images.checked_add(2).ok_or(Failure::Invalid)?;
            plan.locked = plan
                .locked
                .checked_add(2 * extent as u64)
                .ok_or(Failure::Invalid)?;
            plan.charge = plan
                .charge
                .checked_add(2 * super::image_charge(bytes, extent))
                .ok_or(Failure::Invalid)?;
        }
        if plan.images == 0 || queue == 0 {
            return Err(Failure::Invalid);
        }
        Ok(plan)
    }
}

/// A result of setting up the protected receiver. The real allocator
/// either locked all images or relinquished the entire attempted setup.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PanelBacking {
    pub images: usize,
    pub extent: u64,
    pub required: u64,
    pub queue: u64,
    pub charged: u64,
    pub result: Result<(), Failure>,
}

/// The owner retains only the result, never a reference to the storage.
#[derive(Clone, Default)]
pub struct PanelSetup(Arc<OnceLock<PanelBacking>>);

impl PanelSetup {
    pub fn result(&self) -> Option<PanelBacking> {
        self.0.get().copied()
    }

    #[cfg(target_os = "linux")]
    pub(crate) fn record(&self, plan: PanelPlan, charged: u64, result: Result<(), Failure>) {
        let _ = self.0.set(PanelBacking {
            images: plan.images,
            extent: plan.locked,
            required: plan.charge,
            queue: plan.queue,
            charged,
            result,
        });
    }
}
