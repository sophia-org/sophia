//! Shared deterministic target: real queue, lowering and custody; simulated copy/flip/device.
use super::*;
use std::{any::Any, cell::Cell, num::NonZeroU32, rc::Rc};

pub(super) struct Target {
    owner: crate::NativeFrameOwner,
    outputs: BTreeMap<OutputId, HeadRenderTarget>,
    pub queue: crate::DeferredNativeCompositions,
    pub next: u64,
    pub reject_output: Option<OutputId>,
    pub preview_failures: BTreeMap<OutputId, crate::LivePreviewFrameFailure>,
    pub preview_withdraw_ready: bool,
    pub recovering: BTreeSet<OutputId>,
    frames: BTreeMap<OutputId, OutputFramePresentationState>,
    rendering: BTreeMap<
        OutputId,
        (
            crate::PendingRenderedFrame,
            crate::LiveProductionScanoutContent,
        ),
    >,
    submitted: BTreeMap<OutputId, crate::LiveProductionScanoutContent>,
    pub newest: BTreeMap<OutputId, crate::LiveProductionScanoutContent>,
    pub custody: BTreeMap<OutputId, crate::PersistentScanoutCustody>,
    serial: u64,
    device: Device,
    history: crate::LiveRendererSlotDamageHistory,
    pub backing_owners: Rc<Cell<usize>>,
    /// Composed pictures, kept only for a test that asks to read them.
    pub compose: bool,
    composed: BTreeMap<OutputId, crate::LiveCpuComposedFrame>,
    shown: BTreeMap<OutputId, crate::LiveCpuComposedFrame>,
}

impl Target {
    pub fn new(outputs: &[HeadlessOutput]) -> Self {
        Self {
            owner: crate::NativeFrameOwner::new(),
            outputs: outputs
                .iter()
                .map(|output| {
                    (
                        output.id,
                        HeadRenderTarget {
                            output: output.id,
                            head: RenderHeadId::from_raw(output.id.raw()),
                            target_generation: 1,
                            native_size: output.size,
                            scale: output.scale,
                            refresh_millihz: 60_000,
                            transform: OutputTransform::Normal,
                            mapping: OutputHeadMapping::Fit,
                        },
                    )
                })
                .collect(),
            queue: Default::default(),
            next: 1,
            reject_output: None,
            preview_failures: BTreeMap::new(),
            preview_withdraw_ready: true,
            recovering: BTreeSet::new(),
            frames: outputs
                .iter()
                .map(|output| {
                    (
                        output.id,
                        OutputFramePresentationState::new(*output).unwrap(),
                    )
                })
                .collect(),
            rendering: BTreeMap::new(),
            submitted: BTreeMap::new(),
            newest: BTreeMap::new(),
            custody: BTreeMap::new(),
            serial: 0,
            device: Device {
                destroyed: Cell::new(0),
                failing: Cell::new(None),
            },
            history: crate::LiveRendererSlotDamageHistory::new(),
            backing_owners: Rc::new(Cell::new(0)),
            compose: false,
            composed: BTreeMap::new(),
            shown: BTreeMap::new(),
        }
    }

    /// The whole picture of the last completed flip, in the output's own pixels.
    pub fn shown(&self, output: OutputId) -> Option<&crate::LiveCpuComposedFrame> {
        self.shown.get(&output)
    }

    pub fn drain(&mut self) {
        for output in self.outputs.keys().copied().collect::<Vec<_>>() {
            if self.queue.pending(output) {
                self.complete(output);
            }
        }
    }

    pub fn teardown(&mut self) {
        self.queue.clear();
        for custody in self.custody.values_mut() {
            assert!(
                custody
                    .retire_displayed(&self.device)
                    .unwrap()
                    .is_none_or(|result| result.released)
            );
            assert!(!custody.cleanup_pending());
        }
    }

    pub fn fail_cleanup(&self, framebuffer: Option<u32>) {
        self.device.failing.set(framebuffer);
    }

    pub fn retry_cleanup(&mut self, output: OutputId) -> Option<bool> {
        self.custody
            .get_mut(&output)
            .and_then(|custody| custody.retry_cleanup(&self.device))
            .map(|result| result.released)
    }

    pub fn complete(&mut self, output: OutputId) {
        self.begin_render(output);
        self.finish_render(output);
        assert!(self.flip(output, None));
    }

