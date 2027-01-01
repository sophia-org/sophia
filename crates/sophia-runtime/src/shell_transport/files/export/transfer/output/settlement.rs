//! Cancellation before SP1Q and confirmed completion both owe status then
//! release. An uncertain copy can only end the whole protected connection.
use super::*;

fn current(
    bindings: &OutputBindings,
    discovery: &OutputDiscovery,
    target: OutputPanelTarget,
) -> bool {
    bindings.current(target.binding)
        && discovery
            .lookup(target.binding, target.allocation)
            .is_some_and(|(t, _, _)| t == target)
}

impl Held {
    fn terminal(
        &self,
        journal: &mut Journal,
        scope: Scope,
        reason: ContentReason,
        store: Option<&mut ContentResourceStore>,
    ) -> Result<(), Errno> {
        let p = &self.pending;
        let record = Loan {
            number: p.number,
            resource: p.resource,
        }
        .status(self.target.binding.grant, reason, p.extent);
        if let Some(store) = store
            && !store.claim_panel_status(record.transaction, &record.record)
        {
            return Err(Errno::ESTALE);
        }
        let body = encode_shell_file_resource_status_body(&record).map_err(|_| Errno::EINVAL)?;
        journal.append_consuming_reservation(
            p.status,
            ShellFileKind::ResourceStatus,
            &body,
            false,
        )?;
        journal.append_transfer_event(p.release, |seq| result(true, p, scope, seq, Err(reason)))?;
        Ok(())
    }

    fn uncertain(&self, report: &SyncSender<TransferFault>, scope: Scope, cause: Failure) -> Errno {
        let _ = report.try_send(TransferFault {
            scope,
            number: self.pending.number,
            cause,
        });
        Errno::EIO
    }
}

impl ShellFiles {
    pub(in crate::shell_transport) fn visit_output(
        &mut self,
        index: usize,
        store: &mut ContentResourceStore,
        now: Instant,
        ms: u64,
        restricted: bool,
    ) -> Result<Option<Step>, Errno> {
        let owner = self.output_transfer.as_mut().ok_or(Errno::ESTALE)?;
        let source = &mut owner.sources[index];
        let Some(held) = source.held.as_mut() else {
            return Ok(None);
        };
        let dest = &mut source.destinations[held.pending.index];
        let scope = dest.scope;
        let Phase::Waiting(ticket, place) = &held.phase else {
            #[cfg(feature = "test-support")]
            if owner.probe.held[index] {
                return if now < held.deadline {
                    Ok(Some(Step::Waiting))
                } else {
                    Err(held.uncertain(&owner.report, scope, Failure::Deadline))
                };
            }
            return dest
                .rx
                .read(store, scope, now)
                .map(Some)
                .map_err(|cause| held.uncertain(&owner.report, scope, cause));
        };
        let bindings = self.bindings.as_mut().ok_or(Errno::ESTALE)?;
        let discovery = self.discovery.as_ref().ok_or(Errno::ESTALE)?;
        let eligible =
            !restricted && now < held.deadline && current(bindings, discovery, held.target);
        #[cfg(feature = "test-support")]
        let supplied = eligible && owner.cancel_waiting == Some(index);
        #[cfg(feature = "test-support")]
        let eligible = eligible && !supplied;
        if eligible {
            match dest
                .rx
                .issue_output(store, bindings, held.target, ticket, now, ms)
            {
                Ok((request, loan)) => {
                    self.journal.append_transfer_event(*place, |seq| {
                        result(true, &held.pending, scope, seq, Ok(request))
                    })?;
                    held.phase = Phase::Copying(loan);
                    held.deadline = now + LIMIT;
                    dest.rx
                        .input
                        .dispatch_pull(scope)
                        .map_err(|cause| held.uncertain(&owner.report, scope, cause))?;
                    return Ok(Some(Step::Progress));
                }
                // A reader wake or the queue deadline will retry the loan.
                Err(Failure::Busy) => return Ok(Some(Step::Waiting)),
                Err(Failure::Budget | Failure::Deadline) => {}
                Err(_) => return Err(Errno::ESTALE),
            }
        }
        let loan = dest
            .rx
            .cancel_output(store, ticket)
            .map_err(|_| Errno::ESTALE)?;
        self.journal.release_reservation(*place);
        held.terminal(&mut self.journal, scope, ContentReason::Cancelled, None)?;
        bindings.settle_loan(loan).map_err(|_| Errno::ESTALE)?;
        #[cfg(feature = "test-support")]
        {
            owner.probe.settled[index] += 1;
            if supplied {
                owner.cancel_waiting = None;
                owner.probe.cancelled[index] += 1;
            }
        }
        dest.baseline = None;
        source.held = None;
        Ok(None)
    }

    /// The wire owner has checked the protected admission again since the
    /// helper acknowledged completion. A withdrawn target cannot publish.
    pub(in crate::shell_transport) fn finish_output(
        &mut self,
        index: usize,
        store: &mut ContentResourceStore,
    ) -> Result<(), Errno> {
        let owner = self.output_transfer.as_mut().ok_or(Errno::ESTALE)?;
        let source = &mut owner.sources[index];
        let held = source.held.as_ref().ok_or(Errno::ESTALE)?;
        let Phase::Copying(loan) = held.phase else {
            return Err(Errno::ESTALE);
        };
        let bindings = self.bindings.as_mut().ok_or(Errno::ESTALE)?;
        let discovery = self.discovery.as_ref().ok_or(Errno::ESTALE)?;
        let dest = &mut source.destinations[held.pending.index];
        let scope = dest.scope;
        let reason = if current(bindings, discovery, held.target) {
            dest.rx
                .publish(store, scope)
                .map_err(|cause| held.uncertain(&owner.report, scope, cause))?;
            dest.baseline = Some(held.target);
            ContentReason::None
        } else {
            dest.rx
                .discard_panel_copy(store)
                .map_err(|cause| held.uncertain(&owner.report, scope, cause))?;
            dest.baseline = None;
            ContentReason::Cancelled
        };
        held.terminal(&mut self.journal, scope, reason, Some(store))?;
        bindings.settle_loan(loan).map_err(|_| Errno::ESTALE)?;
        #[cfg(feature = "test-support")]
        {
            owner.probe.settled[index] += 1;
        }
        source.held = None;
        Ok(())
    }
}
