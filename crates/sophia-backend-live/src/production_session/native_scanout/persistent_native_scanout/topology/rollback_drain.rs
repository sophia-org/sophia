impl LiveProductionNativeScanout {
    /// Stops unsubmitted candidate frames without touching displayed custody.
    /// Submitted flips must still retire against the candidate's trackers before
    /// rollback installation replaces them. Polling a worker only takes back its
    /// export; this path never creates a framebuffer or submits a new frame.
    pub(crate) fn drain_output_topology_rollback_frames(
        &mut self,
    ) -> Result<(), Box<dyn std::error::Error>> {
        if self.output_topology_preparation_phase()
            != Some(LiveProductionNativeTopologyPreparationPhase::RollingBack)
        {
            return Err("rollback first-frame drain requires pending rollback".into());
        }
        self.invalidate_layout_probes();
        self.retry_output_topology_cleanup();
        self.service_layout_probe_cleanup();
        for output in self.outputs() {
            self.cancel_prepared_output(output.id);
        }
        for index in 0..self.heads.len() {
            let exporter = &mut self.exporters[index];
            if exporter.worker_in_flight() {
                let export =
                    crate::LiveRenderedScanoutBufferExporter::export_rendered_scanout_buffer(
                        exporter,
                        crate::LiveGbmEglFrameTargetRecord::new(self.heads[index].selection.size()),
                    );
                // No DRM owner exists for this export. Dropping a completed
                // result returns its renderer lease; Pending retains the worker.
                drop(export);
            }
            if !exporter.worker_in_flight() {
                exporter.discard_pending_frame();
                self.heads[index].rendering_content = None;
                self.heads[index].pending_content = None;
            }
        }
        Ok(())
    }

    /// Whether the rollback waits for nothing but pictures that the kernel has
    /// not reported. The reverse apply would block on them.
    pub fn output_topology_rollback_lacks_only_reports(&self) -> bool {
        self.output_topology_preparation_phase()
            == Some(LiveProductionNativeTopologyPreparationPhase::RollingBack)
            && !self.any_head_cleanup_pending()
            && heads_lack_only_reports(&self.heads, &self.exporters)
    }

    /// Ends a change that cannot be rolled back, without a commit. Only its
    /// prepared rollback buffers are released, which no card has seen. What the
    /// heads show and wait for stays in their custody. This owner draws nothing
    /// more: another one has to take its place. Returns why the change failed.
    pub fn abandon_output_topology_rollback(
        &mut self,
    ) -> Result<String, Box<dyn std::error::Error>> {
        if !self.output_topology_rollback_lacks_only_reports() {
            return Err("topology rollback waits for more than a report".into());
        }
        let mut state = self
            .output_topology_preparation
            .take()
            .expect("the phase was checked above");
        if let Err(error) = self.cancel_partial_output_topology_resources(&mut state) {
            self.output_topology_preparation = Some(state);
            return Err(error);
        }
        self.leaving.give_up(std::time::Instant::now());
        Ok(state
            .failure
            .unwrap_or_else(|| "candidate apply rolled back".to_owned()))
    }
}

/// Whether all that is left of these heads is pictures without a report.
pub(crate) fn heads_lack_only_reports<R: crate::RenderDeviceDiscoveryBackend>(
    heads: &[LiveProductionNativeHead],
    exporters: &[crate::NativeGbmRenderedScanoutBufferDiscoveryExporter<R>],
) -> bool {
    heads.iter().any(LiveProductionNativeHead::is_unreported)
        && heads.iter().all(|head| {
            head.rendering_content.is_none()
                && head.prepared_scanout.is_none()
                && head.cursor_flight.is_none()
                && !head.scanout_custody.cleanup_pending()
        })
        && !exporters.iter().any(|exporter| exporter.worker_in_flight())
}
