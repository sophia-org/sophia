use super::*;
use sophia_backend_live::{LiveFirstPictureTimeout, LiveProductionNativeScanout};
use std::collections::BTreeSet;

/// Connected monitors that gave no first picture in time at this login. The
/// others are chosen as if these were not there. Whatever starts a new recovery
/// series clears the list: a topology notice, a seat return, a changed profile.
#[derive(Default)]
pub(in crate::live_session) struct SilentMonitors {
    connectors: BTreeSet<String>,
    first: Option<LiveFirstPictureTimeout>,
}

impl SilentMonitors {
    /// Whether `error` is a monitor's missing first picture, which is then noted.
    pub fn observe(
        &mut self,
        error: &(dyn Error + 'static),
        native: Option<&LiveProductionNativeScanout>,
    ) -> bool {
        let Some(late) = error.downcast_ref::<LiveFirstPictureTimeout>() else {
            return false;
        };
        let capabilities = native
            .and_then(|native| native.output_capabilities().ok())
            .unwrap_or_default();
        let mut noted = false;
        for capability in &capabilities {
            if capability
                .head()
                .is_some_and(|head| late.heads.contains(&head))
            {
                let connector = capability.connector_key();
                tracing::warn!(connector, error = %late, "monitor left out: no first picture");
                self.note(connector.to_owned(), late);
                noted = true;
            }
        }
        noted
    }

    fn note(&mut self, connector: String, late: &LiveFirstPictureTimeout) {
        self.connectors.insert(connector);
        self.first.get_or_insert_with(|| late.clone());
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// The error that ends a login which cannot go on without these monitors.
    pub fn ends_login(&self, cause: &str) -> Option<Box<dyn Error>> {
        self.first.clone().map(|late| {
            sophia_backend_live::live_production_initialization_error(
                late.into(),
                "going on without the monitor",
                cause,
            )
        })
    }

    /// Chooses again without the silent monitors, once the profile has been
    /// met with them. A strict profile keeps its demands on what is connected
    /// and on every setting, and never lights a monitor it does not name.
    pub(super) fn leave_out(
        &self,
        resolution: DesktopOutputResolution,
        probes: &[LiveNativeOutputProbe],
        profile: &DesktopOutputCandidate,
        previous: Option<&DesktopOutputReconciliation>,
    ) -> Result<DesktopOutputResolution, Box<dyn Error>> {
        if matches!(resolution, DesktopOutputResolution::Waiting { .. })
            || !probes
                .iter()
                .any(|probe| self.connectors.contains(&probe.connector))
        {
            return Ok(resolution);
        }
        let mut probes = probes.to_vec();
        for probe in &mut probes {
            probe.usable &= !self.connectors.contains(&probe.connector);
        }
        let mut remaining = profile.clone();
        remaining.availability = sophia_config::DesktopOutputAvailability::Adaptive;
        Ok(match resolve_probe_policy(&probes, &remaining, previous)? {
            DesktopOutputResolution::Active(chosen)
                if profile.availability == sophia_config::DesktopOutputAvailability::Strict
                    && chosen.fallback_connector.is_some() =>
            {
                DesktopOutputResolution::Waiting {
                    generation: chosen.generation,
                    digest: chosen.digest,
                    adjustments: chosen.adjustments,
                }
            }
            resolution => resolution,
        })
    }
}

#[path = "../../../tests/support/output_replacement_silent.rs"]
mod tests;
