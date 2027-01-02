//! Multi-head target facts and fake worker/device completions. Admission,
//! installation, real Pending Mixed owners, custody and completion are shared
//! with production. This does not instantiate a card or native exporter.
use super::composition_test_target::{Device, copy_submission};
use super::*;
use crate::{
    CompositionInstallation, CompositionInstaller, LiveProductionMirrorGroupLifecycle,
    LiveProductionQueuedMirrorHeadFrame, NativeCompositionInstallationHead,
};
use std::{cell::Cell, rc::Rc};

#[path = "mirrored_present_target.rs"]
mod present;
#[path = "mirrored_retirement_target.rs"]
mod retirement;
#[path = "mirrored_topology_target.rs"]
mod topology;

pub(super) struct Head {
    pub(super) target: HeadRenderTarget,
    pub(super) pending: Option<crate::PendingRenderedFrame>,
    /// Buffer handle and first byte in this head's most recent native submission.
    #[cfg(all(test, feature = "experimental-panel-loan"))]
    pub(super) cpu_samples: Vec<(u64, u8)>,
    pub(super) prepared: Option<crate::BoxedRenderedPrimaryPlaneScanoutSubmission>,
    pub(super) content: Option<crate::LiveProductionScanoutContent>,
    pub(super) logical_checksum: Option<u64>,
    pub(super) presented: Option<crate::LiveProductionScanoutContent>,
    pub(super) custody: crate::PersistentScanoutCustody,
    pub(super) frames: OutputFramePresentationState,
    pub(super) last_serial: u64,
    pub(super) history: crate::LiveRendererSlotDamageHistory,
    /// Composed pictures, kept only for a test that asks to read them.
    composed: Option<crate::LiveCpuComposedFrame>,
    shown: Option<crate::LiveCpuComposedFrame>,
}

pub(super) struct MirroredTarget {
    pub(super) owner: crate::NativeFrameOwner,
    pub(super) outputs: BTreeMap<OutputId, Vec<usize>>,
    pub(super) heads: Vec<Head>,
    pub(super) queue: crate::DeferredNativeCompositions,
    pub(super) next: u64,
    pub(super) groups: BTreeMap<OutputId, LiveProductionMirrorGroupLifecycle>,
    pub(super) cohorts: BTreeMap<(OutputId, u64), crate::NativeOutputCohort>,
    pub(super) device: Device,
    pub(super) owners: Rc<Cell<usize>>,
    pub(super) wrong_target: Option<usize>,
    pub(super) refuse_reservation: bool,
    /// Refuse every batch at queueing, as a target whose repaint cannot be
    /// admitted does.
    pub(super) refuse_queue: bool,
    pub(super) image_refusal: Option<crate::LivePreviewImageRefusal>,
    /// Refuse every batch after this many were queued: a replacement that
    /// presents some outputs and then fails, partway through a resume.
    pub(super) refuse_queue_after: Option<usize>,
    pub(super) queued_batches: usize,
    pub(super) installed_heads: usize,
    pub(super) serial: u64,
    pub(super) recovering: BTreeSet<OutputId>,
    pub(super) preview_failures: BTreeMap<OutputId, crate::LivePreviewFrameFailure>,
    pub(super) preview_withdraw_ready: bool,
    pub(super) frame_service_available: bool,
    pub(super) retirements: Option<LiveProductionPageFlipTracker>,
    /// The outputs whose clock was asked for, once for each time.
    pub(super) clock_starts: Vec<OutputId>,
    pub(super) completion_inputs: VecDeque<(OutputId, usize)>,
    /// The refresh the displays are at, for those that count them.
    pub(super) refresh: Option<u64>,
    pub(super) images: BTreeMap<LiveRendererImageId, LiveRendererImageCustody<Vec<u8>, ()>>,
    pub(super) compose: bool,
}

