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

type ServiceResult<T> = Result<T, Box<dyn std::error::Error>>;

/// State for one admitted panel attempt. Call through the Session component
/// owner's exact connection borrow. Reconnect constructs a fresh service; it
/// cannot reuse the prior grant's published targets or transaction identities.
/// Admission, protected process supervision and native cleanup remain with
/// their actual owners. A service error must be handled for this connection.
pub struct PanelComponentService {
    grant: ContentGrant,
    pub(super) content: LiveContentSession,
    pub(super) indicators: LiveIndicatorState,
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
            #[cfg(feature = "experimental-target-pointer")]
            pointer: Default::default(),
            next_transaction: 1,
        })
    }

    /// Operator edge policy applies at allocation, not after pixels are accepted.
    pub fn with_reservation(
        mut self,
        reservation: Option<sophia_config::ShellComponentReservation>,
    ) -> Self {
        self.content.component_reservation = reservation;
        self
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
        let next = &mut self.next_transaction;
        self.content.service_on(
            transport,
            runtime,
            scene,
            native,
            outputs,
            bounds,
            root,
            &mut || take_shell_transaction(next),
        )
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
        let next = &mut self.next_transaction;
        self.indicators.service_publication(
            transport,
            publication,
            active_output,
            self.content.input_requested(),
            lock,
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
