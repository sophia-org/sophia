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
    pub(in crate::shell_content::resources) targets: BTreeMap<u64, OutputPanelTarget>,
    // One tombstone per permanent name, cleared before assigning a new
    // target. A spent offer number alone does not prove picture acceptance.
    retired: BTreeMap<u64, u64>,
    pub(in crate::shell_content::resources) waiting: [Option<OutputPanelReservation>; SOURCES],
    // Names still owed to each source. None keeps the shared store policy.
    pub(in crate::shell_content::resources) bar_names: Option<[usize; SOURCES]>,
    popout_names: Option<[usize; SOURCES]>,
    popout: Option<(OutputPanelTarget, OutputBindingLoan)>,
    last_offer: u64,
}

const PLACES_PER_TARGET: usize = 2;

impl ContentResourceStore {
    /// An isolated pair of bars, with no child surfaces or other producers.
    /// Check the store before preparing sources. The owner must still fund
    /// the destinations and reserve transport journal space independently.
    pub fn new_two_bars(limits: ContentLimits) -> Result<Self, ContentStoreError> {
        Self::two_sources(limits, false)
    }

    /// One global popout pair. Each source keeps its own permanent names
    /// even after the pair is drained and rebound to the other source.
    pub fn new_two_bars_with_popout(limits: ContentLimits) -> Result<Self, ContentStoreError> {
        Self::two_sources(limits, true)
    }

    fn two_sources(limits: ContentLimits, popout: bool) -> Result<Self, ContentStoreError> {
        let mut store = Self::new(limits)?;
        let limits = &store.limits;
        let places = ((SOURCES + usize::from(popout)) * PLACES_PER_TARGET) as u32;
        let names = (SOURCES * (1 + usize::from(popout)) * PLACES_PER_TARGET) as u32;
        let extent = limits.max_resource_bytes;
        // One release per live place and one extra status per concurrent
        // copy. The owner drains statuses before accepting new work.
        if limits.max_live_resources < places
            || limits.max_resource_ids < names
            || limits.max_open_transfers < SOURCES as u32
            || limits.max_staging_bytes < SOURCES as u64 * extent
            || limits.max_resident_bytes < u64::from(places) * extent
            || limits.max_retiring_bytes < u64::from(places) * extent
            || limits.max_control_records < places + SOURCES as u32
        {
            return Err(ContentStoreError::Budget);
        }
        store.output.bar_names = Some([PLACES_PER_TARGET; SOURCES]);
        store.output.popout_names = popout.then_some([PLACES_PER_TARGET; SOURCES]);
        Ok(store)
    }