    pub fn begin_render(&mut self, output: OutputId) {
        assert!(!self.rendering.contains_key(&output));
        let queued = self.queue.get(output).unwrap();
        let target = self.outputs[&output];
        let current = [crate::NativeCompositionInstallationHead {
            index: self.outputs.keys().position(|id| *id == output).unwrap(),
            identity: self.owner.frame(
                output,
                target.head,
                target.target_generation,
                queued.frame.raw(),
            ),
            prepared_cleanup_available: true, // this adapter has no prepared owner
            protected_frames: [
                None,
                None,
                self.submitted
                    .get(&output)
                    .filter(|content| content.requires_retirement())
                    .map(|content| content.frame()),
            ],
        }];
        crate::validate_composition_installation(queued, &current).unwrap();
        let generation = self.queue.take_ready(output, None, None, None).unwrap();
        assert_eq!(generation.heads.len(), 1);
        let head = generation.heads.into_iter().next().unwrap();
        let target = self.outputs[&output];
        assert_eq!(
            head.identity,
            self.owner.frame(
                output,
                target.head,
                target.target_generation,
                generation.frame.raw()
            )
        );
        let state = self.frames.get_mut(&output).unwrap();
        state.queue(head.output_damage_snapshot.unwrap()).unwrap();
        state.mark_rendering().unwrap();
        self.rendering.insert(
            output,
            (
                crate::PendingRenderedFrame::Mixed(head.frame, Some(head.identity)),
                head.content,
            ),
        );
    }

    pub fn finish_render(&mut self, output: OutputId) {
        let (pending, content) = self.rendering.remove(&output).unwrap();
        let target = self.outputs[&output];
        if self.compose {
            let crate::PendingRenderedFrame::Mixed(frame, _) = &pending else {
                unreachable!()
            };
            self.composed
                .insert(output, compose(frame, target.native_size));
        }
        let submission = copy_submission(
            pending,
            target,
            self.serial,
            content.frame().raw(),
            &self.backing_owners,
        );
        let custody = self.custody.entry(output).or_default();
        custody.accept_submission(submission).unwrap();
        self.submitted.insert(output, content);
        self.frames
            .get_mut(&output)
            .unwrap()
            .promote_rendering_to_submitted()
            .unwrap();
    }

    pub fn flip(
        &mut self,
        output: OutputId,
        wrong: Option<crate::LiveNativeFrameIdentity>,
    ) -> bool {
        let content = if let Some(pending) = self.submitted.get(&output) {
            self.serial += 1;
            *pending
        } else {
            // Replay the displayed identity when there is no newer submission.
            self.newest[&output]
        };
        let target = self.outputs[&output];
        let expected = wrong.unwrap_or_else(|| {
            self.owner.frame(
                output,
                target.head,
                target.target_generation,
                content.frame().raw(),
            )
        });
        let result = self.custody.get_mut(&output).unwrap().present(
            &self.device,
            &crate::LivePageFlipCallbackReport {
                decision: crate::LivePageFlipCallbackDecision::Accepted,
                event: crate::LivePageFlipEvent {
                    status: crate::LivePageFlipEventStatus::Presented,
                    frame_serial: Some(self.serial),
                },
            },
            Some(expected),
        );
        if !matches!(result, crate::PersistentFlipOutcome::Presented { .. }) {
            return false;
        }
        self.submitted.remove(&output);
        if let Some(picture) = self.composed.remove(&output) {
            self.shown.insert(output, picture);
        }
        let presented = self
            .frames
            .get_mut(&output)
            .unwrap()
            .mark_presented()
            .unwrap();
        self.history.record(
            crate::LiveRendererFrameSlotId::from_index((output.raw() - 1) as usize).unwrap(),
            presented.snapshot,
        );
        self.newest.insert(output, content);
        true
    }

    fn ready(&self, output: OutputId) -> bool {
        self.outputs.contains_key(&output)
            && !self.protected(output)
            && self
                .custody
                .get(&output)
                .is_none_or(crate::PersistentScanoutCustody::can_submit)
    }

    fn protected(&self, output: OutputId) -> bool {
        self.queue.protected(output)
            || self
                .rendering
                .get(&output)
                .is_some_and(|(_, content)| content.requires_retirement())
            || self
                .submitted
                .get(&output)
                .is_some_and(|content| content.requires_retirement())
    }
}

