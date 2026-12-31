use super::LiveMetadataShell;
use crate::session_lock::SessionLockState;
use crate::shell_indicator_projection::{indicator_contents_match, indicator_snapshot_on};
use sophia_protocol::{OutputId, ShellIndicatorSnapshot};
use sophia_runtime::ShellTransportError;

impl LiveMetadataShell {
    /// Republish the indicator set the Engine already holds, plus which output
    /// the user is actually on.
    ///
    /// The active output is carried explicitly because it cannot be inferred
    /// from the indicators: an output that is focused while holding no window
    /// contributes a status and no entries, and that is exactly the case a bar
    /// has to show. It is sourced from committed public policy rather than the
    /// startup activation plan, which records a topology fact rather than live
    /// focus.
    pub(in crate::live_session) fn service_indicators(
        &mut self,
        publication: Option<&sophia_engine::PolicyIndicatorPublication>,
        active_output: Option<OutputId>,
        lock: &SessionLockState,
    ) -> Result<(), Box<dyn std::error::Error>> {
        if !self.connected {
            return Ok(());
        }
        let next = &mut self.next_transaction;
        self.indicators.service_publication(
            &mut self.transport.connection(),
            publication,
            active_output,
            None,
            self.content.input_requested(),
            lock,
            &mut || super::take_shell_transaction(next),
        )
    }
}

impl LiveIndicatorState {
    /// With ordinary input disabled there is no issued action to revoke at a
    /// lock. The set then carries this connection's own count, and the first
    /// set committed since the latest lock began opens an activation interval.
    /// `only` limits the set to the one output this shell is served on.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn service_publication(
        &mut self,
        transport: &mut sophia_runtime::ShellTransportConnection<'_>,
        publication: Option<&sophia_engine::PolicyIndicatorPublication>,
        active_output: Option<OutputId>,
        only: Option<OutputId>,
        input_enabled: bool,
        lock: &SessionLockState,
        transaction: &mut dyn FnMut() -> Result<
            sophia_protocol::TransactionId,
            Box<dyn std::error::Error>,
        >,
    ) -> Result<(), Box<dyn std::error::Error>> {
        if !transport.supports_indicators() {
            return Ok(());
        }
        let Some(publication) = publication else {
            transport.withdraw_indicators();
            return Ok(());
        };
        transport.poll_io()?;
        let active_output = active_output.filter(|&active| only.is_none_or(|only| only == active));

        let direct = !input_enabled && transport.supports_indicator_activation();
        let opening = direct
            && lock.cover_epoch().is_none()
            && transport.indicator_interval() != Some(lock.last_lock_epoch());
        let last = self.last_published.as_ref();
        let same_set = !opening
            && last.is_some_and(|last| {
                last.connection_epoch == transport.connection_epoch()
                    && self.policy_generation == publication.generation
                    && indicator_contents_match(last, publication, only)
            });
        // Republishing an unchanged set would wake a shell for nothing on every
        // committed frame.
        if same_set && last.is_some_and(|last| last.active_output == active_output) {
            transport.withdraw_indicators();
            return Ok(());
        }

        let mut snapshot = indicator_snapshot_on(
            publication,
            active_output,
            transport.connection_epoch(),
            only,
        );
        if direct {
            snapshot.generation = match last {
                None => 1,
                Some(last) if same_set => last.generation,
                Some(last) => last
                    .generation
                    .checked_add(1)
                    .ok_or("indicator generation exhausted on this connection")?,
            };
        }

        let tx = transaction()?;
        match transport.publish_indicators(tx, &snapshot) {
            // Nothing changed: a later pass commits the set current then, and
            // an owed opening keeps its interval closed. The transport's stall
            // limit covers the set until it is published or withdrawn.
            Err(ShellTransportError::ActivationQueueSaturated) => return Ok(()),
            result => result?,
        }
        if opening {
            transport.open_indicator_interval(lock.last_lock_epoch());
        }
        self.policy_generation = publication.generation;
        self.last_published = Some(snapshot);
        // Evidence of the exact enqueued publication, not peer consumption.
        // Repeat publications may share a generation when only focus moves;
        // the indicator identities and state must still agree for that revision.
        let published = self.last_published.as_ref().expect("just retained");
        for indicator in &published.indicators {
            crate::session_println!(
                "sophia_shell_indicator_state schema=1 connection_epoch={} indicator_generation={} output={} indicator={} action={} slot={} state_bits={} entries={}",
                published.connection_epoch,
                published.generation,
                indicator.output.raw(),
                indicator.indicator,
                indicator.action,
                indicator.slot,
                indicator.state_bits,
                published.indicators.len(),
            );
        }
        Ok(())
    }
}

