//! Two independent streams. A route borrows all three stores of the same
//! epoch and the current table, so publication cannot interleave with intake.
use super::*;
use crate::{
    ContentAllocationError, ContentAllocationStore, OutputBindingKey, OutputBindings,
    OutputPanelRole,
};
use ContentCandidateError as Error;
use ContentFrameRequestAdmission as Admission;
use sophia_protocol::shell_files::ShellFileKind;

pub struct OutputFrameRoutes<'a> {
    pub(in crate::shell_content) bindings: &'a OutputBindings,
    pub(in crate::shell_content) allocations: &'a ContentAllocationStore,
    pub(in crate::shell_content) candidates: &'a mut ContentCandidateStore,
    pub(in crate::shell_content) resources: &'a mut ContentResourceStore,
}

#[derive(Clone, Copy)]
pub(in crate::shell_content::candidates) struct Shown {
    binding: OutputBindingKey,
    pictures: [Option<ContentResourceId>; 2],
}

impl CreditStreams {
    pub(in crate::shell_content::candidates) fn record_output_presentation(
        &mut self,
        candidate: &Candidate,
    ) {
        if let Some(shown) = self.outputs.iter_mut().flatten().find(|s| {
            s.binding.output == candidate.begin.output
                && s.binding.binding_generation == candidate.begin.facts_generation
        }) {
            shown.pictures =
                std::array::from_fn(|i| candidate.placements.get(i).map(|p| p.resource));
        }
    }
}