impl NativeCompositionTarget for Target {
    fn frame_owner(&self) -> crate::NativeFrameOwner {
        self.owner
    }
    fn frame_service_available(&self) -> bool {
        true
    }
    fn composed_on_every_head(&self, output: OutputId) -> bool {
        self.presented_frame_id(output).is_some()
    }
    fn head_targets(&self, output: OutputId) -> Vec<HeadRenderTarget> {
        self.outputs.get(&output).copied().into_iter().collect()
    }
    fn every_presented_head(
        &self,
        output: OutputId,
        mut check: impl FnMut(HeadRenderTarget, &OutputFrameDamageSnapshot) -> bool,
    ) -> bool {
        self.outputs
            .get(&output)
            .zip(self.presented_frame(output))
            .is_some_and(|(target, frame)| check(*target, frame))
    }
    fn has_in_flight_direct(&self) -> bool {
        false
    }
    fn required_outputs_ready(&self, outputs: &BTreeSet<OutputId>) -> bool {
        outputs
            .iter()
            .all(|output| !self.recovering.contains(output) && self.ready(*output))
    }
    fn output_recovering(&self, output: OutputId) -> bool {
        self.recovering.contains(&output)
    }
    fn queue_retained_batch(
        &mut self,
        frames: Vec<(OutputId, Vec<crate::LiveProductionHeadCompositionFrame>)>,
        required: &BTreeSet<OutputId>,
    ) -> Result<BTreeMap<OutputId, crate::LiveProductionNativeFrameId>, Box<dyn std::error::Error>>
    {
        assert!(
            frames
                .iter()
                .all(|(output, _)| !self.recovering.contains(output)),
            "a retained projection must defer recovering outputs before admission"
        );
        self.queue_scene_batch(
            frames,
            required,
            crate::LiveProductionHeadCompositionContent::Retained,
        )
    }
    fn queue_ordinary_batch(
        &mut self,
        frames: Vec<(OutputId, Vec<crate::LiveProductionHeadCompositionFrame>)>,
    ) -> Result<BTreeMap<OutputId, crate::LiveProductionNativeFrameId>, Box<dyn std::error::Error>>
    {
        self.queue_scene_batch(
            frames,
            &BTreeSet::new(),
            crate::LiveProductionHeadCompositionContent::OrdinaryScene,
        )
    }
    fn retained_repaint_deferred(&self) -> bool {
        !self.recovering.is_empty() || self.outputs.keys().any(|output| self.protected(*output))
    }
    fn idle_presented_frame(
        &self,
        output: OutputId,
        _outputs: &LiveProductionOutputRuntimeSet,
    ) -> Option<composition_target::IdleNativePresentation<'_>> {
        if !self.ready(output)
            || self.recovering.contains(&output)
            || self.queue.pending(output)
            || self.rendering.contains_key(&output)
            || self.submitted.contains_key(&output)
        {
            return None;
        }
        let custody = self.custody.get(&output)?;
        if custody.cleanup_pending() {
            return None;
        }
        Some(composition_target::IdleNativePresentation {
            identity: custody.displayed()?.correlation()?.native?,
            content: *self.newest.get(&output)?,
            snapshot: self.frames.get(&output)?.presented()?,
        })
    }
    fn presented_frame_id(&self, output: OutputId) -> Option<crate::LiveProductionNativeFrameId> {
        self.custody
            .get(&output)?
            .displayed()?
            .correlation()?
            .native
            .map(|identity| crate::LiveProductionNativeFrameId::from_raw(identity.frame()))
    }
    fn presented_frame(&self, output: OutputId) -> Option<&OutputFrameDamageSnapshot> {
        self.frames
            .get(&output)
            .and_then(OutputFramePresentationState::presented)
    }
}

use crate::prelude::*;
use std::io;
#[derive(Debug)]
pub(super) struct CopiedBacking {
    pub(super) bytes: Vec<u8>,
    pub(super) live: Rc<Cell<usize>>,
}
impl Drop for CopiedBacking {
    fn drop(&mut self) {
        self.bytes.clear();
        self.live.set(self.live.get() - 1);
    }
}

