use super::*;
mod activation;
mod deadlines;
pub use activation::{NativeLauncherActivationDecision, NativeLauncherActivationEligibility};
mod state;
pub(in crate::shell_transport) use state::NativeControl;
pub(crate) use state::NativePresented;
use state::{AcceptIntent, InputReceipt};

impl NativeControl {
    fn revoke_issued_accepts(&mut self) {
        for receipt in &mut self.inputs {
            if receipt.is_some_and(|v| v.kind == NativeLauncherInputKind::Accept) {
                *receipt = None;
            }
        }
    }
}

impl super::super::ShellTransportConnection<'_> {
    /// Withdraw Enter authority across a security transition, including
    /// an intent waiting for repaint. Preserve edits and admitted outcomes.
    pub fn revoke_native_launcher_accepts(&mut self) {
        self.state.native_control.accept = None;
        self.state.native_control.revoke_issued_accepts();
    }
}

impl ShellComponentTransport {
    /// Admits one native launcher control record under this role's credit
    /// size. Nothing changes on refusal.
    fn native_control_record(
        &self,
        transaction: TransactionId,
        record: ShellNativeLauncherRecord,
    ) -> Result<super::super::outbound::Admitted, ShellTransportError> {
        self.admit_record(
            super::super::outbound::OutboundRecord::NativeLauncher(transaction, record),
            super::super::control_budget::Class::Control {
                limit: self.control_record_bytes(),
                oversize: ShellTransportError::ContentQueueSaturated,
            },
        )
    }

    fn native_input_slot(&self) -> Option<usize> {
        let maximum = (self.content_limits.as_ref()?.max_pending_actions as usize)
            .saturating_sub(self.action_cancellations.len());
        self.native_control.slot(maximum)
    }

    /// Caller supplies the exact current state to candidate intake; incoming
    /// client bytes never select the authoritative issued revision.
    pub fn native_launcher_state(&self) -> Option<(NativeLauncherOpening, u64)> {
        self.native_control.active().then(|| {
            (
                self.native_control.opening.expect("active opening"),
                self.native_control.revision,
            )
        })
    }
    /// Exact opening whose activation outcome records queue admission. This is
    /// not worker verification or process execution; Session may dismiss its UI
    /// without revoking the connection's admitted launch payload.
    pub fn native_launcher_admitted_opening(&self) -> Option<NativeLauncherOpening> {
        (self.native_control.active() && self.native_control.launch_admitted)
            .then_some(self.native_control.opening)
            .flatten()
    }
    /// Exact Closed already transferred to the owned FIFO. This is not peer
    /// receipt, pixel removal, resource settlement or permission to reopen.
    pub fn native_launcher_closed_opening(&self) -> Option<NativeLauncherOpening> {
        self.native_control
            .opening
            .is_none()
            .then_some(self.native_control.closed)
            .flatten()
    }

    pub fn native_launcher_focus(&self) -> Option<NativeLauncherBinding> {
        let focus = self.native_control.focus?;
        let shown = self.native_control.presented?;
        (self.native_control.active()
            && !self.native_control.launch_admitted
            && focus.grant == shown.grant
            && focus.output == shown.output
            && focus.allocation == shown.allocation
            && focus.candidate_generation == shown.candidate_generation
            && focus.presentation_epoch == shown.presentation_epoch
            && focus.interaction_generation == shown.interaction_generation
            && focus.opening == shown.content.opening
            && focus.catalog_generation == shown.content.catalog_generation
            && focus.state_revision == shown.content.state_revision)
            .then_some(focus)
    }

