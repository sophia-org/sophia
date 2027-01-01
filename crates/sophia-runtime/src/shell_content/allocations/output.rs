//! Private two-source owner. Publication replaces the route table atomically.
//! Retiring rows keep the key needed to stamp every outstanding result.
use super::*;
use crate::{OutputBindingKey, OutputBindingRow as Row, OutputBindingsSnapshot};
use ContentAllocationError as Error;

pub(super) struct OutputAllocations {
    snapshot: OutputBindingsSnapshot,
    last_issued: u64,
}

fn key(row: &Row) -> Option<OutputBindingKey> {
    match row {
        Row::Bound(k) | Row::Retiring(k) => Some(*k),
        Row::Unbound(..) => None,
    }
}

impl OutputAllocations {
    pub(super) fn key(&self, output: ContentOutputId) -> Option<OutputBindingKey> {
        self.snapshot
            .rows
            .iter()
            .filter_map(key)
            .find(|k| k.output == output)
    }
}

impl ContentAllocationStore {
    pub(super) fn check_bound(&self, output: ContentOutputId) -> Result<(), Error> {
        if self.routes.as_ref().is_some_and(|r| {
            !r.snapshot
                .rows
                .iter()
                .any(|row| matches!(row,Row::Bound(k) if k.output==output))
        }) {
            return Err(Error::Stale);
        }
        Ok(())
    }

    pub fn pending_binding_request(
        &self,
        binding: OutputBindingKey,
    ) -> Option<(TransactionId, &ContentAllocationRequest)> {
        if !self
            .routes
            .as_ref()?
            .snapshot
            .rows
            .contains(&Row::Bound(binding))
        {
            return None;
        }
        self.pending
            .values()
            .find(|p| p.request.output == binding.output)
            .map(|p| (p.transaction, &p.request))
    }

    /// Use inside OutputBindings::publish or settle_retirement. The callback
    /// publishes both file announcements (or just bindings) or neither.
    /// No legacy OutputFacts event is queued. No allocation ends here.
    pub fn install_output_facts(
        &mut self,
        facts: &ContentOutputFacts,
        bindings: &OutputBindingsSnapshot,
        commit: impl FnOnce() -> bool,
    ) -> Result<(), Error> {
        self.check_grant(facts.grant)?;
        self.check_grant(bindings.grant)?;
        let old = self.routes.as_ref();
        if self.profile != ContentStoreProfile::Legacy
            || self.limits.max_panels_per_output != 1
            || facts.facts_generation == 0
            || bindings.facts_generation != facts.facts_generation
            || facts.facts_generation < self.facts_generation
            || old
                .map_or(0, |r| r.snapshot.bindings_revision)
                .checked_add(1)
                != Some(bindings.bindings_revision)
            || (old.is_none()
                && (self.facts_generation != 0 || !self.quiescent() || !self.events.is_empty()))
        {
            return Err(Error::Stale);
        }
        if facts.outputs.len() > self.limits.max_outputs as usize
            || bindings.rows.len() > facts.outputs.len() + 2
        {
            return Err(Error::Budget);
        }
        if !valid_outputs(&facts.outputs, &self.limits) {
            return Err(Error::Malformed);
        }
        let mut outputs = facts.outputs.clone();
        outputs.sort_unstable_by_key(|o| o.output.id);
        if self.facts_generation == facts.facts_generation && outputs != self.outputs {
            return Err(Error::Stale);
        }
        if outputs
            .iter()
            .any(|o| !bindings.rows.iter().any(|r| r.output().id == o.output.id))
        {
            return Err(Error::Malformed);
        }
        let mut high = old.map_or(0, |r| r.last_issued);
        let mut fresh = Vec::new();
        for (i, row) in bindings.rows.iter().enumerate() {
            let output = row.output();
            let fact = outputs.iter().find(|f| f.output == output);
            if bindings.rows[..i]
                .iter()
                .any(|r| r.output().id == output.id)
                || (!matches!(row, Row::Retiring(_)) && fact.is_none())
            {
                return Err(Error::Malformed);
            }
            let Some(k) = key(row) else { continue };
            if k.grant != facts.grant
                || !(1..=2).contains(&k.source)
                || bindings.rows[..i]
                    .iter()
                    .filter_map(key)
                    .any(|prior| prior.source == k.source)
            {
                return Err(Error::Malformed);
            }
            let previous = old.and_then(|r| r.key(output));
            match row {
                Row::Retiring(_) if previous != Some(k) => return Err(Error::Stale),
                Row::Bound(_) if previous == Some(k) => {
                    if self.check_bound(output).is_err()
                        || self.outputs.iter().find(|o| o.output == output) != fact
                    {
                        return Err(Error::Stale);
                    }
                }
                Row::Bound(_) => fresh.push(k.binding_generation),
                _ => {}
            }
        }
        fresh.sort_unstable();
        for generation in fresh {
            if high.checked_add(1) != Some(generation) {
                return Err(Error::Stale);
            }
            high = generation;
        }
        if let Some(old) = old {
            for row in &old.snapshot.rows {
                let Some(k) = key(row) else { continue };
                if bindings.rows.contains(row) || bindings.rows.contains(&Row::Retiring(k)) {
                    continue;
                }
                if matches!(row, Row::Bound(_))
                    || self.active.values().any(|a| a.output == k.output)
                    || self.pending.values().any(|p| p.request.output == k.output)
                {
                    return Err(Error::Stale);
                }
            }
        }
        let next = OutputAllocations {
            snapshot: bindings.clone(),
            last_issued: high,
        };
        if !commit() {
            return Err(Error::Stale);
        }
        self.outputs = outputs;
        self.facts_generation = facts.facts_generation;
        self.routes = Some(next);
        Ok(())
    }