pub(super) struct Device {
    pub(super) destroyed: Cell<usize>,
    pub(super) failing: Cell<Option<u32>>,
}
impl LibdrmNativePrimaryPlaneResourceDevice for Device {
    fn create_mode_blob_for_selection(
        &self,
        _: LibdrmNativePrimaryPlaneSelection,
    ) -> io::Result<u64> {
        unreachable!()
    }
    fn create_mode_blob(&self, _: ::drm::control::Mode) -> io::Result<u64> {
        unreachable!()
    }
    fn add_scanout_framebuffer_with_modifiers<B: ::drm::buffer::PlanarBuffer + ?Sized>(
        &self,
        _: &B,
    ) -> io::Result<::drm::control::framebuffer::Handle> {
        unreachable!()
    }
    fn add_scanout_framebuffer_without_modifiers<B: ::drm::buffer::PlanarBuffer + ?Sized>(
        &self,
        _: &B,
    ) -> io::Result<::drm::control::framebuffer::Handle> {
        unreachable!()
    }
    fn add_legacy_scanout_framebuffer<B: ::drm::buffer::Buffer + ?Sized>(
        &self,
        _: &B,
        _: u32,
        _: u32,
    ) -> io::Result<::drm::control::framebuffer::Handle> {
        unreachable!()
    }
    fn destroy_scanout_framebuffer(
        &self,
        handle: ::drm::control::framebuffer::Handle,
    ) -> io::Result<()> {
        if self.failing.get() == Some(u32::from(handle)) {
            return Err(io::Error::other("injected framebuffer cleanup failure"));
        }
        self.destroyed.set(self.destroyed.get() + 1);
        Ok(())
    }
    fn destroy_mode_blob(&self, _: u64) -> io::Result<()> {
        unreachable!()
    }
}

/// The lowered layers through the software compositor, in their order. It takes
/// CPU and solid layers, unrotated and opaque as a whole, and refuses others.
pub(super) fn compose(
    frame: &LiveOwnedMixedCompositionFrame,
    size: Size,
) -> crate::LiveCpuComposedFrame {
    use sophia_renderer_live::{
        LiveCpuBufferSourceRef, LiveCpuCompositionElementRef as Element, LiveCpuCompositionLayerRef,
    };
    let whole = Rect {
        x: 0,
        y: 0,
        width: size.width,
        height: size.height,
    };
    let elements: Vec<_> = frame
        .layers
        .iter()
        .map(|layer| match layer {
            LiveOwnedMixedCompositionLayer::Cpu { buffer, placement } => {
                assert_eq!(placement.transform, Transform::IDENTITY);
                assert_eq!(placement.alpha, 1.0);
                Element::ScaledLayer {
                    layer: LiveCpuCompositionLayerRef {
                        geometry: placement.target,
                        buffer: LiveCpuBufferSourceRef {
                            pixel_version: buffer.pixel_version,
                            handle: buffer.handle,
                            size: buffer.size,
                            stride: buffer.stride,
                            format: buffer.format,
                            generation: buffer.generation,
                            bytes: &buffer.bytes,
                        },
                    },
                    clip: placement.clip.unwrap_or(whole),
                    opacity_millis: 1000,
                }
            }
            LiveOwnedMixedCompositionLayer::Solid { geometry, color } => Element::Solid {
                opacity: u8::MAX,
                geometry: *geometry,
                color: *color,
            },
            _ => panic!("the software picture takes CPU and solid layers only"),
        })
        .collect();
    sophia_renderer_live::compose_live_cpu_display_list_frame(size, &elements, None)
        .unwrap()
        .frame
}

// Fake worker/device edge shared by both native-queue integration adapters.
// The bytes are copied from actual Pending Mixed sources; scanout does not inherit their leases.
pub(super) fn copy_submission(
    pending: crate::PendingRenderedFrame,
    target: HeadRenderTarget,
    serial: u64,
    framebuffer: u64,
    owners: &Rc<Cell<usize>>,
) -> crate::BoxedRenderedPrimaryPlaneScanoutSubmission {
    let crate::PendingRenderedFrame::Mixed(frame, native) = pending else {
        unreachable!()
    };
    // Simulated worker completion copies the actual lowered input bytes.
    // The returned backing owns a different allocation, not a source lease.
    let mut copied = Vec::new();
    for layer in &frame.layers {
        if let LiveOwnedMixedCompositionLayer::Cpu { buffer, .. } = layer {
            copied.extend_from_slice(&buffer.bytes);
        }
    }
    drop(frame);
    owners.set(owners.get() + 1);
    crate::LiveRenderedPrimaryPlaneScanoutSubmission {
        scanout_buffer: Box::new(CopiedBacking {
            bytes: copied,
            live: owners.clone(),
        }) as Box<dyn Any>,
        correlation: Some(crate::LiveRendererFrameCorrelation {
            native,
            request: None,
            trace: None,
            direct_scanout: None,
        }),
        primary_plane: crate::LibdrmNativePrimaryPlaneScanoutSubmission {
            resources: crate::LibdrmNativePrimaryPlaneResourceBundle::new(
                NonZeroU32::new(u32::try_from(framebuffer).unwrap())
                    .unwrap()
                    .into(),
                None,
                target.native_size,
            ),
            completion_fence: None,
        },
        submitted_after_page_flip_serial: Some(serial),
        layout_witness: None,
    }
}