    /// Only a successful actual candidate Presented transition can populate the
    /// source observed here. Prepared and arbitrary caller bindings cannot do so.
    pub fn install_native_launcher_focus(
        &mut self,
        epochs: &mut crate::ContentEpochRegistry,
        transaction: TransactionId,
    ) -> Result<NativeLauncherBinding, ShellTransportError> {
        self.require_native_launcher(epochs)?;
        if self.native_control.launch_admitted {
            return Err(ShellTransportError::WrongActivation);
        }
        let (opening, revision) = self
            .native_launcher_state()
            .ok_or(ShellTransportError::WrongCandidate)?;
        let shown = self
            .native_control
            .presented
            .ok_or(ShellTransportError::WrongCandidate)?;
        if shown.grant != opening.grant
            || shown.output != opening.output
            || shown.content.opening != opening.opening
            || shown.content.catalog_generation != opening.catalog_generation
            || shown.content.state_revision != revision
        {
            return Err(ShellTransportError::WrongCandidate);
        }
        if let Some(focus) = self.native_control.focus
            && focus.candidate_generation == shown.candidate_generation
            && focus.presentation_epoch == shown.presentation_epoch
        {
            self.flush_native_accept(epochs)?;
            return Ok(focus);
        }
        // The matching Presented outcome must own its FIFO position first.
        self.flush_content_candidate_events(epochs)?;
        let lease = self.native_control.next_lease;
        let next_lease = lease
            .checked_add(1)
            .ok_or(ShellTransportError::WrongActivation)?;
        let focus = NativeLauncherBinding {
            grant: shown.grant,
            opening: opening.opening,
            output: shown.output,
            allocation: shown.allocation,
            catalog_generation: shown.content.catalog_generation,
            candidate_generation: shown.candidate_generation,
            presentation_epoch: shown.presentation_epoch,
            interaction_generation: shown.interaction_generation,
            state_revision: shown.content.state_revision,
            focus_lease: lease,
        };
        let focus_record =
            self.native_control_record(transaction, ShellNativeLauncherRecord::Focus(focus))?;
        let revoke = self
            .native_control
            .focus
            .map(|binding| {
                self.native_control_record(
                    transaction,
                    ShellNativeLauncherRecord::FocusRevoked(NativeLauncherFocusRevoked {
                        binding,
                        reason: ContentReason::Stale as u16,
                    }),
                )
            })
            .transpose()?;
        // New Focus plus its future revocation; old revocation transfers its
        // already charged credit. No I/O between this check and final transfer.
        if !self.control_capacity_available(epochs, 2) {
            return Err(ShellTransportError::ContentQueueSaturated);
        }
        if let Some(revoke) = revoke {
            self.transfer_record(revoke);
        }
        self.transfer_record(focus_record);
        self.native_control.focus = Some(focus);
        self.native_control.next_lease = next_lease;
        // A fresh lease supersedes every previously issued Accept.
        self.native_control.revoke_issued_accepts();
        self.flush_native_accept(epochs)?;
        Ok(focus)
    }

    /// None retains one Enter intent for the exact issued revision. It owns an
    /// output credit but no fabricated Presented identity; later edits cancel it.
    pub fn issue_native_launcher_input(
        &mut self,
        epochs: &mut crate::ContentEpochRegistry,
        expected: NativeLauncherBinding,
        transaction: TransactionId,
        kind: NativeLauncherInputKind,
        text: &str,
        issued_mono_usec: u64,
    ) -> Result<Option<NativeLauncherEvent>, ShellTransportError> {
        self.require_native_launcher(epochs)?;
        let (_, revision) = self
            .native_launcher_state()
            .ok_or(ShellTransportError::WrongActivation)?;
        let focus = self
            .native_launcher_focus()
            .ok_or(ShellTransportError::WrongActivation)?;
        if focus != expected {
            return Err(ShellTransportError::WrongActivation);
        }
        if (kind == NativeLauncherInputKind::Text
            && (text.is_empty()
                || !sophia_protocol::shell_launcher_text_valid(
                    text,
                    SOPHIA_SHELL_NATIVE_LAUNCHER_MAX_TEXT_BYTES,
                )))
            || (kind != NativeLauncherInputKind::Text && !text.is_empty())
        {
            return Err(ShellTransportError::WrongContentRecord);
        }
        if !transaction.is_valid()
            || issued_mono_usec == 0
            || issued_mono_usec < self.native_control.last_issued
            || issued_mono_usec < self.native_control.last_service
        {
            return Err(ShellTransportError::WrongActivation);
        }
        let opening = self.native_control.opening.expect("active opening");
        if self.service_native_launcher_deadlines(epochs, opening, transaction, issued_mono_usec)? {
            return Err(ShellTransportError::WrongActivation);
        }
        if kind == NativeLauncherInputKind::Accept && focus.state_revision != revision {
            if !text.is_empty()
                || self.native_control.accept.is_some()
                || self.native_input_slot().is_none()
            {
                return Err(ShellTransportError::WrongActivation);
            }
            if !self.control_capacity_available(epochs, 1) {
                return Err(ShellTransportError::ContentQueueSaturated);
            }
            self.native_control.accept = Some(AcceptIntent {
                transaction,
                revision,
                issued: issued_mono_usec,
            });
            self.native_control.last_issued = issued_mono_usec;
            return Ok(None);
        }
        self.queue_native_input(epochs, transaction, kind, text, issued_mono_usec, false)
            .map(Some)
    }

