use super::*;
impl<R: RenderDeviceDiscoveryBackend> NativeGbmRenderedScanoutBufferDiscoveryExporter<R> {
    /// Arms the next CPU export as a direct-GBM-only bootstrap.
    ///
    /// This is intentionally incompatible with either renderer owner. Mirror
    /// initialization must never create an inline EGL context and then replace
    /// it with a worker while its first scanout buffer remains displayed.
    pub fn arm_direct_cpu_bootstrap(&mut self) -> Result<(), &'static str> {
        if self.worker.is_some() || self.context.is_some() || self.direct_cpu_bootstrap_armed {
            return Err("direct CPU bootstrap requires an uninitialized renderer owner");
        }
        self.direct_cpu_bootstrap_armed = true;
        Ok(())
    }

    #[cfg(all(
        feature = "experimental-panel-loan",
        target_os = "linux",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    pub(crate) fn expect_panel_frame(&mut self, expected: Option<crate::LiveNativeFrameIdentity>) {
        if let Some(worker) = &mut self.worker {
            worker.panel_expected = expected;
        }
    }

    pub const fn worker_enabled(&self) -> bool {
        self.worker.is_some()
    }

    /// The submitted worker frame, independently of any newer pending frame.
    pub fn rendering_frame_correlation(&self) -> Option<super::LiveRendererFrameCorrelation> {
        self.worker
            .as_ref()
            .and_then(NativeGbmRendererWorker::in_flight_correlation)
    }

    /// Queued work, including a deferred worker frame or its newer replacement.
    pub(crate) fn queued_frame_correlation(&self) -> Option<super::LiveRendererFrameCorrelation> {
        self.pending_frame
            .as_ref()
            .map(|frame| super::worker::frame_correlation(frame, None))
    }

    pub const fn direct_cpu_bootstrap_attempts(&self) -> usize {
        self.direct_cpu_bootstrap_attempts
    }

    pub const fn direct_cpu_bootstrap_exports(&self) -> usize {
        self.direct_cpu_bootstrap_exports
    }
}
