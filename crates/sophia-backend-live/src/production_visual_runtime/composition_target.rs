//! Device boundary for the shared retained-content intake and publication path.
//! Production supplies the native owner; fixtures substitute only target facts
//! and completion input while using the production planner, queue and custody.
use super::*;

pub(crate) struct IdleNativePresentation<'a> {
    pub identity: crate::LiveNativeFrameIdentity,
    pub content: crate::LiveProductionScanoutContent,
    pub snapshot: &'a OutputFrameDamageSnapshot,
}

pub(crate) trait NativeCompositionTarget {
    fn frame_owner(&self) -> crate::NativeFrameOwner;
    fn output_cursor_damage(
        &self,
        _output: OutputId,
        _size: sophia_protocol::Size,
    ) -> Option<sophia_engine::SoftwareCursorDamage> {
        None
    }
    fn frame_service_available(&self) -> bool;
    fn head_targets(&self, output: OutputId) -> Vec<HeadRenderTarget>;
    fn has_in_flight_direct(&self) -> bool;
    fn required_outputs_ready(&self, outputs: &BTreeSet<OutputId>) -> bool;
    fn output_recovering(&self, _output: OutputId) -> bool {
        false
    }
    fn queue_retained_batch(
        &mut self,
        frames: Vec<(OutputId, Vec<crate::LiveProductionHeadCompositionFrame>)>,
        required: &BTreeSet<OutputId>,
    ) -> Result<BTreeMap<OutputId, crate::LiveProductionNativeFrameId>, Box<dyn std::error::Error>>;
    fn queue_ordinary_batch(
        &mut self,
        frames: Vec<(OutputId, Vec<crate::LiveProductionHeadCompositionFrame>)>,
    ) -> Result<BTreeMap<OutputId, crate::LiveProductionNativeFrameId>, Box<dyn std::error::Error>>;
    fn software_outputs_ready(&self, outputs: &BTreeSet<OutputId>) -> bool {
        self.required_outputs_ready(outputs)
    }
    /// The next frame's completion on this output has to carry the display's own
    /// count of refreshes. A target without counters has nothing to do.
    fn start_present_clock(&mut self, _output: OutputId) {}
    fn queue_software_batch(
        &mut self,
        frames: Vec<(OutputId, Vec<crate::LiveProductionHeadCompositionFrame>)>,
    ) -> Result<BTreeMap<OutputId, crate::LiveProductionNativeFrameId>, Box<dyn std::error::Error>>
    {
        let required = frames.iter().map(|(output, _)| *output).collect();
        self.queue_retained_batch(frames, &required)
    }
    fn retained_repaint_deferred(&self) -> bool;
    fn presented_frame_id(&self, output: OutputId) -> Option<crate::LiveProductionNativeFrameId>;
    fn presented_frame(&self, output: OutputId) -> Option<&OutputFrameDamageSnapshot>;
    /// Legacy CPU retirements can leave the last composition snapshot behind.
    fn composed_on_every_head(&self, _output: OutputId) -> bool {
        false
    }
    /// An idle singleton's actual displayed custody and retired snapshot.
    /// Missing evidence, mirrors and any newer native work decline reuse.
    fn idle_presented_frame(
        &self,
        _output: OutputId,
        _outputs: &LiveProductionOutputRuntimeSet,
    ) -> Option<IdleNativePresentation<'_>> {
        None
    }
    /// The frame each of this output's heads last retired, one entry per
    /// head, primary first. A mirror head that has retired nothing yet is
    /// None. What a whole output has presented is only what every head has.
    /// Consumed by t245's presented-input publish path; until that joins, only
    /// the lifecycle tests read it.
    #[allow(dead_code)]
    fn presented_head_frames(&self, output: OutputId) -> Vec<Option<&OutputFrameDamageSnapshot>> {
        vec![self.presented_frame(output)]
    }
    /// Whether the output has heads and every one has retired a frame that
    /// passes `check` beside that same head's target. Heads come in the order
    /// of `head_targets`; `presented_head_frames` has another, so never pair
    /// those two by position.
    fn every_presented_head(
        &self,
        output: OutputId,
        check: impl FnMut(HeadRenderTarget, &OutputFrameDamageSnapshot) -> bool,
    ) -> bool;
}

