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
    last_offer: u64,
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
        let loan = bindings.begin_loan(binding).map_err(|e| match e {
            OutputBindingError::LoanHeld => Failure::Busy,
            OutputBindingError::Exhausted => Failure::Budget,
            _ => Failure::Stale,
        })?;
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
