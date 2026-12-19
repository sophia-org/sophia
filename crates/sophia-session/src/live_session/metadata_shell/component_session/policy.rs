use super::*;
use crate::namespace_launch::issuer::PolicyProvider;

/// A surviving reservation can cover the gap between two processes. Only
/// a completed projection with a current action target admits a provider.
impl ShellComponentSession {
    pub(in crate::live_session) fn sync_policy_provider(
        &mut self,
        provider: &PolicyProvider,
        runtime: &LiveProductionVisualRuntime,
    ) {
        let key = self
            .ready
            .iter()
            .flatten()
            .find(|ready| {
                self.available
                    && !self.stopping
                    && matches!(ready.service, ShellComponentService::Edge(_))
                    && self
                        .processes
                        .phase(ready.key)
                        .is_ok_and(|phase| phase == ComponentConnectionPhase::Connected)
                    && runtime.input_projections().iter().any(|head| {
                        head.content.iter().any(|binding| {
                            binding.grant == ready.key.grant && !binding.targets.is_empty()
                        })
                    })
            })
            .map(|ready| ready.key);
        if self.policy_edge.as_ref().map(|(k, _)| *k) == key {
            return;
        }
        self.policy_edge = None;
        if let Some(key) = key {
            let marker = std::sync::Arc::new(());
            if provider.presented(&marker) {
                self.policy_edge = Some((key, marker));
            }
        }
    }
}