impl MirroredTarget {
    pub(super) fn new(outputs: &[HeadlessOutput]) -> Self {
        let pairs: Vec<_> = outputs.iter().map(|output| (*output, 2)).collect();
        Self::with_heads(&pairs)
    }

    /// Each output with the number of its heads. One is an ordinary output: its
    /// generation has no cohort, as in production.
    pub(super) fn with_heads(outputs: &[(HeadlessOutput, usize)]) -> Self {
        let mut heads = Vec::new();
        let mut indices = BTreeMap::new();
        let mut groups = BTreeMap::new();
        for (output, count) in outputs {
            let start = heads.len();
            for index in start..start + count {
                heads.push(Head {
                    target: HeadRenderTarget {
                        output: output.id,
                        head: RenderHeadId::from_raw(index as u64 + 1),
                        target_generation: 1,
                        native_size: output.size,
                        scale: 1,
                        refresh_millihz: 60_000,
                        transform: OutputTransform::Normal,
                        mapping: OutputHeadMapping::Fit,
                    },
                    pending: None,
                    #[cfg(all(test, feature = "experimental-panel-loan"))]
                    cpu_samples: Vec::new(),
                    prepared: None,
                    content: None,
                    logical_checksum: None,
                    presented: None,
                    custody: Default::default(),
                    frames: OutputFramePresentationState::new(*output).unwrap(),
                    last_serial: 0,
                    history: crate::LiveRendererSlotDamageHistory::new(),
                    composed: None,
                    shown: None,
                });
            }
            indices.insert(output.id, (start..heads.len()).collect());
            groups.insert(
                output.id,
                LiveProductionMirrorGroupLifecycle::new(
                    output.id,
                    heads[start..].iter().map(|head| head.target.head),
                )
                .unwrap(),
            );
        }
        for group in groups.values_mut() {
            for head in group.heads().collect::<Vec<_>>() {
                group.mark_initialized(head);
            }
        }
        Self {
            owner: crate::NativeFrameOwner::new(),
            outputs: indices,
            heads,
            queue: Default::default(),
            next: 1,
            groups,
            cohorts: BTreeMap::new(),
            device: Device {
                destroyed: Cell::new(0),
                failing: Cell::new(None),
            },
            owners: Rc::new(Cell::new(0)),
            wrong_target: None,
            refuse_reservation: false,
            refuse_queue: false,
            image_refusal: None,
            refuse_queue_after: None,
            queued_batches: 0,
            installed_heads: 0,
            serial: 0,
            recovering: BTreeSet::new(),
            preview_failures: BTreeMap::new(),
            preview_withdraw_ready: true,
            frame_service_available: true,
            retirements: None,
            clock_starts: Vec::new(),
            completion_inputs: VecDeque::new(),
            refresh: None,
            images: BTreeMap::new(),
            compose: false,
        }
    }

    pub(super) fn settled_checksum(&self, output: OutputId) -> Option<u64> {
        let indices = &self.outputs[&output];
        crate::settled_mirror_checksum(
            self.owner,
            output,
            indices.len(),
            self.groups.get(&output),
            indices.iter().map(|index| {
                let head = &self.heads[*index];
                crate::SettledMirrorHead {
                    head: head.target.head,
                    target_generation: head.target.target_generation,
                    idle: !self.queue.pending(output)
                        && head.pending.is_none()
                        && head.prepared.is_none()
                        && head.custody.submitted().is_none()
                        && !head.custody.cleanup_pending(),
                    presented: head.presented,
                    displayed: head
                        .custody
                        .displayed()
                        .and_then(|value| value.correlation())
                        .and_then(|value| value.native),
                }
            }),
        )
    }

    pub(super) fn protected(&self, output: OutputId) -> bool {
        self.queue.protected(output)
            || self.outputs[&output].iter().any(|index| {
                let head = &self.heads[*index];
                (head.pending.is_some()
                    || head.prepared.is_some()
                    || head.custody.submitted().is_some())
                    && head
                        .content
                        .is_some_and(|content| content.requires_retirement())
            })
    }

