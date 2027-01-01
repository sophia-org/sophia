//! Panel service state borrows a connection; it owns no socket or byte registry.
use super::{content::LiveContentSession, indicators::LiveIndicatorState, take_shell_transaction};
use sophia_backend_live::{
    LiveProductionCpuScene, LiveProductionNativeScanout, LiveProductionVisualRuntime,
};
use sophia_engine::{
    HeadlessOutput, PolicyIndicatorPublication, PresentedContentBinding, PresentedContentDismissal,
    PresentedContentTarget,
};
use sophia_protocol::{ContentGrant, OutputId, Rect};
use sophia_runtime::{ShellTransportConnection, ShellTransportError};
use std::time::{Duration, Instant};

type ServiceResult<T> = Result<T, Box<dyn std::error::Error>>;

/// How long a bar may wait for the desktop to publish its output. The
/// handshake before it has the same limit, and running out is an ordinary
/// failure of the attempt, with the slot's spaced retry.
const PLACEMENT_WAIT: Duration = Duration::from_secs(5);

/// Which outputs a panel hears of. Its facts, allocations, indicators, work
/// area and input all follow from this one answer.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Placement {
    Every,
    /// A single-output pull bar is told of no output until it is chosen.
    Waiting {
        since: Option<Instant>,
    },
    /// Chosen once for this launch. It never moves, even if the primary does.
    On(OutputId),
}

/// State for one admitted panel attempt. Call through the Session component
/// owner's exact connection borrow. Reconnect constructs a fresh service; it
/// cannot reuse the prior grant's published targets or transaction identities.
/// Admission, protected process supervision and native cleanup remain with
/// their actual owners. A service error must be handled for this connection.
pub struct PanelComponentService {
    grant: ContentGrant,
    pub(super) content: LiveContentSession,
    pub(super) indicators: LiveIndicatorState,
    pub(super) placement: Placement,
    preferred_output: Option<String>,
    #[cfg(feature = "experimental-target-pointer")]
    pointer: super::content::actions::pointer::PointerState,
    next_transaction: u64,
}

impl PanelComponentService {
    pub fn new(
        transport: &ShellTransportConnection<'_>,
        panel_limit: u16,
        discrete_input: bool,
    ) -> Result<Self, ShellTransportError> {
        if panel_limit == 0
            || !transport.supports_content()
            || transport.supports_native_launcher()
            || transport.supports_persistent_catalog()
            || (discrete_input && !transport.supports_content_discrete_input())
        {
            return Err(ShellTransportError::MissingCapability);
        }
        let grant = transport
            .content_grant()
            .ok_or(ShellTransportError::MissingCapability)?;
        Ok(Self {
            grant,
            content: LiveContentSession::new(true, discrete_input, Some(panel_limit)),
            indicators: LiveIndicatorState::default(),
            preferred_output: None,
            placement: if transport.is_pull_bar() {
                Placement::Waiting { since: None }
            } else {
                Placement::Every
            },
            #[cfg(feature = "experimental-target-pointer")]
            pointer: Default::default(),
            next_transaction: 1,
        })
    }

    /// Operator edge policy applies at allocation, not after pixels are accepted.
    pub(super) fn with_selection(
        mut self,
        selection: &sophia_config::ShellComponentConfig,
    ) -> Self {
        self.content.component_reservation = selection.reservation;
        #[cfg(feature = "experimental-output-bindings")]
        if selection.each_output {
            self.content.each_output = true;
            self.placement = Placement::Every;
        }
        self.preferred_output
            .clone_from(&selection.preferred_output);
        self
    }

    /// Resolve a configured connector only until this pull bar has its output.
    pub(in crate::live_session) fn pending_connector(&self) -> Option<&str> {
        match self.placement {
            Placement::Waiting { .. } => self.preferred_output.as_deref(),
            Placement::Every | Placement::On(_) => None,
        }
    }

    fn validate(
        &self,
        transport: &ShellTransportConnection<'_>,
    ) -> Result<(), ShellTransportError> {
        if transport.content_grant() != Some(self.grant)
            || transport.supports_native_launcher()
            || transport.supports_persistent_catalog()
        {
            return Err(ShellTransportError::WrongContentGrant);
        }
        Ok(())
    }

    pub const fn grant(&self) -> ContentGrant {
        self.grant
    }

