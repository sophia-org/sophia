//! A transfer owns one queue and two destinations per target. Reserve
//! the set once, then give each image its own debit and return place.
use super::{
    Failure, Grant, ImageBudget, ImageCharge, QueueCharge, SurfaceId, Target, image_charge,
};
use std::sync::Arc;

pub(crate) struct Funding<T> {
    pub(crate) grant: Grant,
    pub(crate) queue: Arc<QueueCharge>,
    pub(crate) source: Option<ImageCharge>,
    pub(super) surface: SurfaceId,
    pub(super) allowance: usize,
    pub(super) destinations: [(ImageCharge, T); 2],
}

impl Funding<()> {
    pub(crate) fn supplied<const N: usize>(
        grants: [Grant; N],
        budget: &ImageBudget,
        prepaid: Option<&Arc<QueueCharge>>,
    ) -> Result<[Self; N], Failure> {
        Self::reserve(
            grants,
            budget,
            prepaid,
            |bytes| budget.reserve(bytes).ok(),
            |_| Ok(0),
            || Ok(()),
        )
    }
}

#[cfg(feature = "experimental-resident-transfer")]
impl Funding<crate::window_image::disposal::Ticket> {
    pub(crate) fn resident<const N: usize>(
        grants: [Grant; N],
        budget: &ImageBudget,
        prepaid: Option<&Arc<QueueCharge>>,
    ) -> Result<[Self; N], Failure> {
        Self::reserve(
            grants,
            budget,
            prepaid,
            |bytes| budget.reserve(bytes).ok(),
            |capacity| {
                sophia_linux_peer::ResidentPixels::extent(capacity).map_err(|err| {
                    match err.kind() {
                        std::io::ErrorKind::InvalidInput => Failure::Invalid,
                        _ => Failure::Unbacked,
                    }
                })
            },
            || budget.release_place().ok_or(Failure::Budget),
        )
    }
}

impl<T> Funding<T> {
    pub(super) fn reserve<const N: usize>(
        grants: [Grant; N],
        budget: &ImageBudget,
        prepaid: Option<&Arc<QueueCharge>>,
        reserve: impl FnOnce(u64) -> Option<ImageCharge>,
        extent: impl Fn(usize) -> Result<usize, Failure>,
        mut place: impl FnMut() -> Result<T, Failure>,
    ) -> Result<[Self; N], Failure> {
        let first = *grants.first().ok_or(Failure::Invalid)?;
        let mut required = match prepaid {
            Some(queue) if queue.covers_queue(budget, first.queue_bytes) => 0,
            Some(_) => return Err(Failure::Invalid),
            None => first.queue_bytes,
        };
        let mut plans = Vec::with_capacity(N);
        for grant in grants {
            let scope = grant.scope;
            let (surface, ceiling) = match scope.target {
                Target::Window(s) => (s, 33_177_600),
                Target::Component(s) => (s, 4 << 20),
            };
            if scope.connection == 0
                || scope.grant == 0
                || scope.channel == 0
                || !surface.is_valid()
                || grant.max_width <= 0
                || grant.max_height <= 0
                || !(4..=ceiling).contains(&grant.capacity)
                || grant.queue_bytes == 0
                || grant.queue_bytes != first.queue_bytes
                || scope.connection != first.scope.connection
                || scope.grant != first.scope.grant
                || scope.channel != first.scope.channel
            {
                return Err(Failure::Invalid);
            }
            let charge = image_charge(grant.capacity, extent(grant.capacity)?);
            required = required
                .checked_add(charge.checked_mul(2).ok_or(Failure::Invalid)?)
                .ok_or(Failure::Invalid)?;
            plans.push((grant, surface, charge));
        }

        // No storage is touched until all accounts and all return places
        // agree. A failed split or place drops the whole unfinished set.
        let mut debit = reserve(required).ok_or(Failure::Budget)?;
        let queue = match prepaid {
            Some(queue) => queue.clone(),
            None => QueueCharge::local(debit.split(first.queue_bytes).ok_or(Failure::Invalid)?),
        };
        let mut funded = Vec::with_capacity(N);
        for (grant, surface, charge) in plans {
            let mut destination = || {
                let part = debit.split(charge).ok_or(Failure::Invalid)?;
                Ok::<_, Failure>((part, place()?))
            };
            funded.push(Self {
                grant,
                queue: queue.clone(),
                surface,
                source: None,
                allowance: usize::try_from(charge).map_err(|_| Failure::Invalid)?,
                destinations: [destination()?, destination()?],
            });
        }
        funded.try_into().map_err(|_| Failure::Invalid)
    }
}
