use super::super::worker;
use super::*;
impl<R: RenderDeviceDiscoveryBackend> NativeGbmRenderedScanoutBufferDiscoveryExporter<R> {
    pub(super) fn export_panel(
        &mut self,
        target: LiveGbmEglFrameTargetRecord,
    ) -> Option<LiveRenderedScanoutBufferExport<NativeGbmRenderedScanoutOwner>> {
        let identity = self
            .pending_frame
            .as_ref()
            .and_then(|f| worker::frame_correlation(f, None).native);
        let can_export = self.panel_trial.submitting
            && !self.worker_in_flight()
            && self.capture_requested.is_none()
            && self.capture_reservation.is_none();
        if can_export
            && identity.is_some()
            && self.panel_trial.eligible == identity
            && let Some(PendingRenderedFrame::Mixed(frame, Some(id))) = &self.pending_frame
            && let [sophia_renderer_live::LiveOwnedMixedCompositionLayer::Cpu { buffer, .. }] =
                frame.layers.as_slice()
            && let Some(pool) = self.panel_trial.pool.as_mut()
        {
            match pool.stage(*id, buffer.bytes.as_slice(), buffer.stride as usize) {
                Ok(panel) => self.panel_trial.pending = Some(panel),
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    return Some(worker_export::worker_pending_export());
                }
                Err(_) => self.panel_trial.refused = true,
            }
            self.panel_trial.eligible = None;
        }
        if can_export
            && let Some(panel) = self.panel_trial.pending.as_ref()
            && Some(panel.identity) == identity
            && let Some(pool) = &self.panel_trial.pool
            && pool.descriptor().size == target.size
        {
            let descriptor = pool.descriptor();
            let frame = self.pending_frame.take().expect("matched frame");
            let correlation = worker::frame_correlation(&frame, None);
            self.panel_fallback = Some(frame);
            let panel = self.panel_trial.pending.take().expect("matched panel");
            self.panel_counts[0] += 1;
            return Some(
                LiveRenderedScanoutBufferExport::new(
                    LiveRendererScanoutBufferExportStatus::Exported,
                    LiveRendererScanoutBufferExportDetail::from_status(
                        LiveRendererScanoutBufferExportStatus::Exported,
                    ),
                    Some(descriptor),
                    Some(NativeGbmRenderedScanoutOwner::Panel(panel)),
                )
                .with_correlation(Some(correlation)),
            );
        }
        if self.panel_repaint {
            match &mut self.pending_frame {
                Some(PendingRenderedFrame::Mixed(frame, _)) => frame.output_damage_snapshot = None,
                Some(PendingRenderedFrame::Cpu {
                    damage_snapshot, ..
                }) => *damage_snapshot = None,
                _ => {}
            }
        }
        None
    }
}