    /// Choose this launch's output, or check that it still exists. The choice
    /// is the preferred connector's logical output or the committed primary.
    /// Row order and focus never decide. Losing the output ends this launch,
    /// and the next one chooses again.
    pub(in crate::live_session) fn place(
        &mut self,
        runtime: &mut LiveProductionVisualRuntime,
        outputs: &[HeadlessOutput],
        selected: Option<OutputId>,
        now: Instant,
    ) -> ServiceResult<()> {
        let since = match self.placement {
            Placement::Every => return Ok(()),
            Placement::On(output) if outputs.iter().any(|row| row.id == output) => return Ok(()),
            Placement::On(_) => return Err("bar targets a removed output".into()),
            Placement::Waiting { since } => since.unwrap_or(now),
        };
        let chosen = match (selected, outputs) {
            (Some(id), _) => outputs.iter().find(|row| row.id == id),
            (None, [only]) if self.preferred_output.is_none() => Some(only),
            (None, _) => None,
        };
        let Some(chosen) = chosen.map(|row| row.id) else {
            if now.saturating_duration_since(since) >= PLACEMENT_WAIT {
                return Err("bar output is not published".into());
            }
            self.placement = Placement::Waiting { since: Some(since) };
            return Ok(());
        };
        // The primary can have moved since the last launch. Nothing else would
        // ever replace the old picture, or free the space it reserved.
        runtime.drop_shell_bars_beside(chosen);
        self.content.keep_work_area_on(chosen);
        self.placement = Placement::On(chosen);
        Ok(())
    }

    /// Frames are settling and nothing is chosen, so the wait does not count.
    pub(in crate::live_session) fn pause_placement(&mut self) {
        if let Placement::Waiting { since } = &mut self.placement {
            *since = None;
        }
    }

