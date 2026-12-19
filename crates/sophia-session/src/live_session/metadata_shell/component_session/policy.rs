use super::*;
use crate::namespace_launch::issuer::PortalProvider;

/// A surviving reservation can cover the gap between two processes. Only
/// a completed projection with a current action target admits a provider.
impl ShellComponentSession {
    pub(in crate::live_session) fn sync_portal_provider(
        &mut self,
        provider: &PortalProvider,
        runtime: &LiveProductionVisualRuntime,
    ) {
        let ready = self.ready.iter_mut().flatten().find(|ready| {
            self.available
                && !self.stopping
                && matches!(ready.service, ShellComponentService::Edge(_))
                && self
                    .processes
                    .phase(ready.key)
                    .is_ok_and(|phase| phase == ComponentConnectionPhase::Connected)
                && runtime.input_projections().iter().any(|head| {
                    head.content.iter().any(|binding| {
                        binding.authority_current
                            && binding.grant == ready.key.grant
                            && !binding.targets.is_empty()
                    })
                })
        });
        if self.portal_edge.as_ref().map(|(k, _)| *k) == ready.as_ref().map(|r| r.key) {
            return;
        }
        self.portal_edge = None;
        if let Some(Ready {
            key,
            service: ShellComponentService::Edge(panel),
        }) = ready
        {
            let marker = std::sync::Arc::new(());
            if provider.presented(&marker) {
                if let Some(desk) = provider.notices() {
                    panel.content.bind_notifications(&marker, desk);
                }
                self.portal_edge = Some((*key, marker));
            }
        }
    }
}