    #[cfg(all(
        feature = "experimental-output-bindings",
        feature = "experimental-panel-transfer",
        feature = "experimental-native-frame-transaction"
    ))]
    pub(in crate::shell_content) fn picture_target(
        &self,
        resource: ContentResourceId,
    ) -> Option<OutputPanelTarget> {
        self.accepted.get(&resource)?;
        self.output.targets.get(&resource.id).copied()
    }

    /// Ownership survives retirement until release confirmation. A reader
    /// must still acquire a lease, which rejects retiring pictures.
    pub fn output_resource_matches(
        &self,
        binding: OutputBindingKey,
        allocation: ContentAllocationId,
        resource: ContentResourceId,
    ) -> bool {
        self.accepted.contains_key(&resource)
            && self
                .output
                .targets
                .get(&resource.id)
                .is_some_and(|target| target.binding == binding && target.allocation == allocation)
    }

    /// While the exact binding is Retiring, its owner already owes the
    /// release. A racing peer retire must not change the transaction, even
    /// after ResourceReleased entered the journal.
    pub fn retire_output_request(
        &mut self,
        transaction: TransactionId,
        request: &ContentResourceRetire,
        bindings: &OutputBindings,
    ) -> Result<(), ContentStoreError> {
        self.check(request.grant, transaction)?;
        let resource = request.resource;
        let target = self.output.targets.get(&resource.id).copied();
        if let Some(target) = target
            && bindings.snapshot().is_some_and(|s| {
                s.rows
                    .contains(&crate::OutputBindingRow::Retiring(target.binding))
            })
            && (self.accepted.contains_key(&resource)
                || self.output.retired.get(&resource.id) == Some(&resource.generation))
        {
            return Ok(());
        }
        self.retire(transaction, request)?;
        if target.is_some() {
            self.output.retired.insert(resource.id, resource.generation);
        }
        Ok(())
    }

    /// After settling offers and copies, retire both roles on this binding.
    pub fn retire_output(&mut self, binding: OutputBindingKey) -> Result<(), ContentStoreError> {
        self.retire_output_pictures(binding, None)
    }

    /// Retire just one allocation, for example a dismissed popout.
    pub fn retire_output_allocation(
        &mut self,
        binding: OutputBindingKey,
        allocation: ContentAllocationId,
    ) -> Result<(), ContentStoreError> {
        self.retire_output_pictures(binding, Some(allocation))
    }

    fn retire_output_pictures(
        &mut self,
        binding: OutputBindingKey,
        allocation: Option<ContentAllocationId>,
    ) -> Result<(), ContentStoreError> {
        if self.revoked {
            return Err(ContentStoreError::Revoked);
        }
        if binding.grant != self.grant() {
            return Err(ContentStoreError::Stale);
        }
        let targets = &self.output.targets;
        let selected = |resource: &ContentResourceId| {
            targets.get(&resource.id).is_some_and(|target| {
                target.binding == binding && allocation.is_none_or(|id| id == target.allocation)
            })
        };
        // Preflight the whole set, including any headroom held by frame intents.
        // Each accepted picture already owns a release credit and transaction.
        let mut bytes = 0;
        for (&resource, value) in &self.accepted {
            if !value.retiring && selected(&resource) {
                bytes += self.retire_bytes(
                    value.transaction,
                    &ContentResourceRetire {
                        grant: binding.grant,
                        resource,
                    },
                )?;
            }
        }
        #[cfg(feature = "experimental-native-frame-transaction")]
        let reserved = self.reserved_retiring();
        #[cfg(not(feature = "experimental-native-frame-transaction"))]
        let reserved = 0;
        if self.usage.retiring + reserved + bytes > self.limits.max_retiring_bytes {
            return Err(ContentStoreError::Budget);
        }
        for (resource, value) in &mut self.accepted {
            if selected(resource) {
                self.output.retired.insert(resource.id, resource.generation);
                value.retiring = true;
            }
        }
        if bytes == 0 {
            return Ok(());
        }
        self.usage.resident -= bytes;
        self.usage.retiring += bytes;
        self.collect();
        Ok(())
    }

    pub(crate) fn funds_popout(&self) -> bool {
        self.output.popout_names.is_some() && !self.revoked
    }

    /// Query before settling a source. A different or already replaced
    /// occupant cannot prove that this binding is ready for reuse.
    pub fn output_drained(&self, bindings: &OutputBindings, key: OutputBindingKey) -> bool {
        self.grant() == key.grant
            && bindings.loan_free(key)
            && !self
                .output
                .waiting
                .iter()
                .flatten()
                .any(|w| w.0.target.binding == key)
            && !self.transfers.keys().chain(self.accepted.keys()).any(|id| {
                self.output
                    .targets
                    .get(&id.id)
                    .is_none_or(|t| t.binding == key)
            })
    }

    /// Includes the gap between cancelling a waiting copy and settling
    /// its loan, even if the old binding has already started retiring.
    pub fn popout_drained(&self, bindings: &OutputBindings) -> bool {
        let Some((_, loan)) = self.output.popout else {
            return true;
        };
        !bindings.holds_loan(loan)
            && !self
                .output
                .waiting
                .iter()
                .flatten()
                .any(|w| w.0.target.role == OutputPanelRole::Popout)
            && !self
                .transfers
                .keys()
                .chain(self.accepted.keys())
                .any(|key| self.output.targets[&key.id].role == OutputPanelRole::Popout)
    }

    fn check_places(
        &self,
        bindings: &OutputBindings,
        target: OutputPanelTarget,
        resource: ContentResourceId,
    ) -> Result<(), Failure> {
        let Some(bars) = self.output.bar_names else {
            return Ok(());
        };
        let source = target.binding.source;
        let index = usize::from(source - 1);
        let owed = match (target.role, self.output.popout_names) {
            (OutputPanelRole::Bar, _) => bars[index],
            (OutputPanelRole::Popout, Some(names)) => {
                if self.output.popout.is_some_and(|(old, _)| old != target)
                    && !self.popout_drained(bindings)
                {
                    return Err(Failure::Busy);
                }
                names[index]
            }
            _ => return Err(Failure::Invalid),
        };
        if self
            .transfers
            .keys()
            .any(|key| self.output.targets[&key.id].binding.source == source)
        {
            return Err(Failure::Busy);
        }
        // Accepted includes retiring and unconfirmed releases. Waiting and
        // copying already exclude another admission on the same source.
        let used = self
            .accepted
            .keys()
            .filter(|key| {
                let prior = self.output.targets[&key.id];
                prior.binding.source == source && prior.role == target.role
            })
            .count();
        if used >= PLACES_PER_TARGET {
            return Err(Failure::Budget);
        }
        if resource.generation == 1 {
            let remaining = bars
                .iter()
                .chain(self.output.popout_names.iter().flatten())
                .sum::<usize>()
                - usize::from(owed != 0);
            if (self.output.popout_names.is_some() && owed == 0)
                || self.high_water.len() + 1 + remaining > self.limits.max_resource_ids as usize
                || u64::MAX - resource.id < remaining as u64
            {
                return Err(Failure::Budget);
            }
        }
        Ok(())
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
        if store.revoked
            || binding.grant != store.grant()
            || !bindings.current(binding)
            || (store.funds_popout() && self.scope.channel != binding.grant.content_grant_epoch)
        {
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
        if upload.transfer <= store.output.last_offer || !store.next_generation(key) {
            return Err(Failure::Stale);
        }
        if let Some(&generation) = store.high_water.get(&key.id) {
            if store.output.targets.get(&key.id).is_none_or(|prior| {
                prior.binding.source != binding.source || prior.role != target.role
            }) {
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
        store.check_places(bindings, target, key)?;
        let loan = bindings.begin_loan(binding).map_err(|e| match e {
            OutputBindingError::LoanHeld => Failure::Busy,
            OutputBindingError::Exhausted => Failure::Budget,
            _ => Failure::Stale,
        })?;
        if target.role == OutputPanelRole::Popout && store.output.popout_names.is_some() {
            store.output.popout = Some((target, loan));
        }
        if key.generation == 1 {
            let names = match target.role {
                OutputPanelRole::Bar => store.output.bar_names.as_mut(),
                OutputPanelRole::Popout => store.output.popout_names.as_mut(),
                OutputPanelRole::Overlay => None,
            };
            if let Some(owed) = names {
                owed[index] = owed[index].saturating_sub(1);
            }
        }
        store.record_generation(key);
        store.output.retired.remove(&key.id);
        store.output.targets.insert(key.id, target);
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
    /// cancel it. No error consumes a waiting reservation. Only a successful
    /// issue starts the copy's own two seconds, measured from `now`.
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
        if now >= ticket.0.upload.offer.deadline {
            return Err(Failure::Deadline);
        }
        let mut upload = ticket.0.upload.clone();
        upload.offer.deadline = now
            .checked_add(std::time::Duration::from_secs(2))
            .ok_or(Failure::Deadline)?;
        let request = self.start_validated(
            store,
            upload,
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
