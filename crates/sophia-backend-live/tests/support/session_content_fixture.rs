//! Test-only bridge for Session's actual disconnect/revocation join. Admission,
//! owned queues, copied backing custody and input publication use production
//! code. Explicit completion simulates the worker, device and page-flip edge.
use super::*;
use composition_test_target::Target;

#[doc(hidden)]
pub struct SessionContentFixture {
    runtime: LiveProductionVisualRuntime,
    scene: LiveProductionCpuScene,
    target: Target,
}

impl SessionContentFixture {
    pub fn new(outputs: &[HeadlessOutput]) -> Result<Self, Box<dyn std::error::Error>> {
        let first = outputs.first().ok_or("fixture requires outputs")?;
        Ok(Self {
            runtime: LiveProductionVisualRuntime::new(outputs, None)?,
            scene: LiveProductionCpuScene::new(first.size),
            target: Target::new(outputs),
        })
    }

    pub fn runtime(&self) -> &LiveProductionVisualRuntime {
        &self.runtime
    }

    pub fn runtime_mut(&mut self) -> &mut LiveProductionVisualRuntime {
        &mut self.runtime
    }

    /// What Session's own content pass borrows, with this target as its native.
    #[cfg(not(feature = "experimental-combined-frame-job"))]
    pub fn content_parts(
        &mut self,
    ) -> (
        &mut LiveProductionVisualRuntime,
        &LiveProductionCpuScene,
        &mut impl ShellContentNative,
    ) {
        (&mut self.runtime, &self.scene, &mut self.target)
    }

    /// The pictures the bar's newest accepted frame holds on an output, in
    /// surface order, each with its place in the output's own pixels.
    pub fn bar_pictures(
        &self,
        output: OutputId,
    ) -> Vec<(sophia_protocol::Rect, sophia_runtime::ContentResourceLease)> {
        let key = (output, LiveShellContentLayer::Shell);
        let images = self.runtime.shell_content.get(&key);
        images
            .into_iter()
            .flat_map(|owned| &owned.frame.images)
            .filter_map(|image| Some((image.geometry_px, image.resource.shell()?.clone())))
            .collect()
    }

    /// The runtime's own rebind, after a change of outputs, on a new target. No
    /// flip may be owed. The old target's flips and pictures end here.
    pub fn replace_outputs(
        &mut self,
        outputs: &[HeadlessOutput],
        viewports: &[(OutputId, sophia_protocol::Rect)],
    ) -> Result<(), Box<dyn std::error::Error>> {
        self.target.teardown();
        let compose = self.target.compose;
        self.target = Target::new(outputs);
        self.target.compose = compose;
        self.scene.reconfigure_output_descriptors(outputs)?;
        self.runtime
            .rebind_applied_topology_on(&mut self.target, outputs, viewports)?;
        self.runtime
            .queue_retained_projection(&self.scene, &mut self.target)?;
        Ok(())
    }

    /// Supply the committed viewports before submitting the first frame.
    pub fn with_viewports(mut self, viewports: &[(OutputId, sophia_protocol::Rect)]) -> Self {
        self.runtime
            .outputs
            .replace_logical_viewports(viewports)
            .unwrap();
        self
    }

    pub fn admit(
        &mut self,
        frame: LiveShellContentFrame,
        layer: LiveShellContentLayer,
    ) -> Result<bool, Box<dyn std::error::Error>> {
        self.runtime.set_shell_component_content_on_target(
            frame,
            layer,
            &self.scene,
            Some(&mut self.target),
        )
    }

    /// Copy real queued sources into separate backing bytes, without a device.
    pub fn simulate_submit(&mut self, output: OutputId) {
        self.target.begin_render(output);
        self.target.finish_render(output);
    }

    /// Keep a composed software picture of each later frame.
    pub fn keep_pictures(&mut self) {
        self.target.compose = true;
    }

    /// What an output shows since its last completed flip, in its own pixels.
    /// It is composed in software from the lowered layers and is not scanout.
    pub fn shown(&self, output: OutputId) -> Option<&LiveCpuComposedFrame> {
        self.target.shown(output)
    }

    /// Only an actually submitted fixture frame may acquire a completion.
    pub fn simulate_completion(&mut self, output: OutputId) {
        assert!(self.target.flip(output, None));
        self.runtime.publish_presented_input_layers(&self.target);
    }

    pub fn retry(&mut self) -> Result<bool, Box<dyn std::error::Error>> {
        self.runtime
            .queue_retained_projection(&self.scene, &mut self.target)
    }