impl OutputFrameRoutes<'_> {
    fn route(&self, output: ContentOutputId, generation: u64) -> Result<OutputBindingKey, Error> {
        self.bindings
            .resolve(output, generation)
            .map_err(|error| match error {
                ContentAllocationError::Malformed => Error::Malformed,
                ContentAllocationError::OutputLost => Error::OutputLost,
                ContentAllocationError::Budget => Error::Budget,
                _ => Error::Stale,
            })
    }

    /// Reserve the refusal or the reply and lifetime close before consume.
    pub fn open(
        &mut self,
        transaction: TransactionId,
        key: FrameStreamKey,
        now: u64,
        room: usize,
        consume: impl FnOnce(),
    ) -> Result<Admission, Error> {
        self.control(
            transaction,
            key,
            ShellFileKind::FrameStreamOpen,
            now,
            room,
            consume,
        )
    }

    pub fn close(
        &mut self,
        transaction: TransactionId,
        key: FrameStreamKey,
        now: u64,
        room: usize,
        consume: impl FnOnce(),
    ) -> Result<Admission, Error> {
        self.control(
            transaction,
            key,
            ShellFileKind::FrameStreamClose,
            now,
            room,
            consume,
        )
    }

    fn control(
        &mut self,
        transaction: TransactionId,
        key: FrameStreamKey,
        kind: ShellFileKind,
        now: u64,
        room: usize,
        consume: impl FnOnce(),
    ) -> Result<Admission, Error> {
        if !key.valid() {
            return Err(Error::Malformed);
        }
        let room = self
            .candidates
            .frame_admission_room(transaction, key.grant, now, room)?;
        if room == 0 {
            return Ok(Admission::Deferred);
        }
        let result = self
            .route(key.output, key.facts_generation)
            .and_then(|binding| {
                if kind == ShellFileKind::FrameStreamClose {
                    return self.candidates.close_frame_stream(transaction, key, now);
                }
                let allocations = self.allocations.snapshots();
                if !allocations.iter().any(|a| {
                    a.role == 1
                        && a.edge == 1
                        && a.output == key.output
                        && a.allocation == key.allocation
                }) {
                    return Err(Error::Stale);
                }
                let context = ContentCandidateContext {
                    output: key.output,
                    facts_generation: key.facts_generation,
                    interaction_generation: 0,
                    allocations: &allocations,
                };
                self.candidates.open_frame_stream_with_room(
                    transaction,
                    key,
                    1,
                    context,
                    now,
                    room,
                )?;
                let shown = &mut self.candidates.streams.outputs[usize::from(binding.source - 1)];
                if shown.is_none_or(|s| s.binding != binding) {
                    *shown = Some(Shown {
                        binding,
                        pictures: [None; 2],
                    });
                }
                Ok(())
            });
        consume();
        Ok(self
            .candidates
            .finish_frame_control(transaction, key, kind, result))
    }

    /// Submitted pictures still owe their real terminal. Cancelling an
    /// assembly or pending frame never replenishes the retiring stream.
    pub fn reconcile(&mut self, now: u64) -> Result<(), Error> {
        let allocations = self.allocations.snapshots();
        let mut contexts = Vec::new();
        for slot in &mut self.candidates.streams.outputs {
            let Some(shown) = *slot else { continue };
            let binding = shown.binding;
            let output = binding.output;
            if self.bindings.current(binding) {
                contexts.push(ContentCandidateContext {
                    output,
                    facts_generation: binding.binding_generation,
                    interaction_generation: 0,
                    allocations: &allocations,
                });
            } else {
                *slot = None;
            }
        }
        self.candidates.reconcile_frame_streams(&contexts, now)?;
        let losing: Vec<_> = self
            .candidates
            .streams
            .entries
            .values()
            .filter_map(|entry| {
                let key = entry.ledger.key()?;
                (!contexts
                    .iter()
                    .any(|ctx| ContentCandidateStore::stream_context_matches(key, ctx)))
                .then_some(key.output)
            })
            .collect();
        for output in losing {
            self.candidates
                .reject_assembly(output, Error::AllocationLost);
            self.candidates
                .reject_pending(output, ContentReason::AllocationLost);
        }
        Ok(())
    }

    fn validate(&self, frame: &ContentFrameCommit) -> Result<(), Error> {
        let scene = &frame.scene;
        let binding = self.route(scene.output, scene.facts_generation)?;
        let key = self
            .candidates
            .frame_stream_key(scene.output)
            .ok_or(Error::Stale)?;
        if key.stream_id != scene.pacing_permit || key.facts_generation != scene.facts_generation {
            return Err(Error::Stale);
        }
        self.candidates.validate_frame_scene(frame)?;
        let shown = self.candidates.streams.outputs[usize::from(binding.source - 1)]
            .filter(|s| s.binding == binding)
            .ok_or(Error::Stale)?;
        if !(1..=2).contains(&scene.surfaces.len()) {
            return Err(Error::Malformed);
        }
        commit::validate_change(shown.pictures, frame)?;
        let allocations = self.allocations.snapshots();
        for (i, (surface, placement)) in scene.surfaces.iter().zip(&scene.placements).enumerate() {
            let live = allocations
                .iter()
                .find(|a| a.allocation == surface.allocation)
                .ok_or(Error::Stale)?;
            let target = self
                .resources
                .picture_target(placement.resource)
                .ok_or(Error::Stale)?;
            let role = if i == 0 {
                OutputPanelRole::Bar
            } else {
                OutputPanelRole::Popout
            };
            if live.output != scene.output
                || live.role != i as u16 + 1
                || surface.role != live.role
                || (i == 0 && live.allocation != key.allocation)
                || (i == 1 && live.parent != key.allocation)
                || target.binding != binding
                || target.allocation != live.allocation
                || target.role != role
            {
                return Err(Error::Malformed);
            }
        }
        Ok(())
    }

    /// Complete scene referencing already accepted pull pictures. No new
    /// byte loan or ring copy is started by a frame commit.
    pub fn commit(
        &mut self,
        input: &mut Option<ContentFrameCommit>,
        now: u64,
        room: usize,
    ) -> Result<Admission, Error> {
        let frame = input.as_ref().ok_or(Error::Stale)?;
        let begin = frame.begin();
        if begin.facts_generation == 0 {
            return Err(Error::Malformed);
        }
        let invalid = self.validate(frame).err();
        let owner = ContentRetireOwner {
            grant: begin.grant,
            output: begin.output,
            candidate_generation: begin.candidate_generation,
        };
        let result = self.candidates.admit_frame_begin_with(
            frame.transaction,
            begin,
            now,
            room,
            invalid,
            || {
                self.resources.validate_frame_cpu_layers(
                    owner,
                    &frame.scene.placements,
                    None,
                    frame.retire.map(|r| r.resource),
                )?;
                let retire = if let Some(retire) = frame.retire {
                    let token = ContentRetireToken::default();
                    self.resources.reserve_retire(owner, retire, &token)?;
                    Some((retire, token))
                } else {
                    None
                };
                Ok(FrameAdmissionReservation {
                    copy_job: None,
                    commit: Some(FrameCommitState { retire }),
                })
            },
            || {},
        )?;
        if result != Admission::Deferred {
            let frame = input.take().expect("admitted frame");
            if result == Admission::Accepted {
                self.candidates
                    .install_frame_scene(frame.scene, frame.target_flags);
            }
        }
        Ok(result)
    }

    pub fn finish(
        &mut self,
        output: ContentOutputId,
        generation: u64,
        interaction_generation: u64,
        now: u64,
    ) -> Result<(), Error> {
        let allocations = self.allocations.snapshots();
        let context = self
            .candidates
            .frame_stream_key(output)
            .filter(|k| self.route(output, k.facts_generation).is_ok())
            .map(|k| ContentCandidateContext {
                output,
                facts_generation: k.facts_generation,
                interaction_generation,
                allocations: &allocations,
            });
        self.candidates
            .finish_frame_commit(output, generation, context, self.resources, now)
    }
}