impl Target {
    fn queue_scene_batch(
        &mut self,
        frames: Vec<(OutputId, Vec<crate::LiveProductionHeadCompositionFrame>)>,
        required: &BTreeSet<OutputId>,
        content: crate::LiveProductionHeadCompositionContent,
    ) -> Result<BTreeMap<OutputId, crate::LiveProductionNativeFrameId>, Box<dyn std::error::Error>>
    {
        let states = self
            .outputs
            .iter()
            .enumerate()
            .map(|(index, (output, target))| {
                (
                    *output,
                    crate::NativeCompositionOutput {
                        targets: vec![(index, *target)],
                        ready: self.ready(*output),
                        protected: self.protected(*output),
                        available: self.reject_output != Some(*output),
                        newest: [None, None, None, self.newest.get(output).copied()],
                        settled_mirror_checksum: None,
                    },
                )
            })
            .collect();
        let prepared = crate::prepare_native_composition_batch(
            frames,
            required,
            &states,
            self.owner,
            &mut self.next,
            content,
        )
        .map_err(|(reason, _owners)| reason)?;
        self.queue
            .admit_batch(prepared, &self.outputs.keys().copied().collect())
            .map_err(|(reason, _owners)| reason.into())
    }
}

impl composition_target::PreviewRecoveryTarget for Target {
    fn preview_frame_failures(&mut self) -> Vec<crate::LivePreviewFrameFailure> {
        self.preview_failures.values().copied().collect()
    }
    fn withdraw_preview_frame(
        &mut self,
        failure: crate::LivePreviewFrameFailure,
    ) -> Result<bool, Box<dyn std::error::Error>> {
        assert_eq!(self.preview_failures.get(&failure.output), Some(&failure));
        if self.preview_withdraw_ready {
            if self.queue.pending(failure.output) {
                assert_eq!(self.queue.get(failure.output).unwrap().frame, failure.frame);
                self.begin_render(failure.output);
            }
            self.rendering.remove(&failure.output);
            self.frames
                .get_mut(&failure.output)
                .unwrap()
                .discard_rendering();
        }
        Ok(self.preview_withdraw_ready)
    }
    fn queue_preview_present_replacement(
        &mut self,
        failure: crate::LivePreviewFrameFailure,
        _: Option<TransactionId>,
        batches: Vec<(OutputId, Vec<crate::LiveProductionHeadCompositionFrame>)>,
    ) -> Result<BTreeMap<OutputId, crate::LiveProductionNativeFrameId>, Box<dyn std::error::Error>>
    {
        assert_eq!(self.preview_failures.get(&failure.output), Some(&failure));
        assert!(self.preview_withdraw_ready);
        assert_eq!(batches.len(), 1);
        assert_eq!(batches[0].0, failure.output);
        self.recovering.remove(&failure.output);
        let result = self.queue_retained_batch(batches, &BTreeSet::from([failure.output]));
        self.recovering.insert(failure.output);
        result
    }
    fn finish_preview_frame_recovery(
        &mut self,
        failure: crate::LivePreviewFrameFailure,
    ) -> Result<(), &'static str> {
        assert_eq!(self.preview_failures.remove(&failure.output), Some(failure));
        self.recovering.remove(&failure.output);
        Ok(())
    }
    fn rollback_renderer_image(
        &mut self,
        _: sophia_renderer_live::LiveRendererImageId,
    ) -> Result<usize, crate::LiveRendererScanoutBufferExportDetail> {
        panic!("this fixture must retry the Present, never waive it")
    }
    fn evict_unread_image(
        &mut self,
        _: sophia_renderer_live::LiveRendererImageId,
    ) -> Result<usize, crate::LiveRendererScanoutBufferExportDetail> {
        panic!("this fixture must retry the Present, never waive it")
    }
}
