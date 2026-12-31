//! The space a panel reserves on each output.
use super::*;

impl LiveContentSession {
    /// Give up what a predecessor reserved on outputs this panel never serves.
    pub(in crate::live_session::metadata_shell) fn keep_work_area_on(&mut self, output: OutputId) {
        self.work_area.retain(|&claimed, _| claimed == output);
    }

    pub(in crate::live_session::metadata_shell) fn reproject_work_area(
        &mut self,
        bounds: &[(OutputId, Rect)],
        root: Rect,
    ) {
        self.work_area.retain(|output, claims| {
            let Some((_, rect)) = bounds.iter().find(|(id, _)| id == output) else {
                return false;
            };
            for claim in claims {
                claim.band = sophia_engine::shell_reservation_band(claim.reservation, root, *rect);
            }
            true
        });
    }

    pub(in crate::live_session::metadata_shell) fn work_area_bands(
        &self,
    ) -> Vec<sophia_engine::ShellReservationBand> {
        let mut bands = Vec::new();
        self.append_work_area_bands(&mut bands);
        bands
    }

    pub(in crate::live_session::metadata_shell) fn append_work_area_bands(
        &self,
        bands: &mut Vec<sophia_engine::ShellReservationBand>,
    ) {
        for (&output, claims) in &self.work_area {
            bands.extend(claims.iter().filter_map(|claim| {
                Some(sophia_engine::ShellReservationBand {
                    output,
                    band: claim.band?,
                })
            }));
        }
    }
}
