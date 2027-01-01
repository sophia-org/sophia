//! Identity admission precedes destination availability. The owner checks
//! the allocation and reserves journal space before calling this last step.
use super::*;
use crate::shell_content::output_bindings::SOURCES;
use crate::{OutputBindingError, OutputBindingKey, OutputBindingLoan, OutputBindings};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OutputPanelRole {
    Bar,
    Popout,
    Overlay,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct OutputPanelTarget {
    pub binding: OutputBindingKey,
    pub allocation: ContentAllocationId,
    pub role: OutputPanelRole,
}

#[derive(Default)]
pub(in crate::shell_content::resources) struct Admissions {
    // One permanent target per resource name, bounded by max_resource_ids.
    pub(in crate::shell_content::resources) targets: BTreeMap<u64, (u16, OutputPanelRole)>,
    pub(in crate::shell_content::resources) waiting: [Option<OutputPanelReservation>; SOURCES],
    // Names still owed to each source. None keeps the shared store policy.
    pub(in crate::shell_content::resources) bar_names: Option<[usize; SOURCES]>,
    last_offer: u64,
}

const PLACES_PER_BAR: usize = 2;

impl ContentResourceStore {
    /// An isolated pair of bars, with no child surfaces or other producers.
    /// Check the store before preparing sources. The owner must still fund
    /// the destinations and reserve transport journal space independently.
    pub fn new_two_bars(limits: ContentLimits) -> Result<Self, ContentStoreError> {
        let mut store = Self::new(limits)?;
        let limits = &store.limits;
        let places = (SOURCES * PLACES_PER_BAR) as u32;
        let extent = limits.max_resource_bytes;
        // Both bars may copy at once and all four pictures may be retiring
        // together. Per source, allow one retained release and the two
        // responses for a new transfer, with previous statuses drained.
        if limits.max_live_resources < places
            || limits.max_resource_ids < places
            || limits.max_open_transfers < SOURCES as u32
            || limits.max_staging_bytes < SOURCES as u64 * extent
            || limits.max_resident_bytes < u64::from(places) * extent
            || limits.max_retiring_bytes < u64::from(places) * extent
            || limits.max_control_records < places + SOURCES as u32
        {
            return Err(ContentStoreError::Budget);
        }
        store.output.bar_names = Some([PLACES_PER_BAR; SOURCES]);
        Ok(store)
    }

    // Stage the name allowance without spending it. The permanent identity
    // table and this allowance commit together only after loan admission.
    fn bar_admission(
        &self,
        index: usize,
        role: OutputPanelRole,
        resource: ContentResourceId,
    ) -> Result<Option<[usize; SOURCES]>, Failure> {
        let Some(mut owed) = self.output.bar_names else {
            return Ok(None);
        };
        if role != OutputPanelRole::Bar {
            return Err(Failure::Invalid);
        }
        // The waiting slot for this source is already checked. It becomes
        // a transfer, then an accepted entry retained through confirmation.
        // Count the existing owners directly so retry and rollback cannot
        // double charge a transition or release a retiring picture early.
        let ours =
            |key: &ContentResourceId| usize::from(self.output.targets[&key.id].0) == index + 1;
        if self.transfers.keys().any(ours) {
            return Err(Failure::Busy);
        }
        if self.accepted.keys().filter(|key| ours(key)).count() >= PLACES_PER_BAR {
            return Err(Failure::Budget);
        }
        if resource.generation == 1 {
            owed[index] = owed[index].saturating_sub(1);
            let remaining = owed.iter().sum::<usize>();
            // A sparse jump near u64::MAX can exhaust fresh names even
            // with room in the table. Protect both forms of headroom.
            if self.high_water.len() + 1 + remaining > self.limits.max_resource_ids as usize
                || u64::MAX - resource.id < remaining as u64
            {
                return Err(Failure::Budget);
            }
        }
        Ok(Some(owed))
    }
}

struct Waiting {
    target: OutputPanelTarget,
    upload: PanelUpload,
    loan: OutputBindingLoan,
}

/// All clones identify the same single-use waiting offer.
/// The host retains the matching loan until its ordinary terminal settlement.
#[derive(Clone)]
#[must_use]
pub struct OutputPanelReservation(Arc<Waiting>);

impl<I: Input> PanelReceiver<I> {
    /// Last fallible step before acknowledging the offer. A refusal changes
    /// neither the global name order nor the source's loan.
    pub fn admit_output(
        &mut self,
        store: &mut ContentResourceStore,
        bindings: &mut OutputBindings,
        target: OutputPanelTarget,
        upload: PanelUpload,
        now: Instant,
    ) -> Result<OutputPanelReservation, Failure> {
        self.validate_upload(store, &upload)?;
        let binding = target.binding;
        let description = &upload.description;
        let key = description.resource;
        if store.revoked || binding.grant != store.grant() || !bindings.current(binding) {
            return Err(Failure::Stale);
        }
        if target.allocation.id == 0
            || target.allocation.generation == 0
            || upload.transaction != TransactionId::from_raw(upload.transfer)
            || description.layout(&store.limits).is_err()
        {
            return Err(Failure::Invalid);
        }
        if now >= upload.offer.deadline {
            return Err(Failure::Deadline);
        }
        self.input
            .validate_offer(upload.offer.layout, upload.offer.damage, upload.transfer)?;
        let index = usize::from(binding.source - 1);
        let owner = (binding.source, target.role);
        if upload.transfer <= store.output.last_offer || !store.next_generation(key) {
            return Err(Failure::Stale);
        }
        if let Some(&generation) = store.high_water.get(&key.id) {
            if store.output.targets.get(&key.id) != Some(&owner) {
                return Err(Failure::Stale);
            }
            let previous = ContentResourceId {
                id: key.id,
                generation,
            };
            if store.transfers.contains_key(&previous) || store.accepted.contains_key(&previous) {
                return Err(Failure::Busy);
            }
        } else if store.high_water.len() >= store.limits.max_resource_ids as usize {
            return Err(Failure::Budget);
        }
        if store.output.waiting[index].is_some() {
            return Err(Failure::Busy);
        }
        let bar_names = store.bar_admission(index, target.role, key)?;
        let loan = bindings.begin_loan(binding).map_err(|e| match e {
            OutputBindingError::LoanHeld => Failure::Busy,
            OutputBindingError::Exhausted => Failure::Budget,
            _ => Failure::Stale,
        })?;
        store.output.bar_names = bar_names;
        store.record_generation(key);
        store.output.targets.insert(key.id, owner);
        store.output.last_offer = upload.transfer;
        let reservation = OutputPanelReservation(Arc::new(Waiting {
            target,
            upload,
            loan,
        }));
        store.output.waiting[index] = Some(reservation.clone());
        self.waiting = Some(reservation.clone());
        Ok(reservation)
    }

    fn check_waiting(
        &self,
        store: &ContentResourceStore,
        ticket: &OutputPanelReservation,
    ) -> Result<usize, Failure> {
        let index = usize::from(ticket.0.target.binding.source - 1);
        let same = |r: &OutputPanelReservation| Arc::ptr_eq(&ticket.0, &r.0);
        if self.waiting.as_ref().is_some_and(same)
            && store.output.waiting[index].as_ref().is_some_and(same)
        {
            Ok(index)
        } else {
            Err(Failure::Stale)
        }
    }

    /// Recheck the owner's current allocation, including both generations.
    /// On Busy no request was issued. Retry with the same reservation or
    /// cancel it. No error consumes a waiting reservation.
    pub fn issue_output(
        &mut self,
        store: &mut ContentResourceStore,
        bindings: &OutputBindings,
        current: OutputPanelTarget,
        ticket: &OutputPanelReservation,
        now: Instant,
        now_msec: u64,
    ) -> Result<(Request, OutputBindingLoan), Failure> {
        let index = self.check_waiting(store, ticket)?;
        if current != ticket.0.target || !bindings.current_loan(ticket.0.loan) || store.revoked {
            return Err(Failure::Stale);
        }
        let request = self.start_validated(
            store,
            ticket.0.upload.clone(),
            now,
            now_msec,
            |store, transaction, description, at| {
                store.time(at)?;
                store.start_copy(transaction, description, at)
            },
        )?;
        store.output.waiting[index] = None;
        self.waiting = None;
        Ok((request, ticket.0.loan))
    }

    /// Cancellation spends the admitted generation even if a sibling
    /// issued a higher name first. Return the loan for terminal settlement.
    pub fn cancel_output(
        &mut self,
        store: &mut ContentResourceStore,
        ticket: &OutputPanelReservation,
    ) -> Result<OutputBindingLoan, Failure> {
        let index = self.check_waiting(store, ticket)?;
        self.input.invalidate_baseline();
        store.output.waiting[index] = None;
        self.waiting = None;
        Ok(ticket.0.loan)
    }
}
