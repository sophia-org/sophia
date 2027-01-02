use super::*;
use sophia_backend_live::{
    LiveBorrowedFlipRefusal, LiveBorrowedPictureRefusal, LiveFirstPictureTimeout,
    LivePageFlipHardStall, LiveProductionNativeScanout,
};
use std::collections::{BTreeMap, BTreeSet};

/// Connected monitors that gave no picture in time, whose page flip is overdue,
/// or whose first picture or flip failed on a borrowed renderer. The others are chosen as if
/// these were not there. Whatever starts a new recovery series clears the list:
/// a topology notice, a seat return, a changed profile. Only a monitor whose
/// last picture is still unreported stays on it.
#[derive(Default)]
pub(in crate::live_session) struct SilentMonitors {
    /// With the time each was noted.
    connectors: BTreeMap<String, String>,
    /// Those with a part aside in the visual runtime.
    aside: BTreeSet<String>,
    /// What those parts still use of their cards.
    pub occupied: Vec<sophia_backend_live::LiveSilentRoute>,
    /// Those whose overdue picture may still be reported to the owner that leaves.
    awaited: Vec<String>,
    /// Whether an overdue picture was reported since the last event.
    reported: bool,
    first: Option<LiveFirstPictureTimeout>,
    /// The overdue page flip that asked for the rebuild now under way.
    stalled: Option<LivePageFlipHardStall>,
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
        let connectors = native.map_or_else(Vec::new, |native| connectors_of(native, &late.heads));
        if let Some(native) = native {
            let mut heads = late.heads.clone();
            heads.retain(|head| native.awaits_report(*head));
            self.awaited.extend(connectors_of(native, &heads));
        }
        for connector in &connectors {
            tracing::warn!(connector, error = %late, "monitor left out: no first picture");
            self.note(connector.clone(), late);
        }
        !connectors.is_empty()
    }

    /// Whether the session goes on without the monitor of an overdue page flip,
    /// which is then noted. The others stay on the list: only an event brings
    /// one back.
    pub fn observe_stall(
        &mut self,
        stalled: LivePageFlipHardStall,
        native: &mut LiveProductionNativeScanout,
    ) -> bool {
        let connectors = connectors_of(native, &[stalled.head]);
        if connectors.is_empty() {
            native.record_page_flip_stall("terminate_session");
            return false;
        }
        native.go_on_without_stalled_head();
        self.note_stall(stalled, connectors);
        true
    }

    /// Whether the session goes on without a screen that refused its first flip,
    /// which is then noted. Nothing of it is still out.
    pub fn observe_refused_flip(
        &mut self,
        refused: LiveBorrowedFlipRefusal,
        native: &mut LiveProductionNativeScanout,
    ) -> bool {
        let connectors = connectors_of(native, &[refused.head]);
        native.go_on_without_refused_flip(refused);
        self.note_refused_flip(refused, connectors)
    }

    fn note_refused_flip(
        &mut self,
        refused: LiveBorrowedFlipRefusal,
        connectors: Vec<String>,
    ) -> bool {
        for connector in &connectors {
            tracing::warn!(connector, error = %refused, "monitor left out: first flip refused");
            self.connectors.entry(connector.clone()).or_insert_with(now);
        }
        !connectors.is_empty()
    }

    /// Whether an adaptive session goes on without the borrowed screen whose first
    /// picture `error` refuses, which is then noted. Nothing of it was shown. An
    /// only screen is not left out, and no screen twice, so this ends by itself:
    /// the ordinary recovery answers instead.
    pub fn observe_refused_picture(
        &mut self,
        error: &(dyn Error + 'static),
        profile: &DesktopOutputCandidate,
        native: Option<&LiveProductionNativeScanout>,
    ) -> bool {
        self.note_refused_picture(error, profile, |head| {
            let native = native?;
            let output = native
                .heads
                .iter()
                .find(|other| other.head == head)?
                .output
                .id;
            native
                .heads
                .iter()
                .any(|other| other.enabled && other.output.id != output)
                .then(|| connectors_of(native, &[head]))
        })
    }

    /// `beside_others` names the connector of a head that is not the only output.
    fn note_refused_picture(
        &mut self,
        error: &(dyn Error + 'static),
        profile: &DesktopOutputCandidate,
        beside_others: impl FnOnce(sophia_engine::RenderHeadId) -> Option<Vec<String>>,
    ) -> bool {
        if profile.availability != sophia_config::DesktopOutputAvailability::Adaptive {
            return false;
        }
        let Some(refused) = error.downcast_ref::<LiveBorrowedPictureRefusal>() else {
            return false;
        };
        let mut noted = false;
        for connector in beside_others(refused.head).unwrap_or_default() {
            if self.connectors.contains_key(&connector) {
                continue;
            }
            tracing::warn!(connector, error = %refused, "monitor left out: first picture refused");
            self.connectors.insert(connector, now());
            noted = true;
        }
        noted
    }

    fn note_stall(&mut self, stalled: LivePageFlipHardStall, connectors: Vec<String>) {
        for connector in connectors {
            tracing::warn!(connector, error = %stalled, "monitor left out: page flip overdue");
            self.awaited.push(connector.clone());
            self.connectors.entry(connector).or_insert_with(now);
        }
        self.stalled = Some(stalled);
    }

    /// The error of a rebuild whose old owner cannot be left behind: the
    /// overdue page flip that asked for it, if one did.
    pub fn ends_rebuild(&self, held: Box<dyn Error>) -> Box<dyn Error> {
        match self.stalled {
            Some(stalled) => {
                tracing::error!(%held, "the silent monitor cannot be left behind");
                stalled.into()
            }
            None => held,
        }
    }

    fn note(&mut self, connector: String, late: &LiveFirstPictureTimeout) {
        self.connectors.entry(connector).or_insert_with(now);
        self.first.get_or_insert_with(|| late.clone());
    }

    /// Takes the monitors that have a part aside now, all of them.
    pub fn hold_aside<'a>(&mut self, connectors: impl Iterator<Item = &'a str>) {
        let before = std::mem::take(&mut self.aside);
        for connector in connectors {
            self.aside.insert(connector.to_owned());
            if !self.connectors.contains_key(connector) {
                self.connectors.insert(connector.to_owned(), now());
            }
        }
        self.reported |= !before.is_subset(&self.aside);
    }

    /// As `hold_aside`, once the old owner has left. An overdue picture that is
    /// in no part aside was reported while it did.
    pub fn owner_left<'a>(&mut self, connectors: impl Iterator<Item = &'a str>) {
        self.hold_aside(connectors);
        let mut awaited = self.awaited.drain(..);
        self.reported |= awaited.any(|connector| !self.aside.contains(&connector));
    }

    /// Whether a monitor gave its overdue picture after all. While no monitor
    /// works that is an event, which brings the monitors back.
    pub fn reported(&self) -> bool {
        self.reported
    }

    pub fn clear(&mut self) {
        self.connectors
            .retain(|connector, _| self.aside.contains(connector));
        self.first = None;
        self.stalled = None;
        self.awaited.clear();
        self.reported = false;
    }

    pub fn since(&self) -> &BTreeMap<String, String> {
        &self.connectors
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
                .any(|probe| self.connectors.contains_key(&probe.connector))
        {
            return Ok(resolution);
        }
        let mut probes = probes.to_vec();
        for probe in &mut probes {
            probe.usable &= !self.connectors.contains_key(&probe.connector);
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

/// The one line about monitors whose last picture is still not reported when
/// the login ends: neither a failed session nor a clean ending for them.
pub(in crate::live_session) fn unreported_at_end<'a>(
    connectors: impl Iterator<Item = &'a str>,
) -> Option<String> {
    let connectors: Vec<_> = connectors.collect();
    (!connectors.is_empty()).then(|| {
        format!(
            "sophia_live_output_topology schema=1 status=ended_unreported monitors={} connectors={}",
            connectors.len(),
            connectors.join(","),
        )
    })
}

fn connectors_of(
    native: &LiveProductionNativeScanout,
    heads: &[sophia_engine::RenderHeadId],
) -> Vec<String> {
    native
        .output_capabilities()
        .unwrap_or_default()
        .iter()
        .filter(|capability| capability.head().is_some_and(|head| heads.contains(&head)))
        .map(|capability| capability.connector_key().to_owned())
        .collect()
}

fn now() -> String {
    sophia_runtime::utc(std::time::SystemTime::now())
}

#[path = "../../../tests/support/output_replacement_silent.rs"]
mod tests;
