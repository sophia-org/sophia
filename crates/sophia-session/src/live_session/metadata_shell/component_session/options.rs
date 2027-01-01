//! What the operator chose for this session, set before the first attempt.
use super::*;

impl ShellComponentSession {
    /// A published selector affects the next launch. Leave the old plan and
    /// its connection untouched while its process or presentation is retained.
    #[cfg(all(
        feature = "experimental-output-host",
        target_os = "linux",
        target_arch = "x86_64"
    ))]
    pub(in crate::live_session) fn refresh_bar_output(
        &mut self,
        requested: Option<&ShellComponentConfig>,
    ) -> Result<()> {
        let Some(requested) = requested else {
            return Ok(());
        };
        let Some((slot, plan)) = self
            .plans
            .iter_mut()
            .enumerate()
            .find(|(_, plan)| plan.selection().role == ShellComponentRole::Bar)
        else {
            return Ok(());
        };
        let changed = plan.selection().each_output != requested.each_output;
        if (!changed && plan.selection().preferred_output == requested.preferred_output)
            || self.stopping
            || self.revoked.len() != 0
        {
            return Ok(());
        }
        if let Some(key) = self.processes.attempt(slot)
            && (self.processes.phase(key)? != ComponentConnectionPhase::Revoked
                || self.processes.process_retained(key))
        {
            return Ok(());
        }
        if changed {
            self.processes.select_bar_output(slot, requested)?;
        }
        plan.apply_bar_output(requested);
        Ok(())
    }

    /// Storage mode for capture endpoints this session installs later.
    pub(crate) fn set_capture_destination_reuse(&mut self, enabled: bool) {
        #[cfg(feature = "experimental-shell-capture")]
        self.processes.set_capture_destination_reuse(enabled);
        #[cfg(not(feature = "experimental-shell-capture"))]
        let _ = enabled;
    }

    /// The bar speaks draft shell revision 20 from its first attempt.
    #[cfg(all(
        feature = "experimental-target-pointer",
        target_os = "linux",
        target_arch = "x86_64"
    ))]
    pub(crate) fn enable_shell_r20(
        &mut self,
        pointer: sophia_runtime::ContentPointerPermissions,
    ) -> Result<()> {
        Ok(self.processes.enable_shell_r20(pointer)?)
    }

    /// Frame transport accepts only the authenticated bar's owned-ring image source.
    #[cfg(feature = "experimental-native-frame-transaction")]
    pub(crate) fn enable_frame_transactions(
        &mut self,
        terminal_only: bool,
        lean: bool,
    ) -> Result<()> {
        if !self
            .plans
            .iter()
            .any(|plan| crate::live_session::frame_transactions::eligible_bar(plan.selection()))
        {
            return Err("SFT requires a selected bar permitted by the frame profile".into());
        }
        if lean {
            self.processes.enable_lean_frame_transactions()?;
            #[cfg(all(
                feature = "experimental-panel-loan",
                target_os = "linux",
                target_pointer_width = "64",
                target_has_atomic = "64"
            ))]
            self.sheet_start.frames_enabled();
        } else if terminal_only {
            self.processes.enable_terminal_frame_transactions()?;
        } else {
            self.processes.enable_frame_transactions()?;
        }
        Ok(())
    }
}