    pub(super) fn ready(&self, output: OutputId) -> bool {
        !self.protected(output)
            && self.outputs[&output].iter().all(|index| {
                let head = &self.heads[*index];
                head.pending.is_none() && head.prepared.is_none() && head.custody.can_submit()
            })
    }

    pub(super) fn install(&mut self, output: OutputId) -> Result<(), &'static str> {
        let generation = self.queue.take_ready(output, None, None, None).unwrap();
        match crate::install_composition_generation(self, generation) {
            Ok(()) => Ok(()),
            Err((reason, generation)) => {
                assert!(self.queue.retain_refused(generation).is_ok());
                Err(reason)
            }
        }
    }

    pub(super) fn prepare(&mut self, output: OutputId) {
        let mirrored = self.outputs[&output].len() > 1;
        for index in &self.outputs[&output] {
            let head = &mut self.heads[*index];
            let frame = head.content.unwrap().frame().raw();
            let pending = head.pending.take().unwrap();
            #[cfg(all(test, feature = "experimental-panel-loan"))]
            head.cpu_samples.clear();
            // Worker completion is supplied. Image identity comes from the
            // actual queued layer; the allocation is a device-free stand-in.
            if let crate::PendingRenderedFrame::Mixed(frame, _) = &pending {
                if self.compose {
                    head.composed = Some(super::composition_test_target::compose(
                        frame,
                        head.target.native_size,
                    ));
                }
                for layer in &frame.layers {
                    #[cfg(all(test, feature = "experimental-panel-loan"))]
                    if let LiveOwnedMixedCompositionLayer::Cpu { buffer, .. } = layer
                        && let Some(&byte) = buffer.bytes.first()
                    {
                        head.cpu_samples.push((buffer.handle, byte));
                    }
                    if let LiveOwnedMixedCompositionLayer::DmaBuf {
                        image_id, frame, ..
                    } = layer
                    {
                        self.images.entry(*image_id).or_insert_with(|| {
                            let bytes = u64::from(frame.width) * u64::from(frame.height) * 4;
                            LiveRendererImageCustody::staged(vec![0; bytes as usize], None, bytes)
                        });
                    }
                }
            }
            let submission = copy_submission(
                pending,
                head.target,
                head.last_serial,
                frame * 16 + *index as u64 + 1,
                &self.owners,
            );
            if !mirrored {
                assert!(head.prepared.replace(submission).is_none());
                continue;
            }
            let native = submission.correlation().unwrap().native.unwrap();
            let candidate = sophia_engine::HeadFrameCandidate {
                candidate: sophia_engine::HeadFrameCandidateId::from_raw(
                    frame * 16 + *index as u64 + 1,
                ),
                output,
                scene_generation: frame,
                head: head.target.head,
                target_generation: native.target_generation(),
                logical_content_checksum: head.logical_checksum.unwrap(),
            };
            assert!(matches!(
                self.cohorts
                    .get_mut(&(output, frame))
                    .unwrap()
                    .mark_prepared(candidate),
                sophia_engine::OutputPresentationTransition::Accepted
                    | sophia_engine::OutputPresentationTransition::PhaseReady
            ));
            assert!(head.prepared.replace(submission).is_none());
        }
        for index in &self.outputs[&output] {
            let head = &mut self.heads[*index];
            let frame = head.content.unwrap().frame();
            let mut cohort = mirrored.then(|| {
                let cohort = self.cohorts.get_mut(&(output, frame.raw())).unwrap();
                assert!(cohort.all_prepared());
                cohort
            });
            head.custody
                .accept_submission(head.prepared.take().unwrap())
                .unwrap();
            if let Some(cohort) = &mut cohort {
                assert!(matches!(
                    cohort.mark_submitted(head.target.head),
                    sophia_engine::OutputPresentationTransition::Accepted
                        | sophia_engine::OutputPresentationTransition::PhaseReady
                ));
            }
            assert!(matches!(
                self.groups
                    .get_mut(&output)
                    .unwrap()
                    .mark_submitted(head.target.head, frame),
                crate::LiveProductionMirrorHeadTransition::Accepted
                    | crate::LiveProductionMirrorHeadTransition::GroupReady
            ));
            head.frames.promote_rendering_to_submitted().unwrap();
        }
        if let Some(retirements) = self.retirements.as_mut() {
            let frame = self.groups[&output].logically_submitted_frame().unwrap();
            retirements.submit(output, frame.raw()).unwrap();
        }
    }

    pub(super) fn flip(&mut self, output: OutputId, sibling: usize) {
        let index = self.outputs[&output][sibling];
        let mirrored = self.outputs[&output].len() > 1;
        let head = &mut self.heads[index];
        let frame = head.content.unwrap().frame();
        self.serial += 1;
        let result = crate::complete_mirror_head(
            &self.device,
            &mut head.custody,
            self.groups.get_mut(&output).unwrap(),
            self.cohorts.get_mut(&(output, frame.raw())),
            crate::MirrorCompletionWitness {
                // Each display counts for itself, so siblings differ.
                clock: self.refresh.map(|refresh| {
                    crate::LiveNativePresentClockSample {
                        source: crate::LiveNativePresentClockSource {
                            owner: 1,
                            incarnation: index as u64 + 1,
                        },
                        ust_usec: self.serial * 1000,
                        msc: refresh + 1_000 * sibling as u64,
                    }
                    .into()
                }),
                expected: self.owner.frame(
                    output,
                    head.target.head,
                    head.target.target_generation,
                    frame.raw(),
                ),
                callback: crate::LivePageFlipCallback {
                    output,
                    head: head.target.head,
                    frame_serial: self.serial,
                },
                last_callback_serial: Some(head.last_serial),
                ust_usec: self.serial * 1000,
            },
        );
        let crate::PersistentFlipOutcome::Presented {
            previous_cleanup, ..
        } = result.physical
        else {
            panic!("physical refusal: {:?}", result.physical)
        };
        if let Some(cleanup) = previous_cleanup {
            assert!(cleanup.released);
            let identity = cleanup.correlation.unwrap().native.unwrap();
            if mirrored {
                self.cohorts
                    .get_mut(&(output, identity.frame()))
                    .unwrap()
                    .mark_cleanup_complete(identity.head());
            }
        }
        assert!(result.logical.is_some());
        head.last_serial = self.serial;
        head.presented = head.content;
        if let Some(picture) = head.composed.take() {
            head.shown = Some(picture);
        }
        let presented = head.frames.mark_presented().unwrap();
        head.history.record(
            crate::LiveRendererFrameSlotId::from_index((frame.raw() % 2) as usize).unwrap(),
            presented.snapshot,
        );
        if result.logical == Some(crate::LiveProductionMirrorHeadTransition::GroupReady)
            && let Some(retirements) = self.retirements.as_mut()
        {
            let (serial, ust) = self.groups[&output].flip_timing().unwrap();
            let content = head.presented.unwrap();
            retirements
                .observe_native_page_flip(
                    output,
                    serial,
                    ust,
                    Some(crate::LiveProductionNativeRetirementContent {
                        content,
                        submission: frame.raw(),
                        direct: false,
                        layout_witness: None,
                        clocks: self.cohorts[&(output, frame.raw())].clocks(),
                    }),
                )
                .unwrap();
        }
        self.cohorts
            .retain(|_, cohort| !cohort.generation_releasable());
    }

    /// Each head of an output with its picture since its own last completed flip,
    /// in the order that `flip` counts them.
    pub(super) fn shown_heads(
        &self,
        output: OutputId,
    ) -> Vec<(RenderHeadId, Option<&crate::LiveCpuComposedFrame>)> {
        self.outputs[&output]
            .iter()
            .map(|index| &self.heads[*index])
            .map(|head| (head.target.head, head.shown.as_ref()))
            .collect()
    }

    pub(super) fn drain(&mut self) {
        for output in self.outputs.keys().copied().collect::<Vec<_>>() {
            if self.queue.pending(output) {
                self.install(output).unwrap();
                self.prepare(output);
                self.flip(output, 1);
                self.flip(output, 0);
            }
        }
    }

    pub(super) fn teardown(&mut self) {
        self.queue.clear();
        self.images.clear();
        for head in &mut self.heads {
            head.pending = None;
            assert!(head.prepared.is_none());
            if head.custody.submitted().is_some() {
                assert!(
                    head.custody
                        .discard_submitted(&self.device)
                        .unwrap()
                        .released
                );
            }
            if head.custody.displayed().is_some() {
                assert!(
                    head.custody
                        .retire_displayed(&self.device)
                        .unwrap()
                        .unwrap()
                        .released
                );
            }
            assert!(!head.custody.cleanup_pending());
        }
        assert_eq!(self.owners.get(), 0);
    }
}