    fn queue_native_input(
        &mut self,
        epochs: &crate::ContentEpochRegistry,
        transaction: TransactionId,
        kind: NativeLauncherInputKind,
        text: &str,
        issued: u64,
        transfer: bool,
    ) -> Result<NativeLauncherEvent, ShellTransportError> {
        let focus = self
            .native_control
            .focus
            .ok_or(ShellTransportError::WrongActivation)?;
        if kind == NativeLauncherInputKind::Accept
            && self
                .native_control
                .presented
                .is_none_or(|shown| shown.content.selected == 0)
        {
            return Err(ShellTransportError::WrongActivation);
        }
        let slot = self
            .native_input_slot()
            .ok_or(ShellTransportError::ContentQueueSaturated)?;
        let revision = if kind == NativeLauncherInputKind::Accept {
            self.native_control.revision
        } else {
            self.native_control
                .revision
                .checked_add(1)
                .ok_or(ShellTransportError::WrongActivation)?
        };
        let next_event = self
            .native_control
            .next_event
            .checked_add(1)
            .ok_or(ShellTransportError::WrongActivation)?;
        let event = NativeLauncherEvent {
            binding: focus,
            event_id: self.native_control.next_event,
            state_revision: revision,
        };
        let record = ShellNativeLauncherRecord::Input(NativeLauncherInput {
            event,
            issued_mono_usec: issued,
            kind,
            text: text.to_owned(),
        });
        if self.content_limits.is_none() {
            return Err(ShellTransportError::WrongContentRecord);
        }
        // Check the record's text bound and the credit's size before custody.
        let admitted = self.native_control_record(transaction, record)?;
        if !self.record_capacity_available(epochs, admitted.charge, true, transfer) {
            return Err(ShellTransportError::ContentQueueSaturated);
        }
        self.transfer_record(admitted);
        self.native_control.inputs[slot] = Some(InputReceipt {
            event,
            kind,
            ack: None,
            ack_started: issued.max(self.native_control.last_service),
            activation_attempted: false,
        });
        self.native_control.next_event = next_event;
        self.native_control.revision = revision;
        self.native_control.last_issued = issued;
        // An unsent Enter intent is invalidated by an actual subsequent edit.
        self.native_control.accept = None;
        Ok(event)
    }

    pub(in crate::shell_transport) fn flush_native_accept(
        &mut self,
        epochs: &crate::ContentEpochRegistry,
    ) -> Result<(), ShellTransportError> {
        let Some(intent) = self.native_control.accept else {
            return Ok(());
        };
        if !self.native_control.active() {
            return Ok(());
        }
        if self.native_control.revision != intent.revision {
            return Err(ShellTransportError::WrongActivation);
        }
        if self
            .native_control
            .focus
            .is_some_and(|v| v.state_revision == intent.revision)
        {
            if self
                .native_control
                .presented
                .is_some_and(|shown| shown.content.selected == 0)
            {
                self.native_control.accept = None;
                return Ok(());
            }
            self.queue_native_input(
                epochs,
                intent.transaction,
                NativeLauncherInputKind::Accept,
                "",
                intent.issued,
                true,
            )?;
        }
        Ok(())
    }

    /// A stale/mismatching ACK is observable but cannot mutate another event.
    /// A consumed Accept remains owned for independent launch admission.
    pub fn poll_native_launcher_input_ack(
        &mut self,
        epochs: &mut crate::ContentEpochRegistry,
    ) -> Result<Option<(TransactionId, NativeLauncherInputAck, bool)>, ShellTransportError> {
        self.require_native_launcher(epochs)?;
        self.poll_io(epochs)?;
        self.take_native_launcher_input_ack()
    }

