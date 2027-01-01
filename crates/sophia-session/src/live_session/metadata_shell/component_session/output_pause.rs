//! Keep an admitted multi-output bar, or a one-row bar with its output chosen,
//! through a scanout rebuild. A launcher that has never opened can wait
//! with it. Both are unavailable for service until presentation resumes.
use super::super::panel_service::Placement;
use super::*;
use sophia_engine::ContentCaptureState;
use sophia_protocol::SeatId;

impl ShellComponentSession {
    fn output_bar(&self) -> Option<(ComponentConnectionKey, bool)> {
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
            .then_some((ready.key, each_output))
        })
    }

    /// A fresh launcher consumes another source reservation for the rest
    /// of this session. Save it while the source is still unbound.
    fn unused_launcher(&mut self) -> Option<ComponentConnectionKey> {
        let key = self.ready.iter().flatten().find_map(|ready| {
            matches!(ready.service, ShellComponentService::Launcher { .. }).then_some(ready.key)
        })?;
        self.with_service(key, |service, transport| {
            let ShellComponentService::Launcher { content, actions } = service else {
                return false;
            };
            actions.is_idle() && content.can_pause_for_topology(transport)
        })
        .ok()?
        .then_some(key)
    }

    pub(super) fn held_for_topology(&self, key: ComponentConnectionKey) -> bool {
        self.output_pause == Some(key) || self.paused_launcher == Some(key)
    }

    #[cfg(all(
        feature = "native-pixel-pull",
        target_os = "linux",
        target_arch = "x86_64"
    ))]
    pub(super) fn replacing_launcher(&self, key: ComponentConnectionKey) -> bool {
        !self.available
            && self
                .output_pause
                .is_some_and(|bar| self.output_bar() == Some((bar, true)))
            && self.ready[key.slot].as_ref().is_some_and(|ready| {
                ready.key == key && matches!(ready.service, ShellComponentService::Launcher { .. })
            })
    }

    pub(in crate::live_session) fn pause_presentation(&mut self, topology: bool) -> Result<()> {
        let bar = if topology { self.output_bar() } else { None };
        self.output_pause = bar.map(|(key, _)| key);
        // Only the two-source bar shares this pause with an unused launcher.
        // Repeated notices during a pause cannot admit another connection.
        if !matches!(bar, Some((_, true))) {
            self.paused_launcher = None;
        } else if self.available {
            self.paused_launcher = self.unused_launcher();
        }
        self.set_presentation_available(false)
    }

    /// A topology notice cannot tell us which bar will go away. Defer this
    /// grant's cancellation until we can compare the actual output rows.
    pub(in crate::live_session) fn owns_output_pointer(
        &self,
        captures: &ContentCaptureState,
        seat: SeatId,
    ) -> bool {
        let Some((key, _)) = self.output_bar() else {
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
        if self.output_bar().map(|(bar, _)| bar) != Some(key) {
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