impl CompositionInstaller for MirroredTarget {
    fn current_heads(
        &self,
        installation: CompositionInstallation,
    ) -> Vec<NativeCompositionInstallationHead> {
        self.outputs[&installation.output]
            .iter()
            .map(|index| {
                let head = &self.heads[*index];
                NativeCompositionInstallationHead {
                    index: *index,
                    identity: self.owner.frame(
                        installation.output,
                        head.target.head,
                        head.target.target_generation
                            + u64::from(self.wrong_target == Some(*index)),
                        installation.frame.raw(),
                    ),
                    prepared_cleanup_available: head.prepared.is_none(),
                    protected_frames: [
                        head.content.filter(|_| head.pending.is_some()),
                        None,
                        head.content.filter(|_| head.custody.submitted().is_some()),
                    ]
                    .map(|content| {
                        content
                            .filter(|content| content.requires_retirement())
                            .map(|content| content.frame())
                    }),
                }
            })
            .collect()
    }
    fn reserve(
        &mut self,
        installation: CompositionInstallation,
        current: &[NativeCompositionInstallationHead],
    ) -> Result<(), &'static str> {
        let lifecycle = if self.refuse_reservation {
            None
        } else {
            self.groups.get_mut(&installation.output)
        };
        if !installation.mirrored {
            // An ordinary output reserves no cohort, and its group of one only
            // counts the flip.
            let group = lifecycle.ok_or("test target refuses the reservation")?;
            return (group.begin(installation.frame)
                == crate::LiveProductionMirrorGroupBegin::Started)
                .then_some(())
                .ok_or("test target could not begin a single head");
        }
        if let Some(cohort) =
            crate::reserve_composition_lifecycle(installation, current, lifecycle)?
        {
            self.cohorts.insert(
                (installation.output, installation.frame.raw()),
                cohort.into(),
            );
        }
        Ok(())
    }
    fn install_head(
        &mut self,
        installation: CompositionInstallation,
        queued: LiveProductionQueuedMirrorHeadFrame,
    ) {
        assert_eq!(
            installation.mirrored,
            self.outputs[&installation.output].len() > 1
        );
        assert!(
            !installation.mirrored
                || matches!(
                    queued.frame.direct_scanout,
                    sophia_engine::DirectScanoutVerdict::CompositionRequired("mirror_cohort")
                )
        );
        let head = &mut self.heads[queued.head_index];
        assert!(head.pending.is_none() && head.prepared.is_none());
        head.frames
            .queue(queued.output_damage_snapshot.unwrap())
            .unwrap();
        head.frames.mark_rendering().unwrap();
        head.content = Some(queued.content);
        // Present content carries transaction identity; the installed generation
        // carries the composition checksum shared by its physical heads.
        head.logical_checksum = installation.checksum;
        head.pending = Some(crate::PendingRenderedFrame::Mixed(
            queued.frame,
            Some(queued.identity),
        ));
        self.installed_heads += 1;
    }
}

