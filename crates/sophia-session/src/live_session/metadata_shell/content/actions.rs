#[path = "actions/catalog.rs"]
mod catalog;
#[path = "actions/dismissal.rs"]
mod dismissal;
#[path = "actions/native_launcher.rs"]
mod native_launcher;
#[cfg(feature = "experimental-target-pointer")]
#[path = "actions/pointer.rs"]
pub(in crate::live_session::metadata_shell) mod pointer;
pub use native_launcher::NativeLauncherActionService;
use sophia_engine::PresentedContentTarget;
use sophia_portal::notices;
use sophia_protocol::{
    ContentAction, ContentActionAck, ContentReason, ShellIndicatorActivation, TransactionId,
};
use sophia_runtime::{ShellTransportConnection, ShellTransportError};
use std::sync::{Arc, Weak};

const ACTION_ACTIVATE: u16 = 1;
const ACTION_CANCEL: u16 = 3;
const ACK_CONSUMED: u16 = 1;
const ACK_REJECTED_STALE: u16 = 2;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum AckState {
    Awaiting,
    Consumed,
    Rejected,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ActivationState {
    Awaiting,
    EffectAdmitted,
    Rejected,
    Revoked,
}

#[derive(Clone, Debug)]
struct PendingAction {
    notification: Option<notices::Action>,
    action: ContentAction,
    target: PresentedContentTarget,
    authority: ActionAuthority,
    deadline_msec: u64,
    ack: AckState,
    activation: ActivationState,
    cancel_sent: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ActionAuthority {
    Discrete,
    Indicator,
    Native(sophia_protocol::NativeLauncherBinding),
    Catalog(u64),
}

#[derive(Debug)]
pub(super) struct ContentActionLedger {
    notices: Option<(Weak<()>, Weak<notices::Desk>)>,
    next_event_id: u64,
    issued_high_water: u64,
    live: Vec<PendingAction>,
    dismissals: Vec<dismissal::PendingDismissal>,
}

// r5 advertises at most sixteen actions and sixteen allocations. Reserve
// independent dismissal obligations even when every wire action slot is full.
const ACTION_CAPACITY: usize = 16;

impl Default for ContentActionLedger {
    fn default() -> Self {
        Self {
            notices: None,
            next_event_id: 1,
            issued_high_water: 0,
            live: Vec::with_capacity(ACTION_CAPACITY),
            dismissals: Vec::with_capacity(ACTION_CAPACITY),
        }
    }
}

impl Clone for ContentActionLedger {
    fn clone(&self) -> Self {
        let mut copy = Self {
            notices: self.notices.clone(),
            next_event_id: self.next_event_id,
            issued_high_water: self.issued_high_water,
            ..Self::default()
        };
        copy.live.extend(self.live.iter().cloned());
        copy.dismissals.extend(self.dismissals.iter().cloned());
        copy
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::live_session) enum LinkedIndicatorAdmission {
    Eligible,
    Stale,
}

impl ContentActionLedger {
    #[cfg(feature = "experimental-output-bindings")]
    pub(super) fn revoke_output(&mut self, output: sophia_protocol::ContentOutputId) {
        for pending in self.live.iter_mut().filter(|p| p.action.output == output) {
            pending.notification = None;
            if pending.activation == ActivationState::Awaiting {
                pending.activation = ActivationState::Revoked;
            }
        }
    }

    #[cfg(feature = "experimental-output-bindings")]
    pub(super) fn cancel_output(
        &mut self,
        output: sophia_protocol::ContentOutputId,
        transport: &mut ShellTransportConnection<'_>,
        transaction: &mut dyn FnMut() -> Result<TransactionId, Box<dyn std::error::Error>>,
    ) -> Result<bool, Box<dyn std::error::Error>> {
        for index in 0..self.live.len() {
            let pending = &self.live[index];
            if pending.action.output == output
                && pending.ack == AckState::Awaiting
                && !pending.cancel_sent
            {
                match self.queue_cancellation(index, transaction()?, transport) {
                    Ok(()) => {}
                    Err(ShellTransportError::ContentQueueSaturated) => return Ok(false),
                    Err(error) => return Err(error.into()),
                }
            }
        }
        self.cancel_output_dismissals(output, transport, transaction)
    }

    // Withdraw authority immediately. Unacknowledged events still own their Cancel credit.
    fn revoke_pending(&mut self) {
        for pending in &mut self.live {
            if pending.activation == ActivationState::Awaiting {
                pending.activation = ActivationState::Revoked;
            }
        }
    }

    pub(super) fn reset(&mut self) {
        self.notices = None;
        self.next_event_id = 1;
        self.issued_high_water = 0;
        self.live.clear();
        self.dismissals.clear();
    }

    pub(super) fn issue(
        &mut self,
        target: PresentedContentTarget,
        now_msec: u64,
        limits: &sophia_protocol::ContentLimits,
        transaction: TransactionId,
        transport: &mut ShellTransportConnection<'_>,
    ) -> Result<Option<u64>, ShellTransportError> {
        let authority = if transport.is_edge_provider() {
            ActionAuthority::Discrete
        } else {
            ActionAuthority::Indicator
        };
        self.issue_bound(target, now_msec, limits, transaction, transport, authority)
    }

    #[allow(clippy::too_many_arguments)]
    fn issue_bound(
        &mut self,
        target: PresentedContentTarget,
        now_msec: u64,
        limits: &sophia_protocol::ContentLimits,
        transaction: TransactionId,
        transport: &mut ShellTransportConnection<'_>,
        authority: ActionAuthority,
    ) -> Result<Option<u64>, ShellTransportError> {
        if self.live.len() + self.dismissals.len() >= limits.max_pending_actions as usize
            || self.live.len() >= self.live.capacity()
            || !transport.content_action_capacity_available()
        {
            return Ok(None);
        }
        self.queue_action(
            target,
            ACTION_ACTIVATE,
            authority,
            now_msec,
            u64::from(limits.action_ack_timeout_ms),
            |action| transport.send_content_action(transaction, action),
        )
        .map(Some)
    }

    // An action issued from a held place has the same identity, timeout,
    // acknowledgement and cancellation path as one admitted on release.
    fn queue_action(
        &mut self,
        target: PresentedContentTarget,
        kind: u16,
        authority: ActionAuthority,
        now_msec: u64,
        timeout: u64,
        send: impl FnOnce(&ContentAction) -> Result<(), ShellTransportError>,
    ) -> Result<u64, ShellTransportError> {
        let event_id = self.next_event_id.max(1);
        let next = event_id
            .checked_add(1)
            .ok_or(ShellTransportError::InvalidConnectionEpoch)?;
        let action = action_from_target(&target, event_id, kind);
        let deadline_msec = now_msec
            .checked_add(timeout)
            .ok_or(ShellTransportError::InvalidConnectionEpoch)?;
        let issued_usec = action_monotonic_usec();
        let notification = self
            .notices
            .as_ref()
            .filter(|(edge, _)| {
                kind == ACTION_ACTIVATE
                    && authority == ActionAuthority::Discrete
                    && edge.strong_count() != 0
            })
            .and_then(|(_, desk)| desk.upgrade())
            .and_then(|desk| {
                desk.action(target.target_id, target.target_generation, target.action_id)
            });
        send(&action)?;
        self.next_event_id = next;
        self.issued_high_water = event_id;
        self.live.push(PendingAction {
            notification,
            action,
            target,
            authority,
            deadline_msec,
            ack: AckState::Awaiting,
            activation: ActivationState::Awaiting,
            cancel_sent: false,
        });
        action_trace(
            "issued",
            &self.live.last().expect("just installed action").action,
            issued_usec,
            0,
        );
        Ok(event_id)
    }

    pub(super) fn service_acks(
        &mut self,
        transport: &mut ShellTransportConnection<'_>,
        now_msec: u64,
        maximum: usize,
    ) -> Result<usize, ShellTransportError> {
        let mut processed = 0;
        while processed < maximum {
            let Some((_, ack)) = transport.poll_content_action_ack()? else {
                break;
            };
            processed += 1;
            self.acknowledge(&ack, now_msec)?;
        }
        self.collect_terminal(now_msec);
        transport.retain_content_action_reservations(|event| {
            self.live
                .iter()
                .any(|pending| pending.action.event_id == event)
                || self
                    .dismissals
                    .iter()
                    .any(|pending| pending.action.event_id == event)
        });
        Ok(processed)
    }

    fn acknowledge(
        &mut self,
        ack: &ContentActionAck,
        now_msec: u64,
    ) -> Result<(), ShellTransportError> {
        if let Some(pending) = self
            .dismissals
            .iter_mut()
            .find(|p| p.notification_sent && p.action.event_id == ack.event_id)
        {
            if ack_matches(ack, &pending.action) && now_msec <= pending.deadline_msec {
                pending.acknowledged = true;
            }
            return Ok(());
        }
        let Some(pending) = self
            .live
            .iter_mut()
            .find(|pending| pending.action.event_id == ack.event_id)
        else {
            return Ok(());
        };
        // An event number is only a lookup key. A different presented identity
        // cannot reject or consume the real event, even when it arrives late.
        if !ack_matches(ack, &pending.action)
            || now_msec > pending.deadline_msec
            || pending.ack != AckState::Awaiting
        {
            return Ok(());
        }
        pending.ack = match ack.disposition {
            ACK_CONSUMED => AckState::Consumed,
            ACK_REJECTED_STALE => AckState::Rejected,
            _ => return Err(ShellTransportError::WrongContentRecord),
        };
        if pending.ack == AckState::Consumed
            && pending.activation == ActivationState::Awaiting
            && !pending.cancel_sent
            && now_msec < pending.deadline_msec
            && let Some(action) = pending.notification.take()
        {
            action.consumed();
        }
        action_trace(
            "acknowledged",
            &pending.action,
            action_monotonic_usec(),
            ack.disposition,
        );
        // Receipt and WM authority are orthogonal; neither ACK outcome can
        // undo an effect already admitted by the WM owner.
        Ok(())
    }

    pub(super) fn indicator_admission(
        &self,
        activation: &ShellIndicatorActivation,
        now_msec: u64,
    ) -> LinkedIndicatorAdmission {
        if activation.event_id == 0 || activation.event_id > self.issued_high_water {
            return LinkedIndicatorAdmission::Stale;
        }
        let Some(pending) = self
            .live
            .iter()
            .find(|pending| pending.action.event_id == activation.event_id)
        else {
            return LinkedIndicatorAdmission::Stale;
        };
        if pending.authority != ActionAuthority::Indicator
            || now_msec > pending.deadline_msec
            || activation.connection_epoch != pending.action.grant.connection_epoch
            || pending.activation != ActivationState::Awaiting
            || activation.output.raw() != pending.action.output.id
            || activation.indicator != pending.action.target_id
            || activation.action != pending.action.action_id
        {
            return LinkedIndicatorAdmission::Stale;
        }
        LinkedIndicatorAdmission::Eligible
    }

    pub(super) fn service_indicator_request(
        &mut self,
        transport: &mut ShellTransportConnection<'_>,
        indicators: &mut super::super::indicators::LiveIndicatorState,
        input_enabled: bool,
        lock: &crate::session_lock::SessionLockState,
        now_msec: u64,
        admit: impl FnOnce(
            sophia_protocol::WmActionId,
            sophia_protocol::OutputId,
        ) -> Result<
            crate::live_session::LiveIndicatorAdmissionResult,
            Box<dyn std::error::Error>,
        >,
    ) -> Result<bool, super::super::indicators::IndicatorServiceError> {
        use super::super::indicators::IndicatorServiceError as Error;
        let Some(request) = indicators
            .poll_request(transport, input_enabled, lock)
            .map_err(Error::Poll)?
        else {
            return Ok(false);
        };
        self.finish_indicator_request(transport, request, input_enabled, now_msec, admit)
            .map_err(Error::Completion)?;
        Ok(true)
    }

    // This is the owner-loop decision sequence, shared with the private
    // roundtrip fixture. Only WM admission is borrowed from its policy owner.
    pub(super) fn finish_indicator_request(
        &mut self,
        transport: &mut ShellTransportConnection<'_>,
        request: super::super::indicators::LiveIndicatorActivationRequest,
        input_enabled: bool,
        now_msec: u64,
        admit: impl FnOnce(
            sophia_protocol::WmActionId,
            sophia_protocol::OutputId,
        ) -> Result<
            crate::live_session::LiveIndicatorAdmissionResult,
            Box<dyn std::error::Error>,
        >,
    ) -> Result<(), Box<dyn std::error::Error>> {
        use crate::live_session::LiveWmRequestAdmission as Admission;
        use sophia_protocol::ShellIndicatorActivationStatus as Status;
        let mut status = request.status;
        let mut reason = 0;
        let mut receipt = None;
        if status == Status::Accepted
            && input_enabled
            && self.indicator_admission(&request.activation, now_msec)
                != LinkedIndicatorAdmission::Eligible
        {
            status = Status::Stale;
            reason = ContentReason::Stale as u16;
        }
        if status == Status::Accepted {
            let result = admit(
                sophia_protocol::WmActionId::from_raw(request.activation.action),
                request.activation.output,
            )?;
            match result.admission {
                Admission::Admitted => self.wm_admitted(request.activation.event_id, now_msec),
                Admission::RejectedCapacity => {
                    self.wm_rejected(request.activation.event_id, now_msec);
                    status = Status::Unknown;
                    reason = ContentReason::Budget as u16;
                }
                Admission::Duplicate => {
                    self.wm_rejected(request.activation.event_id, now_msec);
                    status = Status::Stale;
                    reason = ContentReason::Stale as u16;
                }
            }
            receipt = Some(result);
        }
        // The effect is complete. Only this exact owned response can be retried
        // by the transport; never repeat the admission closure after refusal.
        transport.finish_indicator_activation(
            request.transaction,
            &request.activation,
            status,
            reason,
        )?;
        if let Some(result) = receipt {
            crate::session_println!(
                "sophia_shell_action_cause schema=1 connection_epoch={} event_id={} output={} action={} activation_serial={} policy_connection_epoch={} admission={:?}",
                request.activation.connection_epoch,
                request.activation.event_id,
                request.activation.output.raw(),
                request.activation.action,
                result.activation_serial.unwrap_or(0),
                result.policy_connection_epoch,
                result.admission,
            );
        }
        Ok(())
    }

    pub(super) fn wm_admitted(&mut self, event_id: u64, now_msec: u64) {
        if let Some(pending) = self
            .live
            .iter_mut()
            .find(|pending| pending.action.event_id == event_id)
        {
            pending.activation = ActivationState::EffectAdmitted;
        }
        self.collect_terminal(now_msec);
    }

    pub(super) fn wm_rejected(&mut self, event_id: u64, now_msec: u64) {
        if let Some(pending) = self
            .live
            .iter_mut()
            .find(|pending| pending.action.event_id == event_id)
            && pending.activation != ActivationState::EffectAdmitted
        {
            pending.activation = ActivationState::Rejected;
        }
        self.collect_terminal(now_msec);
    }

    /// Select one cancellation without transferring its obligation out of the
    /// ledger. A refused enqueue can retry the same identity and reserved credit.
    fn next_cancellation<'a>(
        &mut self,
        presented: impl IntoIterator<Item = &'a sophia_engine::PresentedContentBinding> + Clone,
        now_msec: u64,
    ) -> Option<usize> {
        self.collect_terminal(now_msec);
        for (index, pending) in self.live.iter_mut().enumerate() {
            let expired = now_msec >= pending.deadline_msec;
            let current = presented.clone().into_iter().any(|binding| {
                binding.targets.iter().any(|target| {
                    binding.authority_current
                        && sophia_engine::content_target_continues(target, &pending.target)
                })
            });
            if !expired
                && pending.activation != ActivationState::Revoked
                && (pending.activation == ActivationState::EffectAdmitted || current)
            {
                continue;
            }
            if pending.ack == AckState::Awaiting && !pending.cancel_sent {
                return Some(index);
            }
            if pending.activation != ActivationState::EffectAdmitted {
                pending.activation = ActivationState::Rejected;
            }
        }
        None
    }

    fn queue_cancellation(
        &mut self,
        index: usize,
        transaction: TransactionId,
        transport: &mut ShellTransportConnection<'_>,
    ) -> Result<(), ShellTransportError> {
        let pending = &self.live[index];
        let cancellation =
            action_from_target(&pending.target, pending.action.event_id, ACTION_CANCEL);
        transport.send_content_action(transaction, &cancellation)?;
        // Index and ownership were validated before enqueue. No allocation,
        // callback or fallible operation intervenes after FIFO ownership.
        self.cancellation_queued(index);
        Ok(())
    }

    fn cancellation_queued(&mut self, index: usize) {
        let pending = &mut self.live[index];
        pending.cancel_sent = true;
        if pending.activation != ActivationState::EffectAdmitted {
            pending.activation = ActivationState::Rejected;
        }
    }

    pub(super) fn expire(&mut self, now_msec: u64) {
        for pending in self.live.iter_mut() {
            if now_msec >= pending.deadline_msec
                && pending.activation != ActivationState::EffectAdmitted
            {
                pending.activation = ActivationState::Rejected;
            }
        }
        self.collect_terminal(now_msec);
    }

    fn collect_terminal(&mut self, now_msec: u64) {
        self.live.retain(|pending| {
            // Cancel itself has no ACK. Until its FIFO transfer, even an
            // expired event still owns the reserved cancellation response.
            if pending.cancel_sent {
                return false;
            }
            if pending.ack == AckState::Awaiting {
                return true;
            }
            // An edge action has no linked WM effect to wait for after its exact ACK.
            pending.authority != ActionAuthority::Discrete
                && now_msec < pending.deadline_msec
                && pending.activation == ActivationState::Awaiting
        });
    }
}

fn action_from_target(target: &PresentedContentTarget, event_id: u64, kind: u16) -> ContentAction {
    ContentAction {
        grant: target.grant,
        output: target.output,
        candidate_generation: target.candidate_generation,
        presentation_epoch: target.presentation_epoch,
        interaction_generation: target.interaction_generation,
        allocation: target.allocation,
        target_id: target.target_id,
        target_generation: target.target_generation,
        action_id: target.action_id,
        event_id,
        kind,
        reason: ContentReason::None as u16,
    }
}

fn ack_matches(ack: &ContentActionAck, action: &ContentAction) -> bool {
    ack.grant == action.grant
        && ack.output == action.output
        && ack.candidate_generation == action.candidate_generation
        && ack.presentation_epoch == action.presentation_epoch
        && ack.interaction_generation == action.interaction_generation
        && ack.allocation == action.allocation
        && ack.target_id == action.target_id
        && ack.target_generation == action.target_generation
        && ack.action_id == action.action_id
        && ack.event_id == action.event_id
}

impl super::super::LiveMetadataShell {
    pub(in crate::live_session) fn revoke_pending_actions(&mut self) {
        self.content.revoke_pending_actions();
    }

    pub(in crate::live_session) fn issue_content_activation(
        &mut self,
        target: PresentedContentTarget,
        runtime: &sophia_backend_live::LiveProductionVisualRuntime,
    ) -> Result<Option<u64>, Box<dyn std::error::Error>> {
        if !super::super::current_content_target(runtime, &target) {
            return Ok(None);
        }
        let next = &mut self.next_transaction;
        self.content.issue_presented_activation(
            &mut self.transport.connection(),
            target,
            runtime,
            &mut || super::super::take_shell_transaction(next),
        )
    }

    pub(in crate::live_session) fn service_content_actions(
        &mut self,
        presented: &[sophia_engine::PresentedContentBinding],
    ) -> Result<usize, Box<dyn std::error::Error>> {
        let next = &mut self.next_transaction;
        self.content
            .service_actions(&mut self.transport.connection(), presented, &mut || {
                super::super::take_shell_transaction(next)
            })
    }
}

impl super::LiveContentSession {
    pub(in crate::live_session::metadata_shell) fn bind_notifications(
        &mut self,
        edge: &Arc<()>,
        desk: &Arc<notices::Desk>,
    ) {
        self.actions.notices = Some((Arc::downgrade(edge), Arc::downgrade(desk)));
    }

    pub(in crate::live_session::metadata_shell) fn revoke_pending_actions(&mut self) {
        self.actions.revoke_pending();
    }

    pub(in crate::live_session::metadata_shell) fn issue_presented_activation(
        &mut self,
        transport: &mut ShellTransportConnection<'_>,
        target: PresentedContentTarget,
        runtime: &sophia_backend_live::LiveProductionVisualRuntime,
        transaction: &mut dyn FnMut() -> Result<TransactionId, Box<dyn std::error::Error>>,
    ) -> Result<Option<u64>, Box<dyn std::error::Error>> {
        if !self.input_requested || transport.content_grant() != Some(target.grant) {
            return Ok(None);
        }
        #[cfg(feature = "experimental-output-bindings")]
        if self.revoking_outputs.contains(&target.output) {
            return Ok(None);
        }
        // The shared boundary retains Presented-before-Action for every owner.
        while self.observe_presentation(transport, runtime)? {}
        #[cfg(all(
            feature = "experimental-panel-loan",
            target_os = "linux",
            target_pointer_width = "64",
            target_has_atomic = "64"
        ))]
        if self.sheet.as_ref().is_some_and(|s| !s.allows_input()) {
            return Ok(None);
        }
        if !self.presented.get(&target.output).is_some_and(|published| {
            published.grant == target.grant
                && published.candidate_generation == target.candidate_generation
                && published.presentation_epoch == target.presentation_epoch
        }) {
            return Ok(None);
        }
        let now = self.now_msec();
        let limits = transport
            .content_limits()
            .cloned()
            .ok_or("content limits are unavailable")?;
        let catalog = self.presented[&target.output].catalog;
        if catalog.is_some() != transport.supports_persistent_catalog() {
            return Ok(None);
        }
        Ok(match catalog {
            Some(binding) => self.actions.issue_bound(
                target,
                now,
                &limits,
                transaction()?,
                transport,
                ActionAuthority::Catalog(binding.catalog_generation),
            )?,
            None => self
                .actions
                .issue(target, now, &limits, transaction()?, transport)?,
        })
    }

    pub(in crate::live_session::metadata_shell) fn service_actions<'a>(
        &mut self,
        transport: &mut ShellTransportConnection<'_>,
        presented: impl IntoIterator<Item = &'a sophia_engine::PresentedContentBinding> + Clone,
        transaction: &mut dyn FnMut() -> Result<TransactionId, Box<dyn std::error::Error>>,
    ) -> Result<usize, Box<dyn std::error::Error>> {
        if !self.input_requested || transport.content_grant().is_none() {
            return Ok(0);
        }
        let now = self.now_msec();
        let maximum = transport
            .content_limits()
            .map_or(0, |limits| limits.max_frames_per_service_tick as usize);
        // An ACK can already be queued when a replacement reaches scanout.
        // Check the full presented identity before consuming that ACK.
        for pending in &mut self.actions.live {
            if pending.notification.is_some()
                && !presented
                    .clone()
                    .into_iter()
                    .any(|b| b.authority_current && b.targets.contains(&pending.target))
            {
                pending.notification = None;
            }
        }
        let mut processed = self.actions.service_acks(transport, now, maximum)?;
        while let Some(index) = self.actions.next_cancellation(presented.clone(), now) {
            self.actions
                .queue_cancellation(index, transaction()?, transport)?;
            processed = processed.saturating_add(1);
        }
        self.actions.expire(now);
        transport.retain_content_action_reservations(|event| {
            self.actions
                .live
                .iter()
                .any(|pending| pending.action.event_id == event)
                || self
                    .actions
                    .dismissals
                    .iter()
                    .any(|pending| pending.action.event_id == event)
        });
        Ok(processed)
    }
}

