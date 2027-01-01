//! Keep an admitted multi-output bar, or a one-row bar with its output chosen,
//! through a scanout rebuild. No other service may use its connection until
//! presentation becomes available again.
use super::super::panel_service::Placement;
use super::*;
use sophia_engine::ContentCaptureState;
use sophia_protocol::SeatId;

impl ShellComponentSession {
    fn output_bar(&self) -> Option<ComponentConnectionKey> {
        if self.stopping {
            return None;
        }
        self.ready.iter().flatten().find_map(|ready| {
            let ShellComponentService::Bar(bar) = &ready.service else {
                return None;
            };
            #[cfg(feature = "experimental-output-bindings")]
            let each_output = bar.content.each_output;
            #[cfg(not(feature = "experimental-output-bindings"))]
            let each_output = false;
            // If its own output changed, a one-row bar ends at the next pass.
            ((each_output || matches!(bar.placement, Placement::On(_)))
                && self.processes.phase(ready.key).ok()
                    == Some(ComponentConnectionPhase::Connected))
            .then_some(ready.key)
        })
    }

    pub(in crate::live_session) fn pause_presentation(&mut self, topology: bool) -> Result<()> {
        self.output_pause = if topology { self.output_bar() } else { None };
        self.set_presentation_available(false)
    }

    /// A topology notice cannot tell us which bar will go away. Defer this
    /// grant's cancellation until we can compare the actual output rows.
    pub(in crate::live_session) fn owns_output_pointer(
        &self,
        captures: &ContentCaptureState,
        seat: SeatId,
    ) -> bool {
        let Some(key) = self.output_bar() else {
            return false;
        };
        captures
            .captured_content_target(seat)
            .or_else(|| captures.content_hover(seat))
            .is_some_and(|target| target.grant == key.grant)
    }

    pub(in crate::live_session) fn holds_paused_bar_press(
        &self,
        captures: &ContentCaptureState,
        seat: SeatId,
    ) -> bool {
        self.output_pause.is_some_and(|key| {
            captures
                .captured_content_target(seat)
                .is_some_and(|target| target.grant == key.grant)
        })
    }

    /// A lock can take the seat while scanout is detached. Normal input is
    /// unavailable, but the retained wire still owes the ends of old presses.
    pub(in crate::live_session) fn interrupt_paused_bar(&mut self, reason: u16) -> Result<()> {
        let Some(key) = self.output_pause else {
            return Ok(());
        };
        if self.output_bar() != Some(key) {
            return Ok(());
        }
        let Some(Ready {
            service: ShellComponentService::Bar(bar),
            ..
        }) = &mut self.ready[key.slot]
        else {
            return Ok(());
        };
        // A cover revokes the whole seat. An ordinary release during the
        // rebuild only ends the held button and never cancels another action.
        if reason == 8 {
            bar.content.revoke_pending_actions();
        }
        // Without target pointers the client was never sent a press to end.
        #[cfg(feature = "experimental-target-pointer")]
        if self
            .processes
            .with_connection(key, |transport| bar.interrupt_pointer(transport, reason))?
            .is_err()
        {
            self.stop_after_failure(key)?;
        }
        Ok(())
    }
}