/// Publication installation prepares the displayed images before queueing
/// any frame that samples them. The device owner retains import custody.
pub(crate) trait PolicyPresentationTarget: NativeCompositionTarget {
    fn prepare_preview_images(
        &mut self,
        demand: &BTreeMap<LiveRendererImageId, (SurfaceId, BTreeSet<OutputId>)>,
    ) -> Result<(), crate::LivePreviewImageRefusal>;
}

impl PolicyPresentationTarget for LiveProductionNativeScanout {
    fn prepare_preview_images(
        &mut self,
        demand: &BTreeMap<LiveRendererImageId, (SurfaceId, BTreeSet<OutputId>)>,
    ) -> Result<(), crate::LivePreviewImageRefusal> {
        LiveProductionNativeScanout::prepare_preview_images(self, demand)
    }
}

impl NativeCompositionTarget for LiveProductionNativeScanout {
    fn output_cursor_damage(
        &self,
        output: OutputId,
        size: sophia_protocol::Size,
    ) -> Option<sophia_engine::SoftwareCursorDamage> {
        self.output_cursor_damage(output, size)
    }
    fn frame_owner(&self) -> crate::NativeFrameOwner {
        self.frame_owner()
    }
    fn frame_service_available(&self) -> bool {
        self.output_topology_allows_frame_service()
    }
    fn head_targets(&self, output: OutputId) -> Vec<HeadRenderTarget> {
        self.head_render_targets(output)
    }
    fn has_in_flight_direct(&self) -> bool {
        self.heads.iter().any(|head| head.submitted_direct)
    }
    fn required_outputs_ready(&self, outputs: &BTreeSet<OutputId>) -> bool {
        self.retained_retirements_ready(outputs)
    }
    fn output_recovering(&self, output: OutputId) -> bool {
        self.has_preview_frame_failure(output)
    }
    fn queue_retained_batch(
        &mut self,
        frames: Vec<(OutputId, Vec<crate::LiveProductionHeadCompositionFrame>)>,
        required: &BTreeSet<OutputId>,
    ) -> Result<BTreeMap<OutputId, crate::LiveProductionNativeFrameId>, Box<dyn std::error::Error>>
    {
        self.queue_retained_output_head_composition_frames_requiring_retirement(frames, required)
    }
    fn queue_ordinary_batch(
        &mut self,
        frames: Vec<(OutputId, Vec<crate::LiveProductionHeadCompositionFrame>)>,
    ) -> Result<BTreeMap<OutputId, crate::LiveProductionNativeFrameId>, Box<dyn std::error::Error>>
    {
        self.queue_ordinary_head_composition_batch(frames)
    }
    fn start_present_clock(&mut self, output: OutputId) {
        self.start_present_clock_for_output(output);
    }
    fn software_outputs_ready(&self, outputs: &BTreeSet<OutputId>) -> bool {
        outputs.iter().all(|output| self.frame_queue_ready(*output))
    }
    fn queue_software_batch(
        &mut self,
        frames: Vec<(OutputId, Vec<crate::LiveProductionHeadCompositionFrame>)>,
    ) -> Result<BTreeMap<OutputId, crate::LiveProductionNativeFrameId>, Box<dyn std::error::Error>>
    {
        self.queue_software_present_output_head_composition_frames(frames)
    }
    fn retained_repaint_deferred(&self) -> bool {
        LiveProductionNativeScanout::retained_repaint_deferred(self)
    }
    fn presented_frame_id(&self, output: OutputId) -> Option<crate::LiveProductionNativeFrameId> {
        self.presented_frame(output)
    }
    fn presented_frame(&self, output: OutputId) -> Option<&OutputFrameDamageSnapshot> {
        self.presented_output_frame(output)
    }
    fn composed_on_every_head(&self, output: OutputId) -> bool {
        self.head_indices(output).iter().all(|&index| {
            self.heads[index].presented_content.is_some_and(|content| {
                !matches!(content, crate::LiveProductionScanoutContent::Cpu { .. })
            })
        })
    }
    fn idle_presented_frame(
        &self,
        output: OutputId,
        outputs: &LiveProductionOutputRuntimeSet,
    ) -> Option<IdleNativePresentation<'_>> {
        if !self.output_topology_allows_frame_service()
            || self.head_render_targets(output).len() != 1
            || self.has_preview_frame_failure(output)
            || self.pending_frame(output)
            || self.output_in_flight(output)
            || self.output_cleanup_pending(output)
        {
            return None;
        }
        let head = &self.heads[self.primary_head_index(output)?];
        Some(IdleNativePresentation {
            identity: outputs.idle_presented_native_frame(output)?,
            content: head.presented_content?,
            snapshot: head.output_frames.presented()?,
        })
    }
    fn presented_head_frames(&self, output: OutputId) -> Vec<Option<&OutputFrameDamageSnapshot>> {
        self.presented_output_head_frames(output)
    }
    fn every_presented_head(
        &self,
        output: OutputId,
        check: impl FnMut(HeadRenderTarget, &OutputFrameDamageSnapshot) -> bool,
    ) -> bool {
        self.every_presented_head(output, check)
    }
}