    pub(in crate::shell_transport::native_launcher) fn take_native_launcher_input_ack(
        &mut self,
    ) -> Result<Option<(TransactionId, NativeLauncherInputAck, bool)>, ShellTransportError> {
        let Some((transaction, ack)) = self.peek_native_input_ack()? else {
            return self.nothing_inbound();
        };
        if Some(ack.event.binding.grant) != self.content_grant {
            return Err(ShellTransportError::WrongContentGrant);
        }
        let found = self
            .native_control
            .inputs
            .iter()
            .position(|v| v.is_some_and(|v| v.event == ack.event && v.ack.is_none()));
        if let Some(found_index) = found {
            let input = self.native_control.inputs[found_index]
                .as_mut()
                .expect("exact receipt");
            if input.kind == NativeLauncherInputKind::Accept {
                input.ack = Some(ack.disposition);
            } else {
                self.native_control.inputs[found_index] = None;
            }
        }
        self.take_native_input_ack();
        Ok(Some((transaction, ack, found.is_some())))
    }

    /// Disarm immediately; retain exact revocation/Closed obligations if their
    /// FIFO transfer is temporarily refused. Closing never disposes pixel owners.
    pub fn close_native_launcher(
        &mut self,
        epochs: &mut crate::ContentEpochRegistry,
        expected: NativeLauncherOpening,
        transaction: TransactionId,
        reason: ContentReason,
    ) -> Result<(), ShellTransportError> {
        self.require_native_launcher(epochs)?;
        let opening = self
            .native_control
            .opening
            .ok_or(ShellTransportError::WrongActivation)?;
        if opening != expected {
            return Err(ShellTransportError::WrongActivation);
        }
        self.native_control_record(
            transaction,
            ShellNativeLauncherRecord::Closed(NativeLauncherClosed {
                grant: opening.grant,
                opening: opening.opening,
                reason: reason as u16,
            }),
        )?;
        if let Some(recorded) = self.native_control.closing
            && recorded != (transaction, reason as u16)
        {
            return Err(ShellTransportError::WrongActivation);
        }
        self.native_control.closing = Some((transaction, reason as u16));
        #[cfg(all(
            feature = "native-pixel-pull",
            target_os = "linux",
            target_arch = "x86_64"
        ))]
        if let Some(wire) = self.wire.as_mut() {
            wire.park_launcher(opening.opening);
        }
        self.flush_native_close(epochs)
    }

    pub(in crate::shell_transport) fn flush_native_close(
        &mut self,
        epochs: &mut crate::ContentEpochRegistry,
    ) -> Result<(), ShellTransportError> {
        let Some((tx, reason)) = self.native_control.closing else {
            return Ok(());
        };
        let opening = self
            .native_control
            .opening
            .ok_or(ShellTransportError::WrongActivation)?;
        let closed = self.native_control_record(
            tx,
            ShellNativeLauncherRecord::Closed(NativeLauncherClosed {
                grant: opening.grant,
                opening: opening.opening,
                reason,
            }),
        )?;
        let revoked = self
            .native_control
            .focus
            .map(|binding| {
                self.native_control_record(
                    tx,
                    ShellNativeLauncherRecord::FocusRevoked(NativeLauncherFocusRevoked {
                        binding,
                        reason,
                    }),
                )
            })
            .transpose()?;
        if !self.control_capacity_available(epochs, 0) {
            return Ok(());
        }
        epochs
            .allocations_mut(self.store_grant)
            .ok_or(ShellTransportError::MissingCapability)?
            .close_native_proposals(opening)?;
        self.flush_content_allocation_events(epochs)?;
        epochs
            .active_candidates_mut(self.store_grant)
            .ok_or(ShellTransportError::MissingCapability)?
            .close_native_opening(opening)?;
        self.flush_content_candidate_events(epochs)?;
        if let Some(revoked) = revoked {
            self.transfer_record(revoked);
        }
        self.transfer_record(closed);
        self.native_control.clear_opening();
        Ok(())
    }
}