impl composition_target::PolicyPresentationTarget for MirroredTarget {
    fn prepare_preview_images(
        &mut self,
        demand: &BTreeMap<LiveRendererImageId, (SurfaceId, BTreeSet<OutputId>)>,
    ) -> Result<(), crate::LivePreviewImageRefusal> {
        // This fixture owns CPU sources only; it cannot fabricate GPU imports.
        match demand.keys().next().copied() {
            Some(image) => Err(crate::LivePreviewImageRefusal::Missing { image }),
            None => Ok(()),
        }
    }
}

impl NativeCompositionTarget for MirroredTarget {
    fn start_present_clock(&mut self, output: OutputId) {
        self.clock_starts.push(output);
    }
    fn frame_owner(&self) -> crate::NativeFrameOwner {
        self.owner
    }
    fn frame_service_available(&self) -> bool {
        self.frame_service_available
    }
    fn output_recovering(&self, output: OutputId) -> bool {
        self.recovering.contains(&output)
    }
    fn composed_on_every_head(&self, output: OutputId) -> bool {
        self.outputs[&output].iter().all(|&index| {
            self.heads[index].presented.is_some_and(|content| {
                !matches!(content, crate::LiveProductionScanoutContent::Cpu { .. })
            })
        })
    }
    fn head_targets(&self, output: OutputId) -> Vec<HeadRenderTarget> {
        self.outputs[&output]
            .iter()
            .map(|index| self.heads[*index].target)
            .collect()
    }
    fn has_in_flight_direct(&self) -> bool {
        false
    }
    fn required_outputs_ready(&self, outputs: &BTreeSet<OutputId>) -> bool {
        outputs.iter().all(|output| self.ready(*output))
    }
    fn queue_retained_batch(
        &mut self,
        frames: Vec<(OutputId, Vec<crate::LiveProductionHeadCompositionFrame>)>,
        required: &BTreeSet<OutputId>,
    ) -> Result<BTreeMap<OutputId, crate::LiveProductionNativeFrameId>, Box<dyn std::error::Error>>
    {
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
        self.outputs.keys().any(|output| self.protected(*output))
    }
    fn presented_frame_id(&self, output: OutputId) -> Option<crate::LiveProductionNativeFrameId> {
        let indices = self.outputs.get(&output)?;
        let frame = self.heads[*indices.first()?].presented?.frame();
        indices
            .iter()
            .all(|index| {
                self.heads[*index]
                    .presented
                    .is_some_and(|content| content.frame() == frame)
            })
            .then_some(frame)
    }
    fn presented_frame(&self, output: OutputId) -> Option<&OutputFrameDamageSnapshot> {
        self.presented_head_frames(output).into_iter().next()?
    }
    fn presented_head_frames(&self, output: OutputId) -> Vec<Option<&OutputFrameDamageSnapshot>> {
        // As production does: the primary first, then the head table's order.
        let primary = self.groups.get(&output).map(|group| group.primary_head());
        let mut heads = self
            .outputs
            .get(&output)
            .into_iter()
            .flatten()
            .map(|index| &self.heads[*index])
            .collect::<Vec<_>>();
        heads.sort_by_key(|head| Some(head.target.head) != primary);
        heads.iter().map(|head| head.frames.presented()).collect()
    }
    fn every_presented_head(
        &self,
        output: OutputId,
        mut check: impl FnMut(HeadRenderTarget, &OutputFrameDamageSnapshot) -> bool,
    ) -> bool {
        let indices = self.outputs.get(&output).map_or(&[][..], Vec::as_slice);
        !indices.is_empty()
            && indices.iter().all(|index| {
                let head = &self.heads[*index];
                head.frames
                    .presented()
                    .is_some_and(|frame| check(head.target, frame))
            })
    }
}