/// The native failure/drain boundary. Runtime retries retain the production
/// lowering and scheduler; tests substitute only worker and KMS observations.
pub(crate) trait PreviewRecoveryTarget: NativeCompositionTarget {
    fn preview_frame_failures(&mut self) -> Vec<crate::LivePreviewFrameFailure>;
    fn withdraw_preview_frame(
        &mut self,
        failure: crate::LivePreviewFrameFailure,
    ) -> Result<bool, Box<dyn std::error::Error>>;
    fn queue_preview_present_replacement(
        &mut self,
        failure: crate::LivePreviewFrameFailure,
        transaction: Option<TransactionId>,
        batches: Vec<(OutputId, Vec<crate::LiveProductionHeadCompositionFrame>)>,
    ) -> Result<BTreeMap<OutputId, crate::LiveProductionNativeFrameId>, Box<dyn std::error::Error>>;
    fn finish_preview_frame_recovery(
        &mut self,
        failure: crate::LivePreviewFrameFailure,
    ) -> Result<(), &'static str>;
    fn rollback_renderer_image(
        &mut self,
        image: sophia_renderer_live::LiveRendererImageId,
    ) -> Result<usize, crate::LiveRendererScanoutBufferExportDetail>;
    /// Waits for the last frame that still reads the image.
    fn evict_unread_image(
        &mut self,
        image: sophia_renderer_live::LiveRendererImageId,
    ) -> Result<usize, crate::LiveRendererScanoutBufferExportDetail>;
}
impl PreviewRecoveryTarget for LiveProductionNativeScanout {
    fn preview_frame_failures(&mut self) -> Vec<crate::LivePreviewFrameFailure> {
        self.preview_frame_failures()
    }
    fn withdraw_preview_frame(
        &mut self,
        failure: crate::LivePreviewFrameFailure,
    ) -> Result<bool, Box<dyn std::error::Error>> {
        self.withdraw_preview_frame(failure)
    }
    fn queue_preview_present_replacement(
        &mut self,
        failure: crate::LivePreviewFrameFailure,
        transaction: Option<TransactionId>,
        batches: Vec<(OutputId, Vec<crate::LiveProductionHeadCompositionFrame>)>,
    ) -> Result<BTreeMap<OutputId, crate::LiveProductionNativeFrameId>, Box<dyn std::error::Error>>
    {
        self.queue_preview_present_replacement(failure, transaction, batches)
    }
    fn finish_preview_frame_recovery(
        &mut self,
        failure: crate::LivePreviewFrameFailure,
    ) -> Result<(), &'static str> {
        self.finish_preview_frame_recovery(failure)
    }
    fn rollback_renderer_image(
        &mut self,
        image: sophia_renderer_live::LiveRendererImageId,
    ) -> Result<usize, crate::LiveRendererScanoutBufferExportDetail> {
        self.rollback_renderer_image(image)
    }
    fn evict_unread_image(
        &mut self,
        image: sophia_renderer_live::LiveRendererImageId,
    ) -> Result<usize, crate::LiveRendererScanoutBufferExportDetail> {
        self.evict_renderer_image(image)
    }
}
