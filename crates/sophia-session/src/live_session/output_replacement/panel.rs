//! Lid state selects from the outputs the profile and the seat already admit.
use super::*;
use crate::live_session::login::{LidState, LidWatch};
use sophia_config::DesktopOutputAvailability;

#[derive(Default)]
pub(in crate::live_session) struct LaptopPanel {
    watch: Option<LidWatch>,
    closed: bool,
    /// Only a choice between two kinds of screen can change on a lid event.
    has_choice: bool,
}

impl LaptopPanel {
    pub fn start(wake: sophia_wake::Notifier) -> Self {
        let watch = LidWatch::start(wake);
        Self {
            closed: watch.state() == LidState::Closed,
            watch: Some(watch),
            has_choice: false,
        }
    }

    pub fn changed(&mut self) -> bool {
        let closed = self
            .watch
            .as_ref()
            .is_some_and(|w| w.state() == LidState::Closed);
        self.observe(closed)
    }

    fn observe(&mut self, closed: bool) -> bool {
        std::mem::replace(&mut self.closed, closed) != closed && self.has_choice
    }

    pub(super) fn select(
        &mut self,
        normal: DesktopOutputResolution,
        probes: &[LiveNativeOutputProbe],
        profile: &DesktopOutputCandidate,
        previous: Option<&DesktopOutputReconciliation>,
        recovery: OutputRecovery,
    ) -> DesktopOutputResolution {
        let DesktopOutputResolution::Active(mut active) = normal else {
            self.has_choice = false;
            return normal;
        };
        // Start with the ordinary choice, after admission and any screen refusals.
        // Never bring back a silent, forbidden or disabled connector to hide a panel.
        let enabled = |p: &&LiveNativeOutputProbe| {
            active
                .outputs
                .iter()
                .any(|o| o.enabled && o.connector == p.connector)
        };
        let panel = probes.iter().filter(enabled).find(|p| p.built_in);
        let others = probes.iter().filter(enabled).filter(|p| !p.built_in);
        self.has_choice = profile.availability == DesktopOutputAvailability::Adaptive
            && panel.is_some()
            && others.clone().next().is_some();
        if self.closed && self.has_choice {
            if recovery == OutputRecovery::Conservative {
                // A refusal may have come from the only external screen. Let the
                // ordinary reduced attempt keep the panel even if focus was outside.
                active.focused_connector = panel.map(|p| p.connector.clone());
            } else {
                // Reconcile against the remaining inventory so that mode, focus,
                // routing keys and origin describe the same desktop. Omission
                // is temporary: inheriting a disabled panel would strand it on reopen.
                let outside: Vec<_> = others.cloned().collect();
                if let Ok(DesktopOutputResolution::Active(selected)) =
                    resolve_probe_policy(&outside, profile, previous)
                {
                    return DesktopOutputResolution::Active(selected);
                }
            }
        }
        DesktopOutputResolution::Active(active)
    }
}

#[path = "../../../tests/support/output_replacement_panel.rs"]
mod tests;
