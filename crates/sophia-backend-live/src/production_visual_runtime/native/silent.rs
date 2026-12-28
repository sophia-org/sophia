//! Monitors whose last picture the kernel has not reported when the native
//! owner is replaced. See `LiveSilentScanout`.

use super::*;

impl LiveProductionVisualRuntime {
    /// Releases every part whose picture has been reported meanwhile and names
    /// the monitors of the others. The next owner must leave those alone.
    pub fn silent_monitors(&mut self) -> impl Iterator<Item = &str> {
        self.silent_scanouts.retain_mut(|part| {
            let released = part.release_if_reported();
            if released {
                tracing::info!(
                    connector = part.connector(),
                    "late picture reported and released"
                );
            }
            !released
        });
        self.silent_scanouts
            .iter()
            .map(LiveSilentScanout::connector)
    }

    /// What the parts aside still occupy. The next owner of the card must
    /// route no monitor over it.
    pub fn silent_routes(&self) -> Vec<LiveSilentRoute> {
        self.silent_scanouts
            .iter()
            .map(LiveSilentScanout::route)
            .collect()
    }

    /// Whether the owner is drained once its silent monitors are aside. It
    /// stays untouched where they cannot be, and then refuses to retire.
    pub(super) fn set_silent_monitors_aside(
        &mut self,
        native_scanout: &mut LiveProductionNativeScanout,
    ) -> Result<bool, Box<dyn std::error::Error>> {
        if self.outputs.native_cleanup_pending() {
            return Ok(false);
        }
        let Some(parts) =
            native_scanout.set_silent_heads_aside(&self.silent_scanouts, &mut self.outputs)?
        else {
            return Ok(false);
        };
        for part in &parts {
            tracing::warn!(
                connector = part.connector(),
                shows_cover = part.shows_cover(),
                "silent monitor put aside"
            );
        }
        self.silent_scanouts.extend(parts);
        self.release_displayed_outputs(native_scanout)?;
        Ok(true)
    }
}