    /// Once Retiring is visible, answer pending operations first, then
    /// invalidate children before their parent. Retrying emits no duplicates.
    pub fn retire_output_binding(
        &mut self,
        transaction: TransactionId,
        binding: OutputBindingKey,
    ) -> Result<(), Error> {
        self.check_grant(binding.grant)?;
        if !transaction.is_valid()
            || !self
                .routes
                .as_ref()
                .is_some_and(|r| r.snapshot.rows.contains(&Row::Retiring(binding)))
        {
            return Err(Error::Stale);
        }
        let output = binding.output;
        // Rejecting pending requests converts their existing response credits
        // to events. Each live allocation also needs its own invalidation.
        // Check the whole batch before spending even the first request.
        let endings = self.active.values().filter(|a| a.output == output).count();
        if self.events.len() + self.response_credits + endings
            > self.limits.max_control_records as usize
        {
            return Err(Error::Budget);
        }
        while let Some((&id, _)) = self
            .pending
            .iter()
            .find(|(_, p)| p.request.output == output)
        {
            self.reject(id, Error::Stale)?;
        }
        let reason = if self.outputs.iter().any(|f| f.output.id == output.id) {
            ContentReason::AllocationLost
        } else {
            ContentReason::OutputLost
        };
        for role in [2, 1] {
            if let Some(id) = self
                .active
                .values()
                .find(|a| a.output == output && a.role == role)
                .map(|a| a.allocation)
            {
                self.invalidate(transaction, id, reason)?;
            }
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OutputAllocationAdmission {
    Pending,
    Refused(Error),
    Deferred,
}

pub struct OutputAllocationRequest {
    pub transaction: TransactionId,
    pub binding_generation: u64,
    pub request: ContentAllocationRequest,
}

impl ContentAllocationStore {
    pub fn routes_current(&self, bindings: &crate::OutputBindings) -> bool {
        self.routes
            .as_ref()
            .is_some_and(|r| bindings.snapshot() == Some(&r.snapshot))
    }

    /// Zero generations fail before the request id is taken. A decoded
    /// refusal reserves its own answer carrying the submitted generation.
    #[cfg(any(
        test,
        feature = "test-support",
        feature = "experimental-panel-transfer"
    ))]
    pub fn request_output(
        &mut self,
        bindings: &crate::OutputBindings,
        resources: &crate::ContentResourceStore,
        input: OutputAllocationRequest,
        parents: &[(ContentAllocationId, u64)],
        now: u64,
    ) -> Result<OutputAllocationAdmission, Error> {
        let OutputAllocationRequest {
            transaction,
            binding_generation,
            request,
        } = input;
        self.check_grant(request.grant)?;
        if !self.routes_current(bindings)
            || resources.grant() != request.grant
            || !resources.funds_popout()
        {
            return Err(Error::Stale);
        }
        if binding_generation == 0 || !transaction.is_valid() || request.allocation_request_id == 0
        {
            return Err(Error::Malformed);
        }
        let room =
            (self.limits.max_control_records as usize).saturating_sub(self.control_occupancy());
        if room == 0 {
            return Ok(OutputAllocationAdmission::Deferred);
        }
        let result =
            self.request_inner(transaction, request.clone(), parents, None, now, |store| {
                bindings.resolve(request.output, binding_generation)?;
                if request.operation == 1
                    && (room < 2
                        || (request.role == 2
                            && (!resources.popout_drained(bindings)
                                || store.active.values().any(|a| a.role == 2)
                                || store.pending.values().any(|p| p.request.role == 2))))
                {
                    return Err(Error::Budget);
                }
                if request.operation == 2
                    && request.prior.generation == u64::MAX
                    && store.active.contains_key(&request.prior)
                {
                    return Err(Error::Budget);
                }
                Ok(())
            });
        match result {
            Ok(()) => Ok(OutputAllocationAdmission::Pending),
            Err(Error::ClockRegression) => Err(Error::ClockRegression),
            Err(error) => {
                self.events.push_back(ContentAllocationEvent {
                    transaction,
                    binding_generation: Some(binding_generation),
                    record: ShellContentRecord::AllocationResult(zero_result(
                        request.grant,
                        request.allocation_request_id,
                        2,
                        error.reason(),
                        request.output,
                        ContentAllocationId::default(),
                    )),
                });
                Ok(OutputAllocationAdmission::Refused(error))
            }
        }
    }
}

#[cfg(any(
    test,
    feature = "test-support",
    feature = "experimental-panel-transfer"
))]
impl ContentAllocationStore {
    /// The file owner supplies the offered identity, never a source or role.
    /// Repeat before issuing bytes after waiting for destination readers.
    pub fn output_panel_target(
        &self,
        bindings: &crate::OutputBindings,
        output: ContentOutputId,
        generation: u64,
        allocation: ContentAllocationId,
    ) -> Result<crate::OutputPanelTarget, Error> {
        if !self.routes_current(bindings) || self.revoked {
            return Err(Error::Stale);
        }
        let binding = bindings.resolve(output, generation)?;
        let snapshot = self
            .active
            .get(&allocation)
            .filter(|a| a.output == output)
            .ok_or(Error::Stale)?;
        let role = match snapshot.role {
            1 => crate::OutputPanelRole::Bar,
            2 => crate::OutputPanelRole::Popout,
            _ => return Err(Error::Malformed),
        };
        Ok(crate::OutputPanelTarget {
            binding,
            allocation,
            role,
        })
    }
}