    pub(super) fn placement_deadline(&self) -> Option<Instant> {
        match self.placement {
            Placement::Waiting { since } => Some(since? + PLACEMENT_WAIT),
            _ => None,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn service_content(
        &mut self,
        transport: &mut ShellTransportConnection<'_>,
        runtime: &mut LiveProductionVisualRuntime,
        scene: &LiveProductionCpuScene,
        native: Option<&mut LiveProductionNativeScanout>,
        outputs: &[HeadlessOutput],
        bounds: &[(OutputId, Rect)],
        root: Rect,
    ) -> ServiceResult<()> {
        self.service_content_on(
            transport,
            runtime,
            scene,
            super::content::ContentNative::ordinary(native),
            outputs,
            bounds,
            root,
        )
    }

    /// `service_content`'s body over any `ShellContentNative`; the controlled
    /// combined caller enters here (G3-5c C2).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn service_content_on<N: sophia_backend_live::ShellContentNative>(
        &mut self,
        transport: &mut ShellTransportConnection<'_>,
        runtime: &mut LiveProductionVisualRuntime,
        scene: &LiveProductionCpuScene,
        native: super::content::ContentNative<'_, N>,
        outputs: &[HeadlessOutput],
        bounds: &[(OutputId, Rect)],
        root: Rect,
    ) -> ServiceResult<()> {
        self.validate(transport)?;
        let outputs = match self.placement {
            Placement::Every => outputs,
            Placement::Waiting { .. } => return Ok(()),
            Placement::On(output) => {
                let row = outputs.iter().position(|row| row.id == output);
                std::slice::from_ref(&outputs[row.ok_or("bar targets a removed output")?])
            }
        };
        let next = &mut self.next_transaction;
        #[cfg(feature = "experimental-output-bindings")]
        if self.content.each_output
            && !self.content.service_output_bindings(
                transport,
                runtime,
                outputs,
                #[cfg(feature = "experimental-target-pointer")]
                &mut self.pointer,
                &mut || take_shell_transaction(next),
            )?
        {
            return Ok(());
        }
        self.content.service_on(
            transport,
            runtime,
            scene,
            native,
            outputs,
            bounds,
            root,
            &mut || take_shell_transaction(next),
        )?;
        #[cfg(feature = "experimental-output-bindings")]
        if matches!(self.placement, Placement::On(_)) {
            self.content
                .register_selected_bar(self.grant, runtime, outputs[0])?;
        }
        Ok(())
    }

    pub fn observe_presentation(
        &mut self,
        transport: &mut ShellTransportConnection<'_>,
        runtime: &LiveProductionVisualRuntime,
    ) -> Result<bool, ShellTransportError> {
        self.validate(transport)?;
        self.content.observe_presentation(transport, runtime)
    }

    pub fn service_indicators(
        &mut self,
        transport: &mut ShellTransportConnection<'_>,
        publication: Option<&PolicyIndicatorPublication>,
        active_output: Option<OutputId>,
        lock: &crate::session_lock::SessionLockState,
    ) -> ServiceResult<()> {
        self.validate(transport)?;
        let only = match self.placement {
            Placement::Every => None,
            Placement::Waiting { .. } => return Ok(()),
            Placement::On(output) => Some(output),
        };
        let next = &mut self.next_transaction;
        self.indicators.service_publication(
            transport,
            publication,
            active_output,
            only,
            self.content.input_requested(),
            lock,
            &mut || take_shell_transaction(next),
        )
    }

    #[cfg(feature = "experimental-output-bindings")]
    pub(super) fn interrupt_pointer(
        &mut self,
        transport: &mut ShellTransportConnection<'_>,
        reason: u16,
    ) -> ServiceResult<()> {
        self.validate(transport)?;
        let next = &mut self.next_transaction;
        self.content.interrupt_output_pointer(
            &mut self.pointer,
            transport,
            None,
            reason,
            &mut || take_shell_transaction(next),
        )
    }

    #[cfg(feature = "experimental-target-pointer")]
    pub(in crate::live_session) fn pointer_input(
        &mut self,
        transport: &mut ShellTransportConnection<'_>,
        runtime: &LiveProductionVisualRuntime,
        input: &sophia_engine::ContentPointerInput,
        hover: Option<&PresentedContentTarget>,
        external: u16,
    ) -> ServiceResult<bool> {
        self.validate(transport)?;
        let next = &mut self.next_transaction;
        self.content.deliver_pointer(
            &mut self.pointer,
            transport,
            runtime,
            input,
            hover,
            external,
            &mut || take_shell_transaction(next),
        )
    }

    pub fn issue_activation(
        &mut self,
        transport: &mut ShellTransportConnection<'_>,
        target: PresentedContentTarget,
        runtime: &LiveProductionVisualRuntime,
    ) -> ServiceResult<Option<u64>> {
        self.validate(transport)?;
        let next = &mut self.next_transaction;
        self.content
            .issue_presented_activation(transport, target, runtime, &mut || {
                take_shell_transaction(next)
            })
    }

    pub(in crate::live_session) fn issue_dismissal(
        &mut self,
        transport: &mut ShellTransportConnection<'_>,
        popout: PresentedContentDismissal,
        runtime: &LiveProductionVisualRuntime,
    ) -> ServiceResult<Option<u64>> {
        self.validate(transport)?;
        let next = &mut self.next_transaction;
        self.content
            .issue_presented_dismissal(transport, popout, runtime, &mut || {
                take_shell_transaction(next)
            })
    }

    pub(in crate::live_session) fn close_popouts_while(&mut self, launcher_open: bool) {
        self.content.close_popouts_while(launcher_open);
    }

    pub fn service_actions(
        &mut self,
        transport: &mut ShellTransportConnection<'_>,
        presented: &[PresentedContentBinding],
    ) -> ServiceResult<usize> {
        self.service_actions_from(transport, presented.iter())
    }

    pub(in crate::live_session) fn service_actions_from<'a>(
        &mut self,
        transport: &mut ShellTransportConnection<'_>,
        presented: impl Iterator<Item = &'a PresentedContentBinding> + Clone,
    ) -> ServiceResult<usize> {
        self.validate(transport)?;
        let next = &mut self.next_transaction;
        self.content
            .service_actions(transport, presented, &mut || take_shell_transaction(next))
    }

    pub(in crate::live_session) fn service_indicator_activation(
        &mut self,
        transport: &mut ShellTransportConnection<'_>,
        lock: &crate::session_lock::SessionLockState,
        admit: impl FnOnce(
            sophia_protocol::WmActionId,
            OutputId,
        ) -> ServiceResult<crate::live_session::LiveIndicatorAdmissionResult>,
    ) -> Result<bool, super::indicators::IndicatorServiceError> {
        self.validate(transport)
            .map_err(|error| super::indicators::IndicatorServiceError::Poll(error.into()))?;
        self.content
            .service_indicator_request(transport, &mut self.indicators, lock, admit)
    }

    pub fn work_area_bands(&self) -> Vec<sophia_engine::ShellReservationBand> {
        self.content.work_area_bands()
    }
}