    /// The withdrawal Session asks its native owner for. Session's service has
    /// no native owner here, so it defers and finds this done on a later pass.
    pub fn withdraw_popout(
        &mut self,
        grant: ContentGrant,
        output: ContentOutputId,
        allocation: ContentAllocationId,
    ) -> bool {
        self.runtime
            .withdraw_shell_popout_on_target(
                grant,
                output,
                allocation,
                &self.scene,
                Some(&mut self.target),
            )
            .unwrap()
    }

    pub fn queue_lock(&mut self, cover: Option<sophia_engine::SessionLockCover>) {
        assert!(
            self.runtime
                .set_session_lock_on(cover, &self.scene, Some(&mut self.target))
                .unwrap()
        );
    }

    /// The runtime's own proof that every head shows the cover.
    pub fn lock_coverage(&self) -> Option<LiveSessionLockCoverage> {
        self.runtime.session_lock_coverage_on(&self.target)
    }

    pub fn queue_notice(&mut self, notice: Option<LiveSessionNotice>) {
        self.runtime
            .set_session_notice_on(notice, &self.scene, &mut self.target)
            .unwrap();
    }

    pub fn presented_notice(&mut self) -> Option<PresentedSessionNotice<'_>> {
        self.runtime.presented_session_notice_on(&self.target)
    }

    pub fn claims(&self) -> Vec<(OutputId, LiveShellContentLayer, ContentGrant)> {
        self.runtime
            .retained_projection_retirements
            .iter()
            .map(|((output, layer), grant)| (*output, *layer, *grant))
            .collect()
    }

    pub fn queued(&self, output: OutputId) -> bool {
        self.target.queue.pending(output)
    }

    pub fn copied_backings(&self) -> usize {
        self.target.backing_owners.get()
    }

    /// Fixture cleanup is not evidence of native disposition or GPU reclamation.
    pub fn teardown(&mut self) {
        self.target.teardown();
    }

    pub fn finish_drain(
        &mut self,
        drained: bool,
        observe: impl FnOnce(&LiveProductionVisualRuntime),
    ) -> LiveProductionNativeSuspendReport {
        self.target.teardown();
        self.runtime
            .finish_native_drain(Ok(drained), None, &[], observe)
            .unwrap()
    }
}

/// Supplies replaced outputs, as `MirroredTarget` does. No KMS claim is made.
impl NativeTopologyTarget for Target {
    fn adopt_output_runtimes(
        &mut self,
        outputs: &[HeadlessOutput],
        committed: &[CommittedSurfaceState],
    ) -> Result<LiveProductionOutputRuntimeSet, Box<dyn std::error::Error>> {
        LiveProductionOutputRuntimeSet::new(outputs, committed, None)
    }

    fn stop_translation_motion(&mut self) {}

    fn handoff_topology_custody(
        &mut self,
        _: &mut LiveProductionOutputRuntimeSet,
        _: &mut LiveProductionOutputRuntimeSet,
    ) -> Result<(), Box<dyn std::error::Error>> {
        Ok(()) // This target keeps its own flips, and teardown ended them.
    }

    fn initialize_output_composition(
        &mut self,
        _: &mut LiveProductionOutputRuntimeSet,
        _: OutputId,
        _: Vec<LiveProductionHeadCompositionFrame>,
    ) -> Result<(), Box<dyn std::error::Error>> {
        unreachable!("only a resume of native scanout initializes an output")
    }
}

/// G3-5d d-2b3d-2 F4-O (simulated completion), test-support only: the
/// runtime half over the combined fixture as the composition target, as
/// `simulate_completion` runs it over `Target`. `publish_presented_from` is
/// the production `publish_presented_input_layers`: it settles the
/// retirement claim keyed by the fixture's presented (output, frame) and
/// rebuilds the output's presented input projection. `queued_claims` reads
/// the claims the runtime recorded when it queued retained content, one per
/// (output, native frame, layer, grant).
#[cfg(feature = "experimental-combined-frame-job")]
impl LiveProductionVisualRuntime {
    pub fn publish_presented_from(&mut self, native: &crate::CombinedNativeFixture) {
        self.publish_presented_input_layers(native);
    }

    pub fn queued_claims(
        &self,
    ) -> Vec<(
        OutputId,
        LiveProductionNativeFrameId,
        LiveShellContentLayer,
        ContentGrant,
    )> {
        self.queued_shell_retirements
            .iter()
            .flat_map(|((output, frame), claims)| {
                claims
                    .iter()
                    .map(move |((_, layer), grant)| (*output, *frame, *layer, *grant))
            })
            .collect()
    }
}
