//! Session's WM receipt join uses the same mirrored queue, composition,
//! submission custody and retirement owners as the backend controls. Only the
//! worker/device completion is simulated. No receipt or input stamp is supplied.
use super::*;
use mirrored_composition_test_target::MirroredTarget;

#[doc(hidden)]
pub struct SessionPolicyPresentationFixture {
    target: MirroredTarget,
    outputs: Vec<OutputId>,
}

impl SessionPolicyPresentationFixture {
    pub fn new(outputs: &[HeadlessOutput]) -> Self {
        Self {
            target: MirroredTarget::new(outputs),
            outputs: outputs.iter().map(|output| output.id).collect(),
        }
    }

    pub fn heads(&self) -> Vec<HeadRenderTarget> {
        self.outputs
            .iter()
            .flat_map(|output| self.target.head_targets(*output))
            .collect()
    }

    /// Supply completed native initialization without opening a device. Frame
    /// queueing, publication installation and retirement remain separate.
    pub fn simulate_initialization(&self, runtime: &mut LiveProductionVisualRuntime) {
        for output in &self.outputs {
            runtime.outputs.mark_native_initialized(*output).unwrap();
        }
    }

    pub fn install(
        &mut self,
        runtime: &mut LiveProductionVisualRuntime,
        scene: &LiveProductionCpuScene,
        publication: Option<LivePolicyPresentation>,
    ) -> Result<bool, Box<dyn std::error::Error>> {
        runtime.set_policy_presentation_on_target(publication, scene, Some(&mut self.target))
    }

    pub fn queued(&self, output: OutputId) -> bool {
        self.target.queue.pending(output)
    }

    pub fn submitted_frame(&self, output: OutputId) -> Option<LiveProductionNativeFrameId> {
        NativeRetirementTarget::submitted_frame(&self.target, output)
    }

    pub fn track_native_retirements(&mut self) {
        self.target.track_retirements();
    }

    pub fn run_cpu_cycle(
        &mut self,
        runtime: &mut LiveProductionVisualRuntime,
        request: LiveProductionCycleRequest<'_>,
    ) -> Result<CpuCycleOutcome, Box<dyn std::error::Error>> {
        runtime.run_cpu_cycle_on_target(request, Some(&mut self.target))
    }

    pub fn stage_software_present(
        &mut self,
        runtime: &mut LiveProductionVisualRuntime,
        output: OutputId,
    ) -> Result<bool, Box<dyn std::error::Error>> {
        runtime.stage_software_present_frame(&mut self.target, output)
    }

    pub fn run_gpu_cycle(
        &mut self,
        runtime: &mut LiveProductionVisualRuntime,
        request: LiveProductionCycleRequest<'_>,
    ) -> Result<
        (
            LiveProductionCpuSubmission,
            Vec<CommittedSurfaceState>,
            LiveProductionCpuProgress,
        ),
        Box<dyn std::error::Error>,
    > {
        runtime.run_gpu_cycle_on_target(request, Some(&mut self.target))
    }

    /// Supply worker completion, then transfer the actual queued frame through
    /// deferred submission ownership. Neither frame nor transaction is supplied.
    pub fn simulate_dma_submit(
        &mut self,
        runtime: &mut LiveProductionVisualRuntime,
        output: OutputId,
    ) -> Result<(), Box<dyn std::error::Error>> {
        self.simulate_submit(output);
        let frame = NativeRetirementTarget::submitted_frame(&self.target, output)
            .ok_or("fixture has no submitted DMA frame")?;
        let content = NativePresentTarget::submitted_content(&self.target, output)
            .ok_or("fixture has no submitted DMA content")?;
        let transaction = runtime
            .present_scheduler
            .in_flight_transaction()
            .ok_or("fixture has no in-flight Present")?;
        runtime.settle_submission_ownership(
            &mut self.target,
            output,
            content,
            Some((frame, transaction)),
        )
    }

    /// Supply one device completion to the native retirement owner. The
    /// submitted frame, retirement record and candidate remain owner-derived.
    pub fn simulate_native_retirement(
        &mut self,
        runtime: &mut LiveProductionVisualRuntime,
        output: OutputId,
        head_index: usize,
    ) -> Result<Option<LiveProductionRetiredPresent>, Box<dyn std::error::Error>> {
        self.target
            .completion_inputs
            .push_back((output, head_index));
        runtime.retire_native_output_on_target(&mut self.target, output, false)
    }

    /// Read the instances captured in each head's retired frame. Source
    /// generations come from frame capture, not the requested publication.
    /// A head without a retired frame contributes an empty list.
    pub fn presented_surface_instances(
        &self,
        output: OutputId,
    ) -> Vec<Vec<CompositorSurfaceInstance>> {
        self.target
            .presented_head_frames(output)
            .into_iter()
            .map(|frame| {
                frame
                    .map(|frame| frame.compositor_display_list.surface_instances().collect())
                    .unwrap_or_default()
            })
            .collect()
    }