impl MirroredTarget {
    pub(super) fn queue_scene_batch(
        &mut self,
        frames: Vec<(OutputId, Vec<crate::LiveProductionHeadCompositionFrame>)>,
        required: &BTreeSet<OutputId>,
        content: crate::LiveProductionHeadCompositionContent,
    ) -> Result<BTreeMap<OutputId, crate::LiveProductionNativeFrameId>, Box<dyn std::error::Error>>
    {
        if let Some(refusal) = self.image_refusal.take() {
            return Err(refusal.into());
        }
        if self.refuse_queue
            || self
                .refuse_queue_after
                .is_some_and(|after| self.queued_batches >= after)
        {
            return Err("test target refuses the batch".into());
        }
        self.queued_batches += 1;
        let states = self
            .outputs
            .iter()
            .map(|(output, indices)| {
                let primary = &self.heads[indices[0]];
                (
                    *output,
                    crate::NativeCompositionOutput {
                        targets: indices
                            .iter()
                            .map(|index| (*index, self.heads[*index].target))
                            .collect(),
                        ready: self.ready(*output),
                        protected: self.protected(*output),
                        available: true,
                        newest: [None, None, None, primary.presented],
                        settled_mirror_checksum: self.settled_checksum(*output),
                    },
                )
            })
            .collect();
        let generations = crate::prepare_native_composition_batch(
            frames,
            required,
            &states,
            self.owner,
            &mut self.next,
            content,
        )
        .map_err(|(reason, _owners)| reason)?;
        self.queue
            .admit_batch(generations, &self.outputs.keys().copied().collect())
            .map_err(|(reason, _owners)| reason.into())
    }
}

