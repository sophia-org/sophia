//! The connection owns the source table for its whole epoch. Session chooses
//! eligibility. Only the allocation store can accept the corresponding routes.
use super::{ShellTransportConnection, ShellTransportError as Error};
use crate::{OutputBindingKey, OutputBindingRow, OutputBindingsSnapshot, OutputEligibility};
use sophia_protocol::{ContentOutputFacts, ContentOutputFactsEntry, TransactionId};

impl ShellTransportConnection<'_> {
    pub fn content_output_bindings(&self) -> Option<&OutputBindingsSnapshot> {
        self.state
            .wire
            .as_ref()?
            .export()
            .output_owner()?
            .snapshot()
    }

    pub fn publish_content_output_bindings(
        &mut self,
        transaction: TransactionId,
        facts: &ContentOutputFacts,
        eligibility: impl Fn(&ContentOutputFactsEntry) -> OutputEligibility,
    ) -> Result<(), Error> {
        let count = if self
            .content_output_bindings()
            .is_some_and(|s| s.facts_generation == facts.facts_generation)
        {
            1
        } else {
            2
        };
        let store = self
            .content_epochs
            .allocations_mut(self.state.store_grant)
            .ok_or(Error::WrongContentGrant)?;
        let wire = self.state.files_mut().ok_or(Error::NotConnected)?;
        let before = wire.export().journal().size();
        let result =
            wire.export_mut()
                .update_bindings(store, transaction, facts, |owner, commit| {
                    owner.publish(facts, eligibility, commit)
                });
        wire.owe_publications(if result == Err(Error::ContentQueueSaturated) {
            count
        } else {
            0
        });
        wire.wake_if_journal_advanced(before);
        result
    }

    /// Session removed this key's presentation and input before calling us.
    /// A final copy holder or an unread release still keeps the source busy.
    pub fn settle_content_output_binding(
        &mut self,
        transaction: TransactionId,
        key: OutputBindingKey,
        now_msec: u64,
    ) -> Result<bool, Error> {
        if !self
            .content_output_bindings()
            .is_some_and(|s| s.rows.contains(&OutputBindingRow::Retiring(key)))
        {
            return Err(Error::WrongContentGrant);
        }
        let grant = self.state.store_grant;
        self.state
            .flush_content_allocation_events(self.content_epochs)?;
        if !self
            .state
            .control_capacity_available(self.content_epochs, 0)
        {
            return Err(Error::ContentQueueSaturated);
        }
        self.content_epochs
            .allocations_mut(grant)
            .ok_or(Error::WrongContentGrant)?
            .retire_output_binding(transaction, key)?;
        self.state
            .flush_content_allocation_events(self.content_epochs)?;
        self.state
            .reconcile_output_frames(self.content_epochs, now_msec)?;
        match self
            .content_epochs
            .resources_mut(grant)
            .ok_or(Error::WrongContentGrant)?
            .retire_output(key)
        {
            Ok(()) => {}
            Err(crate::ContentStoreError::Budget) => return Ok(false),
            Err(error) => return Err(error.into()),
        }
        self.state
            .flush_content_resource_events(self.content_epochs)?;
        // Child and parent terminal results must precede the next binding
        // announcement, even under backpressure on the outer FIFO.
        if !self.state.fifo_is_empty() {
            return Ok(false);
        }
        let wire = self.state.files_mut().ok_or(Error::NotConnected)?;
        let owner = wire
            .export()
            .output_owner()
            .ok_or(Error::MissingCapability)?;
        if !self
            .content_epochs
            .resources(grant)
            .ok_or(Error::WrongContentGrant)?
            .output_drained(owner, key)
        {
            return Ok(false);
        }
        let store = self
            .content_epochs
            .allocations_mut(grant)
            .ok_or(Error::WrongContentGrant)?;
        let facts = ContentOutputFacts {
            grant,
            facts_generation: store.facts_generation(),
            outputs: store.outputs().to_vec(),
        };
        let before = wire.export().journal().size();
        let result =
            wire.export_mut()
                .update_bindings(store, transaction, &facts, |owner, commit| {
                    owner.settle_retirement(key, commit)
                });
        wire.owe_publications(usize::from(result == Err(Error::ContentQueueSaturated)));
        wire.wake_if_journal_advanced(before);
        result.map(|()| true)
    }
}

impl super::ShellComponentTransport {
    pub(super) fn service_output_requests(
        &mut self,
        epochs: &mut crate::ContentEpochRegistry,
        parents: &[(sophia_protocol::ContentAllocationId, u64)],
        now: u64,
        limit: usize,
    ) -> Result<usize, Error> {
        use crate::{OutputAllocationAdmission, OutputAllocationRequest};
        use sophia_protocol::ShellContentRecord;
        self.flush_content_allocation_events(epochs)?;
        let mut processed = 0;
        while processed < limit {
            self.poll_io(epochs)?;
            let files = self.wire.as_ref().ok_or(Error::NotConnected)?.export();
            let Some((at, record)) = files.output_request() else {
                self.nothing_inbound::<()>()?;
                break;
            };
            let ShellContentRecord::AllocationRequest(request) = &record.value.record else {
                return Err(Error::WrongContentRecord);
            };
            if Some(request.grant) != self.content_grant {
                return Err(Error::WrongContentGrant);
            }
            let credits = 1 + usize::from(request.operation == 1);
            if !self.control_capacity_available(epochs, credits) {
                break;
            }
            let input = OutputAllocationRequest {
                transaction: record.value.transaction,
                binding_generation: record.binding_generation,
                request: request.clone(),
            };
            let owner = files.output_owner().ok_or(Error::MissingCapability)?;
            if epochs.request_output_allocation(owner, input, parents, now)?
                == OutputAllocationAdmission::Deferred
            {
                break;
            }
            self.files_mut()
                .expect("retained wire")
                .export_mut()
                .accept_output_request(at);
            processed += 1;
            self.flush_content_allocation_events(epochs)?;
        }
        Ok(processed)
    }

    pub(super) fn prepare_output_result(
        &mut self,
        epochs: &crate::ContentEpochRegistry,
        event: &crate::ContentAllocationEvent,
        binding_generation: u64,
    ) -> Result<super::outbound::Admitted, Error> {
        use super::{control_budget::Class, outbound::OutboundRecord};
        use sophia_protocol::{ShellContentRecord, shell_files::ShellFileTransactionRecord};
        let ShellContentRecord::AllocationResult(result) = &event.record else {
            return Err(Error::WrongContentRecord);
        };
        if Some(result.grant) != self.content_grant
            || !super::negotiation_panel::output_bar(self.capabilities)
        {
            return Err(Error::WrongContentGrant);
        }
        let value = ShellFileTransactionRecord {
            transaction: event.transaction,
            record: event.record.clone(),
        };
        let record = sophia_protocol::shell_r22::allocation::BoundRecord {
            value,
            binding_generation,
        };
        let admitted = self.admit_record(
            OutboundRecord::BoundAllocation(record),
            Class::Control {
                limit: self.control_record_bytes(),
                oversize: Error::ContentQueueSaturated,
            },
        )?;
        if !self.record_capacity_available(epochs, admitted.charge, true, true) {
            return Err(Error::ContentQueueSaturated);
        }
        let store = epochs
            .allocations(self.store_grant)
            .ok_or(Error::WrongContentGrant)?;
        self.files_mut()
            .ok_or(Error::NotConnected)?
            .export_mut()
            .publish_discovery_change(store, result, binding_generation)
            .map_err(|_| Error::WrongContentRecord)?;
        Ok(admitted)
    }
}
