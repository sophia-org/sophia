//! One launch, two sources. Claim the full account and all eight return
//! places before either helper starts. Only matching reader and writer
//! retirements may release an exposed source's slot.
use super::queue::SourceSlot;
use super::{Failure, Funding, Grant, PanelBudget, QueueCharge, SurfaceId, Target, image_charge};
use std::sync::Arc;

pub(super) struct Pair<T> {
    pub bar: Funding<T>,
    pub popout: Funding<T>,
    pub slot: Arc<SourceSlot>,
}

const CAPACITY: usize = 4 << 20;

pub(super) fn reserve<T>(
    grant: Grant,
    budget: &PanelBudget,
    extent: usize,
    mut place: impl FnMut() -> Result<T, Failure>,
) -> Result<[Pair<T>; 2], Failure> {
    let charge = image_charge(CAPACITY, extent);
    if grant.capacity != CAPACITY
        || grant.queue_bytes != charge
        || grant.scope.target != Target::Component(SurfaceId::new(0, 1))
    {
        return Err(Failure::Invalid);
    }
    let total = charge.checked_mul(10).ok_or(Failure::Invalid)?;
    let mut slots = budget.sources.reserve(2).map_err(|_| Failure::Budget)?;
    let mut bytes = budget.bytes.reserve(total).map_err(|_| Failure::Budget)?;
    let mut pair = |first| {
        let mut queue = QueueCharge::local(bytes.split(charge).ok_or(Failure::Invalid)?);
        let slot = QueueCharge::bind_source(&mut queue, slots.split(1).ok_or(Failure::Invalid)?)
            .ok_or(Failure::Invalid)?;
        // These private surface numbers stay with their destinations for
        // the whole launch, even when a source gets a new output binding.
        let sites = [first, first + 1].map(|number| {
            let mut site = grant;
            site.scope.target = Target::Component(SurfaceId::new(number, 1));
            site
        });
        let [bar, popout] = Funding::reserve(
            sites,
            &budget.bytes,
            Some(&queue),
            |required| bytes.split(required),
            |_| Ok(extent),
            &mut place,
        )?;
        Ok::<_, Failure>(Pair { bar, popout, slot })
    };
    Ok([pair(0)?, pair(2)?])
}

#[cfg(test)]
#[path = "../../tests/support/output_funding.rs"]
mod tests;
