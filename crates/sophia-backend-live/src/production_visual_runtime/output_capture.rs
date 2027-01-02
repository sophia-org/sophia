//! An authorized capture requests a fresh retained composition. It never
//! treats a scene counter or an unretired render result as presentation.
use super::*;

impl LiveProductionVisualRuntime {
    /// A static application may never damage its window after approval.
    /// Recompose the current single head without a cursor or a native owner.
    #[cfg(feature = "test-support")]
    pub fn compose_disposable_capture(
        &self,
        scene: &mut LiveProductionCpuScene,
        output: sophia_engine::HeadlessOutput,
    ) -> Result<LiveCpuComposedFrame, Box<dyn std::error::Error>> {
        let committed = self.production.committed_surfaces();
        if self.session_notice.is_some()
            || self.session_lock.is_some()
            || self.policy_presentation.is_some()
            || self.outputs.output_count() != 1
            || committed.len() != 1
            || self.present_scheduler.in_flight_candidate().is_some()
        {
            return Err("unavailable disposable composition".into());
        }
        let list = self.display_list(committed, &self.presentation_order)?;
        scene.force_full_repaint();
        Ok(scene
            .compose_display_list(output, committed, &list, None)?
            .frame
            .clone())
    }

    pub fn queue_output_capture(
        &mut self,
        native: &mut LiveProductionNativeScanout,
        scene: &LiveProductionCpuScene,
        output: OutputId,
    ) -> Result<Option<crate::LiveProductionNativeFrameId>, Box<dyn std::error::Error>> {
        if self.session_notice.is_some()
            || self.native_publication_blocked()
            || self.present_scheduler.has_eligible()
            || !native.output_topology_allows_frame_service()
            || !native.frame_queue_ready(output)
            || native.pending_frame(output)
        {
            return Ok(None);
        }
        let Some(viewport) = self.outputs.logical_viewport(output) else {
            return Ok(None);
        };
        let sources = self.retained_composition_source_set(scene, self.in_flight_direct(native))?;
        let list = self.display_list_for_output(
            output,
            viewport,
            &sources.committed,
            &sources.presentation_order,
        )?;
        let frames = self.compose_native_head_frames_from_sources(
            native,
            output,
            &sources.committed,
            list,
            (sources.scene_generation, None),
            &sources.sources,
        )?;
        let queued = match native.queue_ordinary_head_composition_batch(vec![(output, frames)]) {
            Ok(queued) => queued,
            Err(error) if preview_custody::image_pending(error.as_ref()) => return Ok(None),
            Err(error) => return Err(error),
        };
        let Some(frame) = queued.get(&output).copied() else {
            return Ok(None);
        };
        // Mark the admitted queue owner before activation hands it to exporters.
        // A successor cannot inherit this frame's reservation.
        Ok(native
            .request_pending_output_capture(output, frame)
            .then_some(frame))
    }

    /// `presented_surfaces` of each output. None if that of one is not known.
    pub fn shown_surfaces(
        &self,
        native: &LiveProductionNativeScanout,
    ) -> Option<BTreeMap<OutputId, BTreeSet<SurfaceId>>> {
        let outputs = self.outputs.logical_viewports();
        let shown = outputs.map(|(output, _)| {
            let heads = native.presented_output_head_frames(output);
            Some((output, presented_surfaces(&heads)?))
        });
        shown.collect()
    }

    pub fn presented_output_capture(
        &self,
        native: &LiveProductionNativeScanout,
        output: OutputId,
    ) -> Option<crate::LiveNativeFrameCapture> {
        if self.session_notice.is_some() {
            return None;
        }
        native.presented_output_capture(output, &self.outputs)
    }
}
