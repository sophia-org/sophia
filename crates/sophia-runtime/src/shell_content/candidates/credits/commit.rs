//! Complete scene intake over the existing stream, candidate and copy owners.
use super::*;

/// Internal SFT input, not an allocated wire record or negotiated opener.
#[derive(Debug)]
pub struct ContentFrameCommit {
    pub transaction: TransactionId,
    pub scene: ContentCandidate,
    /// One word for each of the scene's targets, in the same order.
    pub target_flags: Vec<u32>,
    pub image: Option<crate::OwnedCopyImageRequest>,
    pub retire: Option<ContentRetireOnPresent>,
}

/// Whether complete input remains queued, was accepted, or received a reserved refusal.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ContentFrameAdmission {
    Deferred,
    Accepted { copy_job: Option<u64> },
    Refused(ContentCandidateError),
}

#[derive(Default)]
pub(crate) struct FrameAdmissionReservation {
    pub copy_job: Option<u64>,
    pub commit: Option<FrameCommitState>,
}

pub(crate) struct FrameCommitState {
    pub retire: Option<(ContentRetireOnPresent, ContentRetireToken)>,
}

impl ContentFrameCommit {
    pub(crate) fn begin(&self) -> ContentCandidateBegin {
        ContentCandidateBegin {
            grant: self.scene.grant,
            candidate_generation: self.scene.candidate_generation,
            output: self.scene.output,
            facts_generation: self.scene.facts_generation,
            pacing_permit: self.scene.pacing_permit,
            interaction_generation: self.scene.interaction_generation,
            surface_count: self.scene.surfaces.len().try_into().unwrap_or(u32::MAX),
            placement_count: self.scene.placements.len().try_into().unwrap_or(u32::MAX),
            target_count: self.scene.targets.len().try_into().unwrap_or(u32::MAX),
        }
    }
}

impl ContentCandidateStore {
    pub(crate) fn validate_frame_scene(
        &self,
        commit: &ContentFrameCommit,
    ) -> Result<(), ContentCandidateError> {
        let scene = &commit.scene;
        let bytes = 40usize
            .saturating_add(scene.surfaces.len().saturating_mul(64))
            .saturating_add(scene.placements.len().saturating_mul(32))
            .saturating_add(scene.targets.len().saturating_mul(48));
        if commit.target_flags.len() != scene.targets.len()
            || !self.allowed_surface_count(scene.surfaces.len())
            || scene.placements.len() > self.limits.max_candidate_placements as usize
            || scene.targets.len() > self.limits.max_candidate_targets as usize
            || bytes > self.limits.max_candidate_bytes as usize
            || !valid_rows(
                &scene.surfaces,
                &scene.placements,
                &scene.targets,
                self.limits.max_margin_logical,
                self.profile,
            )
            || commit.image.is_some_and(|image| {
                !scene
                    .placements
                    .iter()
                    .any(|p| p.resource == image.resource)
            })
        {
            return Err(ContentCandidateError::Malformed);
        }
        if let Some(shown) = self.streams.shown {
            validate_change(shown, commit)?;
        }
        if commit.retire.is_some_and(|retire| {
            retire.retire_transaction == commit.transaction
                || scene
                    .placements
                    .iter()
                    .any(|p| p.resource == retire.resource)
        }) {
            return Err(ContentCandidateError::Stale);
        }
        Ok(())
    }

    /// Both vectors passed `validate_frame_scene` as one commit.
    pub(crate) fn install_frame_scene(&mut self, scene: ContentCandidate, target_flags: Vec<u32>) {
        let assembly = self
            .assemblies
            .get_mut(&scene.output)
            .expect("admitted complete scene");
        assert!(assembly.commit.is_some(), "complete input reservation");
        assembly.surfaces = scene.surfaces;
        assembly.placements = scene.placements;
        assembly.targets = scene.targets;
        assembly.target_flags = target_flags;
    }

    /// A complete scene ready for fresh validation, not a renderer submission.
    pub fn ready_frame_commit(&self) -> Option<(ContentOutputId, u64)> {
        self.assemblies.iter().find_map(|(output, assembly)| {
            (assembly.commit.is_some() && assembly.copy.is_none())
                .then_some((*output, assembly.begin.candidate_generation))
        })
    }

    /// Validate complete intent against the owner's current facts and allocations.
    /// Copy settlement only removes the read gate; it never supplies this context.
    /// An absent output context rejects the ready scene with AllocationLost.
    ///
    /// # Errors
    /// Returns Budget while copying, Stale for a missing/non-complete input,
    /// or the ordinary candidate validation error. A rejected scene retains
    /// its reserved terminal and private-image cleanup obligations.
    pub fn finish_frame_commit(
        &mut self,
        output: ContentOutputId,
        generation: u64,
        context: Option<ContentCandidateContext<'_>>,
        resources: &ContentResourceStore,
        now: u64,
    ) -> Result<(), ContentCandidateError> {
        #[cfg(feature = "experimental-panel-transfer")]
        self.check_panel_pair(resources)?;
        let assembly = self
            .assemblies
            .get(&output)
            .ok_or(ContentCandidateError::Stale)?;
        if assembly.commit.is_none() || assembly.begin.candidate_generation != generation {
            return Err(ContentCandidateError::Stale);
        }
        let end = ContentCandidateEnd {
            grant: assembly.begin.grant,
            candidate_generation: generation,
            surface_count: assembly.begin.surface_count,
            placement_count: assembly.begin.placement_count,
            target_count: assembly.begin.target_count,
        };
        let Some(context) = context else {
            self.check_grant(end.grant)?;
            self.time(now)?;
            self.expire(now)?;
            let output = self.end_output(generation)?;
            self.reject_assembly(output, ContentCandidateError::AllocationLost);
            return Err(ContentCandidateError::AllocationLost);
        };
        self.end_inner(
            assembly.transaction,
            end,
            context,
            CandidateAuthority::Legacy,
            resources,
            now,
        )
    }
}

/// Closing a popout uses the same predecessor rule as replacing its
/// picture. The earlier resource stays named through a failed scene.
pub(super) fn validate_change(
    shown: [Option<ContentResourceId>; 2],
    commit: &ContentFrameCommit,
) -> Result<(), ContentCandidateError> {
    let scene = &commit.scene;
    if commit.image.is_some()
        || scene.placements.len() != scene.surfaces.len()
        || scene.placements.iter().enumerate().any(|(i, p)| {
            usize::from(p.surface_index) != i || p.destination_x_px != 0 || p.destination_y_px != 0
        })
    {
        return Err(ContentCandidateError::Malformed);
    }
    let next = [
        Some(scene.placements[0].resource),
        scene.placements.get(1).map(|p| p.resource),
    ];
    let mut changes = shown
        .into_iter()
        .zip(next)
        .filter(|(old, next)| old != next);
    let predecessor = changes.next().and_then(|(old, _)| old);
    if changes.next().is_some()
        || (shown[1].is_some() && next[1].is_none() && commit.retire.is_none())
        || commit
            .retire
            .as_ref()
            .is_some_and(|r| Some(r.resource) != predecessor)
    {
        return Err(ContentCandidateError::Stale);
    }
    Ok(())
}