    /// Capture the installed publication and committed source bytes before
    /// any simulated completion. Changing requested state cannot relabel it.
    pub fn queue(
        &mut self,
        runtime: &LiveProductionVisualRuntime,
        scene: &LiveProductionCpuScene,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let frames = runtime.retained_output_head_composition_frames(scene, &self.target)?;
        self.target.queue_retained_batch(frames, &BTreeSet::new())?;
        Ok(())
    }

    pub fn simulate_submit(&mut self, output: OutputId) {
        self.target.install(output).unwrap();
        self.target.prepare(output);
    }

    /// A page-flip input may retire only this target's submitted head. The
    /// runtime derives input publication from the actual retired frame lists.
    pub fn simulate_head_completion(
        &mut self,
        runtime: &mut LiveProductionVisualRuntime,
        output: OutputId,
        head_index: usize,
    ) {
        self.target.flip(output, head_index);
        runtime.publish_presented_input_layers(&self.target);
    }

    pub fn publish(&self, runtime: &mut LiveProductionVisualRuntime) {
        runtime.publish_presented_input_layers(&self.target);
    }

    pub fn lock(
        &mut self,
        runtime: &mut LiveProductionVisualRuntime,
        scene: &LiveProductionCpuScene,
        cover: Option<SessionLockCover>,
    ) -> Result<bool, Box<dyn std::error::Error>> {
        runtime.set_session_lock_on(cover, scene, Some(&mut self.target))
    }

    pub fn lock_coverage(
        &self,
        runtime: &LiveProductionVisualRuntime,
    ) -> Option<(u64, LiveSessionLockCoverage)> {
        Some((
            self.target.frame_owner().raw(),
            runtime.session_lock_coverage_on(&self.target)?,
        ))
    }

    pub fn notice(
        &mut self,
        runtime: &mut LiveProductionVisualRuntime,
        scene: &LiveProductionCpuScene,
        notice: Option<LiveSessionNotice>,
    ) -> Result<(), Box<dyn std::error::Error>> {
        runtime.set_session_notice_on(notice, scene, &mut self.target)
    }

    pub fn presented_notice<'a>(
        &'a self,
        runtime: &'a mut LiveProductionVisualRuntime,
    ) -> Option<PresentedSessionNotice<'a>> {
        runtime.presented_session_notice_on(&self.target)
    }

    pub fn begin_locked_offscreen(
        &self,
        runtime: &mut LiveProductionVisualRuntime,
        notice: &LiveSessionNotice,
        owner: u64,
        cover: LiveSessionLockCoverage,
    ) -> Option<LiveLockedOffscreen> {
        runtime.begin_locked_offscreen_on(&self.target, notice, owner, cover)
    }

    pub fn compose_locked_offscreen(
        &self,
        runtime: &mut LiveProductionVisualRuntime,
        scene: &LiveProductionCpuScene,
        offscreen: &mut LiveLockedOffscreen,
    ) -> Result<LiveLockedOffscreenFrame, LiveLockedOffscreenRefusal> {
        runtime.compose_locked_offscreen_on(&self.target, scene, offscreen)
    }

    /// Supply replacement hardware facts. The runtime must withdraw the
    /// watched notice before any replacement can publish a frame.
    pub fn replace_notice_outputs(
        &mut self,
        runtime: &mut LiveProductionVisualRuntime,
        scene: &mut LiveProductionCpuScene,
        outputs: &[HeadlessOutput],
        suspend: bool,
    ) -> Result<(), Box<dyn std::error::Error>> {
        assert!(self.presented_notice(runtime).is_some());
        *self = Self::new(outputs);
        scene.reconfigure_output_descriptors(outputs)?;
        if suspend {
            runtime.suspend_revoked_native_scanout(outputs)?;
            assert!(runtime.session_notice.is_none());
            let prepared = runtime.resumed_output_set(outputs, None, None)?;
            runtime.resume_prepared_outputs_on(&mut self.target, prepared, scene)?;
        } else {
            let mut x = 0;
            let viewports = outputs
                .iter()
                .map(|out| {
                    let Size { width, height } = out.size;
                    let rect = Rect {
                        x,
                        y: 0,
                        width,
                        height,
                    };
                    x += width;
                    (out.id, rect)
                })
                .collect::<Vec<_>>();
            runtime.rebind_applied_topology_on(&mut self.target, outputs, &viewports)?;
            assert!(runtime.session_notice.is_none());
            self.queue(runtime, scene)?;
            for out in outputs {
                self.simulate_submit(out.id);
            }
        }
        for out in outputs {
            for head in 0..2 {
                self.simulate_head_completion(runtime, out.id, head);
            }
        }
        assert!(self.presented_notice(runtime).is_none());
        Ok(())
    }
}

impl Drop for SessionPolicyPresentationFixture {
    fn drop(&mut self) {
        // Fixture cleanup releases fake framebuffer owners; it is not evidence
        // of physical scanout termination or driver resource reclamation.
        self.target.teardown();
    }
}