#[derive(Debug)]
pub(in crate::live_session) enum IndicatorServiceError {
    Poll(Box<dyn std::error::Error>),
    Completion(Box<dyn std::error::Error>),
}

impl LiveMetadataShell {
    pub(in crate::live_session) fn service_indicator_activation(
        &mut self,
        lock: &SessionLockState,
        admit: impl FnOnce(
            sophia_protocol::WmActionId,
            OutputId,
        ) -> Result<
            crate::live_session::LiveIndicatorAdmissionResult,
            Box<dyn std::error::Error>,
        >,
    ) -> Result<bool, IndicatorServiceError> {
        if !self.connected || !self.transport.supports_indicator_activation() {
            return Ok(false);
        }
        self.content.service_indicator_request(
            &mut self.transport.connection(),
            &mut self.indicators,
            lock,
            admit,
        )
    }
}

impl LiveIndicatorState {
    pub(in crate::live_session) fn poll_request(
        &mut self,
        transport: &mut sophia_runtime::ShellTransportConnection<'_>,
        input_enabled: bool,
        lock: &SessionLockState,
    ) -> Result<Option<LiveIndicatorActivationRequest>, Box<dyn std::error::Error>> {
        // Indicator activation is optional for content peers. The transport
        // correctly rejects polling an unnegotiated feature; skip that service.
        if !transport.supports_indicator_activation() {
            return Ok(None);
        }
        let Some((transaction, activation)) = transport.poll_indicator_activation()? else {
            return Ok(None);
        };
        // An interval opens only for the latest lock epoch, so this one compare
        // also refuses while the opening set is still owed.
        let refused = lock.cover_epoch().is_some()
            || (!input_enabled
                && transport.polled_indicator_interval() != Some(lock.last_lock_epoch()));
        let mut status = if refused {
            sophia_protocol::ShellIndicatorActivationStatus::Stale
        } else {
            classify_indicator_activation(self.last_published.as_ref(), &activation)
        };
        // A lock refusal spends a direct event whatever it named, so that the
        // same event cannot be sent again after unlock.
        if refused && !input_enabled {
            self.direct_event_high_water = self.direct_event_high_water.max(activation.event_id);
        }
        if status == sophia_protocol::ShellIndicatorActivationStatus::Accepted && !input_enabled {
            if activation.event_id <= self.direct_event_high_water {
                status = sophia_protocol::ShellIndicatorActivationStatus::Stale;
            } else {
                self.direct_event_high_water = activation.event_id;
            }
        }
        Ok(Some(LiveIndicatorActivationRequest {
            transaction,
            activation,
            status,
        }))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::live_session) struct LiveIndicatorActivationRequest {
    pub(in crate::live_session) transaction: sophia_protocol::TransactionId,
    pub(in crate::live_session) activation: sophia_protocol::ShellIndicatorActivation,
    pub(in crate::live_session) status: sophia_protocol::ShellIndicatorActivationStatus,
}

/// Decide what an activation is worth against the set the shell was last sent.
///
/// Split out from the transport so it can be exercised directly: these are the
/// paths that decide whether a click reaches policy, and they should not be
/// reachable only through a socket.
pub(in crate::live_session) fn classify_indicator_activation(
    published: Option<&ShellIndicatorSnapshot>,
    activation: &sophia_protocol::ShellIndicatorActivation,
) -> sophia_protocol::ShellIndicatorActivationStatus {
    use sophia_protocol::ShellIndicatorActivationStatus as Status;
    let Some(snapshot) = published else {
        return Status::Stale;
    };
    // The shell must have been looking at the same screen the session was. A
    // pill clicked against a replaced set points at a view that may have moved.
    if snapshot.connection_epoch != activation.connection_epoch
        || snapshot.generation != activation.snapshot_generation
    {
        return Status::Stale;
    }
    let Some(indicator) = snapshot.indicators.iter().find(|indicator| {
        indicator.output == activation.output
            && indicator.indicator == activation.indicator
            && indicator.action == activation.action
    }) else {
        return Status::Unknown;
    };
    // A pill published without an action is not activatable, and zero is how
    // that is spelled. Honouring it would invent authority the publication
    // never granted.
    if indicator.action == 0 {
        return Status::Unauthorized;
    }
    Status::Accepted
}

#[derive(Default)]
pub(in crate::live_session) struct LiveIndicatorState {
    pub(in crate::live_session) last_published: Option<ShellIndicatorSnapshot>,
    /// The policy generation `last_published` was made from.
    policy_generation: u64,
    direct_event_high_water: u64,
}