impl composition_target::PreviewRecoveryTarget for MirroredTarget {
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
                drop(
                    self.queue
                        .take_ready(failure.output, None, None, None)
                        .unwrap(),
                );
            }
            for &index in &self.outputs[&failure.output] {
                let head = &mut self.heads[index];
                if head
                    .content
                    .is_some_and(|content| content.frame() == failure.frame)
                {
                    assert!(head.custody.submitted().is_none());
                    assert!(head.prepared.is_none());
                    head.pending = None;
                    head.content = None;
                    head.frames.discard_pending();
                    head.frames.discard_rendering();
                }
            }
            if self.groups[&failure.output].active_frame() == Some(failure.frame) {
                assert!(
                    self.groups
                        .get_mut(&failure.output)
                        .unwrap()
                        .withdraw_unsubmitted(failure.frame)
                );
            }
        }
        Ok(self.preview_withdraw_ready)
    }
    fn queue_preview_present_replacement(
        &mut self,
        failure: crate::LivePreviewFrameFailure,
        transaction: Option<TransactionId>,
        batches: Vec<(OutputId, Vec<crate::LiveProductionHeadCompositionFrame>)>,
    ) -> Result<BTreeMap<OutputId, crate::LiveProductionNativeFrameId>, Box<dyn std::error::Error>>
    {
        assert_eq!(self.preview_failures.get(&failure.output), Some(&failure));
        assert!(self.preview_withdraw_ready);
        assert_eq!(batches.len(), 1);
        assert_eq!(batches[0].0, failure.output);
        self.recovering.remove(&failure.output);
        let required = BTreeSet::from([failure.output]);
        let result = match transaction {
            Some(transaction) => self.queue_scene_batch(
                batches,
                &required,
                crate::LiveProductionHeadCompositionContent::MixedPresent(transaction),
            ),
            None => self.queue_retained_batch(batches, &required),
        };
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
        image: sophia_renderer_live::LiveRendererImageId,
    ) -> Result<usize, crate::LiveRendererScanoutBufferExportDetail> {
        Ok(usize::from(self.images.remove(&image).is_some()))
    }
}