#[path = "../../../../tests/support/metadata_shell_content_actions.rs"]
mod tests;

#[cfg(test)]
#[path = "../../../../tests/support/content_actions/transport_tests.rs"]
mod transport_tests;

#[cfg(test)]
#[path = "../../../../tests/support/content_actions/client_roundtrip_tests.rs"]
mod client_roundtrip_tests;

impl super::LiveContentSession {
    pub(in crate::live_session) const fn input_requested(&self) -> bool {
        self.input_requested
    }

    pub(in crate::live_session) fn service_indicator_request(
        &mut self,
        transport: &mut ShellTransportConnection<'_>,
        indicators: &mut super::super::indicators::LiveIndicatorState,
        lock: &crate::session_lock::SessionLockState,
        admit: impl FnOnce(
            sophia_protocol::WmActionId,
            sophia_protocol::OutputId,
        ) -> Result<
            crate::live_session::LiveIndicatorAdmissionResult,
            Box<dyn std::error::Error>,
        >,
    ) -> Result<bool, super::super::indicators::IndicatorServiceError> {
        // One timestamp for this bounded dispatch; ACK service has its own time.
        let now = self.now_msec();
        self.actions.service_indicator_request(
            transport,
            indicators,
            self.input_requested,
            lock,
            now,
            admit,
        )
    }
}

fn action_monotonic_usec() -> u64 {
    let time = rustix::time::clock_gettime(rustix::time::ClockId::Monotonic);
    u64::try_from(time.tv_sec)
        .unwrap_or_default()
        .saturating_mul(1_000_000)
        .saturating_add(u64::try_from(time.tv_nsec).unwrap_or_default() / 1_000)
}

fn action_trace(status: &str, action: &ContentAction, monotonic_usec: u64, disposition: u16) {
    crate::session_println!(
        "sophia_shell_action_receipt schema=1 status={} connection_epoch={} content_grant_epoch={} event_id={} output={} candidate_generation={} presentation_epoch={} target_id={} target_generation={} action={} monotonic_usec={} disposition={}",
        status,
        action.grant.connection_epoch,
        action.grant.content_grant_epoch,
        action.event_id,
        action.output.id,
        action.candidate_generation,
        action.presentation_epoch,
        action.target_id,
        action.target_generation,
        action.action_id,
        monotonic_usec,
        disposition,
    );
}
