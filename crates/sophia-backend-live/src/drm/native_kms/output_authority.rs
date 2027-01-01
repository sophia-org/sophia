use crate::prelude::*;
use crate::{LibdrmNativeOutputCapability, LibdrmNativeOutputTiming, NativeMirrorGrouping};
use sophia_engine::{HeadRenderTarget, HeadlessOutput, RenderHeadId};
use sophia_protocol::{
    DisplayHeadId, DisplayModeId, MAX_OUTPUT_AUTHORITY_MODES_PER_HEAD, OutputAuthoritySnapshot,
    OutputGroupMember, OutputHeadDescriptor, OutputHeadMapping, OutputLogicalGroupState,
    OutputModeDescriptor, OutputTopologyCandidate, OutputTransformSet, OutputVrrPolicy, Rect,
};
use std::collections::BTreeSet;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum LiveOutputAuthorityProjectionError {
    InvalidEpoch,
    Empty,
    NativeCapability(String),
    MissingOpaqueHead(String),
    MissingOutput(OutputId),
    MissingCapability(DisplayHeadId),
    MissingMode(DisplayHeadId),
    ModeExtentUnsupported(DisplayHeadId),
    InvalidLogicalGeometry(OutputId),
    InvalidSnapshot(sophia_protocol::OutputTopologyCandidateError),
    InvalidCandidate(sophia_protocol::OutputTopologyCandidateError),
    CandidateSnapshotMismatch,
    GenerationExhausted,
    OutputIdentityExhausted,
    InvalidMirrorGrouping(crate::NativeMirrorGroupingError),
}

impl core::fmt::Display for LiveOutputAuthorityProjectionError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for LiveOutputAuthorityProjectionError {}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LiveOutputAuthorityHeadTarget {
    pub head: RenderHeadId,
    pub target_generation: u64,
    pub output: OutputId,
    pub timing: LibdrmNativeOutputTiming,
    pub native_size: Size,
    pub transform: sophia_protocol::OutputTransform,
    pub mapping: OutputHeadMapping,
    pub vrr: OutputVrrPolicy,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LiveOutputAuthorityDisabledHead {
    pub head: RenderHeadId,
    pub target_generation: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LiveOutputAuthorityLogicalViewport {
    pub output: OutputId,
    pub logical: Rect,
}

impl LiveOutputAuthorityLogicalViewport {
    /// Viewports are in desktop units. Native output extents are in pixels.
    pub fn matches_output(&self, output: &HeadlessOutput) -> bool {
        let Ok(scale) = i32::try_from(output.scale) else {
            return false;
        };
        self.output == output.id
            && ceil_div_positive(output.size.width, scale) == Some(self.logical.width)
            && ceil_div_positive(output.size.height, scale) == Some(self.logical.height)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LiveResolvedOutputTopology {
    pub primary_output: OutputId,
    /// Ordered first member of each logical group. Its vblank owns logical
    /// presentation and refresh reporting; other members pace independently.
    pub primary_heads: BTreeMap<OutputId, RenderHeadId>,
    pub outputs: Vec<HeadlessOutput>,
    /// Desktop-space origin and extent for each logical output. `HeadlessOutput`
    /// intentionally has no position, so retaining only that value would make
    /// an extended desktop indistinguishable from several overlapping outputs.
    pub logical_viewports: Vec<LiveOutputAuthorityLogicalViewport>,
    /// Connected native heads omitted from the candidate's enabled target set.
    ///
    /// Disabling one of these is a physical KMS effect and therefore belongs to
    /// the same prepare/apply/rollback transaction as every enabled target. It
    /// must not disappear merely because it has no replacement render target.
    pub disabled_heads: Vec<LiveOutputAuthorityDisabledHead>,
    pub targets: Vec<LiveOutputAuthorityHeadTarget>,
    pub mirror_grouping: NativeMirrorGrouping,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LiveLogicalOutputAllocator {
    next: u64,
}

impl LiveLogicalOutputAllocator {
    pub fn after(outputs: impl IntoIterator<Item = OutputId>) -> Option<Self> {
        let maximum = outputs.into_iter().map(OutputId::raw).max().unwrap_or(0);
        Some(Self {
            next: maximum.checked_add(1)?.max(1),
        })
    }

    pub fn mint(&mut self) -> Option<OutputId> {
        let output = OutputId::from_raw(self.next);
        self.next = self.next.checked_add(1)?;
        output.is_valid().then_some(output)
    }
}

pub fn project_live_output_authority_snapshot(
    capabilities: &[LibdrmNativeOutputCapability],
    outputs: &[HeadlessOutput],
    topology_epoch: u64,
) -> Result<OutputAuthoritySnapshot, LiveOutputAuthorityProjectionError> {
    if topology_epoch == 0 {
        return Err(LiveOutputAuthorityProjectionError::InvalidEpoch);
    }
    if capabilities.is_empty() || outputs.is_empty() {
        return Err(LiveOutputAuthorityProjectionError::Empty);
    }
    let output_map = outputs
        .iter()
        .map(|output| (output.id, *output))
        .collect::<BTreeMap<_, _>>();
    let mut sorted = capabilities.iter().collect::<Vec<_>>();
    sorted.sort_by_key(|capability| {
        capability
            .head()
            .map_or(u64::MAX, sophia_engine::RenderHeadId::raw)
    });

    let mut heads = Vec::with_capacity(sorted.len());
    let mut members_by_output: BTreeMap<OutputId, Vec<OutputGroupMember>> = BTreeMap::new();
    for (head_index, capability) in sorted.into_iter().enumerate() {
        let head = capability.head().ok_or_else(|| {
            LiveOutputAuthorityProjectionError::MissingOpaqueHead(
                capability.connector_name().to_owned(),
            )
        })?;
        if !output_map.contains_key(&capability.output()) {
            return Err(LiveOutputAuthorityProjectionError::MissingOutput(
                capability.output(),
            ));
        }
        let modes = bounded_modes(capability, head)?;
        let current_mode = modes
            .iter()
            .find(|mode| {
                Some(mode.pixel_size) == timing_size(capability.selected_mode())
                    && mode.refresh_millihz == capability.selected_mode().refresh_millihz
            })
            .map(|mode| mode.mode)
            .ok_or_else(|| {
                LiveOutputAuthorityProjectionError::MissingMode(DisplayHeadId::from_raw(head.raw()))
            })?;
        heads.push(OutputHeadDescriptor {
            head: DisplayHeadId::from_raw(head.raw()),
            generation: 1,
            // Human-readable but connector-neutral. The exclusive output
            // authority identifies targets by the opaque DisplayHeadId; DRM
            // connector names remain private to candidate resolution below.
            label: format!("Display {}", head_index.saturating_add(1)),
            connected: true,
            enabled: true,
            current_mode: Some(current_mode),
            transforms: OutputTransformSet::NORMAL,
            vrr_capable: capability.vrr_configurable(),
            modes,
        });
        members_by_output
            .entry(capability.output())
            .or_default()
            .push(OutputGroupMember {
                head: DisplayHeadId::from_raw(head.raw()),
                mapping: OutputHeadMapping::Fit,
            });
    }

    let mut logical_x = 0i32;
    let mut groups = Vec::with_capacity(outputs.len());
    for output in outputs {
        let scale = i32::try_from(output.scale)
            .ok()
            .filter(|scale| *scale > 0)
            .ok_or(LiveOutputAuthorityProjectionError::InvalidLogicalGeometry(
                output.id,
            ))?;
        let width = ceil_div_positive(output.size.width, scale).ok_or(
            LiveOutputAuthorityProjectionError::InvalidLogicalGeometry(output.id),
        )?;
        let height = ceil_div_positive(output.size.height, scale).ok_or(
            LiveOutputAuthorityProjectionError::InvalidLogicalGeometry(output.id),
        )?;
        let logical = Rect {
            x: logical_x,
            y: 0,
            width,
            height,
        };
        logical_x = logical_x.checked_add(width).ok_or(
            LiveOutputAuthorityProjectionError::InvalidLogicalGeometry(output.id),
        )?;
        groups.push(OutputLogicalGroupState {
            output: output.id,
            generation: 1,
            logical,
            members: members_by_output
                .remove(&output.id)
                .ok_or(LiveOutputAuthorityProjectionError::MissingOutput(output.id))?,
        });
    }
    if let Some(output) = members_by_output.keys().next().copied() {
        return Err(LiveOutputAuthorityProjectionError::MissingOutput(output));
    }
    let snapshot = OutputAuthoritySnapshot {
        topology_epoch,
        primary_output: outputs[0].id,
        heads,
        groups,
    };
    snapshot
        .validate()
        .map_err(LiveOutputAuthorityProjectionError::InvalidSnapshot)?;
    Ok(snapshot)
}

/// Applies backend-retained per-head mapping policy to a connector-neutral
/// authority snapshot.
///
/// Capability projection deliberately cannot infer this policy: it comes from
/// configuration initially and from committed output IPC afterward. Every
/// enabled member must resolve through its opaque head identity before the
/// snapshot can be published.
pub fn apply_live_output_authority_head_mappings(
    snapshot: &mut OutputAuthoritySnapshot,
    mappings: &BTreeMap<RenderHeadId, OutputHeadMapping>,
) -> Result<(), LiveOutputAuthorityProjectionError> {
    let replacements = snapshot
        .groups
        .iter()
        .flat_map(|group| &group.members)
        .map(|member| {
            let head = RenderHeadId::from_raw(member.head.raw());
            mappings.get(&head).copied().ok_or_else(|| {
                LiveOutputAuthorityProjectionError::MissingOpaqueHead(member.head.raw().to_string())
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    let mut replacements = replacements.into_iter();
    for group in &mut snapshot.groups {
        for member in &mut group.members {
            member.mapping = replacements
                .next()
                .expect("mapping coverage was prevalidated");
        }
    }
    snapshot
        .validate()
        .map_err(LiveOutputAuthorityProjectionError::InvalidSnapshot)
}

pub fn resolve_live_output_topology_candidate(
    snapshot: &OutputAuthoritySnapshot,
    capabilities: &[LibdrmNativeOutputCapability],
    candidate: &OutputTopologyCandidate,
    allocator: &mut LiveLogicalOutputAllocator,
) -> Result<LiveResolvedOutputTopology, LiveOutputAuthorityProjectionError> {
    candidate
        .validate_against(snapshot)
        .map_err(LiveOutputAuthorityProjectionError::InvalidCandidate)?;
    let capabilities = capabilities
        .iter()
        .filter_map(|capability| capability.head().map(|head| (head, capability)))
        .collect::<BTreeMap<_, _>>();
    let snapshot_heads = snapshot
        .heads
        .iter()
        .map(|head| (head.head, head))
        .collect::<BTreeMap<_, _>>();
    let targets = candidate
        .heads
        .iter()
        .map(|target| {
            let head = RenderHeadId::from_raw(target.head.raw());
            let capability = capabilities.get(&head).ok_or(
                LiveOutputAuthorityProjectionError::MissingCapability(target.head),
            )?;
            let descriptor = snapshot_heads.get(&target.head).ok_or(
                LiveOutputAuthorityProjectionError::MissingCapability(target.head),
            )?;
            let mode = descriptor
                .modes
                .iter()
                .find(|mode| mode.mode == target.mode)
                .ok_or(LiveOutputAuthorityProjectionError::MissingMode(target.head))?;
            // Resolve the opaque mode through the same bounded table that
            // advertised it. Reconstructing a nominal timing loses modeline
            // identity when several DRM modes have the same rounded refresh.
            let advertised = bounded_modes(capability, head)?;
            let index = advertised
                .iter()
                .position(|current| current == mode)
                .ok_or(LiveOutputAuthorityProjectionError::MissingMode(target.head))?;
            let timing = bounded_timings(capability)[index];
            let target_generation = descriptor
                .generation
                .checked_add(1)
                .ok_or(LiveOutputAuthorityProjectionError::GenerationExhausted)?;
            Ok((target, head, target_generation, timing, mode.pixel_size))
        })
        .collect::<Result<Vec<_>, LiveOutputAuthorityProjectionError>>()?;

    // Identity allocation is part of candidate resolution. Keep it private
    // until every later native projection step succeeds so a rejected
    // candidate cannot consume stable logical-output identities.
    let mut candidate_allocator = allocator.clone();
    let mut output_ids = Vec::with_capacity(candidate.groups.len());
    for group in &candidate.groups {
        output_ids.push(if group.output.is_valid() {
            group.output
        } else {
            candidate_allocator
                .mint()
                .ok_or(LiveOutputAuthorityProjectionError::OutputIdentityExhausted)?
        });
    }
    let group_for_head = candidate
        .groups
        .iter()
        .enumerate()
        .flat_map(|(index, group)| {
            group
                .members
                .iter()
                .map(move |member| (member.head, (index, member.mapping)))
        })
        .collect::<BTreeMap<_, _>>();
    let targets = targets
        .into_iter()
        .map(|(proposal, head, target_generation, timing, native_size)| {
            let (group, mapping) = group_for_head[&proposal.head];
            LiveOutputAuthorityHeadTarget {
                head,
                target_generation,
                output: output_ids[group],
                timing,
                native_size,
                transform: proposal.transform,
                mapping,
                vrr: proposal.vrr,
            }
        })
        .collect::<Vec<_>>();
    let enabled_heads = targets
        .iter()
        .map(|target| target.head)
        .collect::<BTreeSet<_>>();
    let disabled_heads = capabilities
        .keys()
        .copied()
        .filter(|head| !enabled_heads.contains(head))
        .map(|head| {
            let descriptor = snapshot_heads[&DisplayHeadId::from_raw(head.raw())];
            Ok(LiveOutputAuthorityDisabledHead {
                head,
                target_generation: descriptor
                    .generation
                    .checked_add(1)
                    .ok_or(LiveOutputAuthorityProjectionError::GenerationExhausted)?,
            })
        })
        .collect::<Result<Vec<_>, LiveOutputAuthorityProjectionError>>()?;
    let outputs = candidate
        .groups
        .iter()
        .enumerate()
        .map(|(index, group)| HeadlessOutput {
            id: output_ids[index],
            size: Size {
                width: group.logical.width,
                height: group.logical.height,
            },
            scale: 1,
        })
        .collect::<Vec<_>>();
    let logical_viewports = candidate
        .groups
        .iter()
        .enumerate()
        .map(|(index, group)| LiveOutputAuthorityLogicalViewport {
            output: output_ids[index],
            logical: group.logical,
        })
        .collect::<Vec<_>>();
    let names = capabilities
        .values()
        .map(|capability| {
            (
                DisplayHeadId::from_raw(capability.head().unwrap().raw()),
                capability.connector_name(),
            )
        })
        .collect::<BTreeMap<_, _>>();
    let mirror_grouping = NativeMirrorGrouping::new(
        candidate
            .groups
            .iter()
            .filter(|&group| group.members.len() > 1)
            .map(|group| {
                group
                    .members
                    .iter()
                    .map(|member| names[&member.head].to_owned())
                    .collect::<Vec<_>>()
            }),
    )
    .map_err(LiveOutputAuthorityProjectionError::InvalidMirrorGrouping)?;
    let primary_output = output_ids[usize::from(candidate.primary_group_index)];
    let primary_heads = candidate
        .groups
        .iter()
        .enumerate()
        .map(|(index, group)| {
            let primary = group
                .members
                .first()
                .expect("validated output group is nonempty")
                .head;
            (output_ids[index], RenderHeadId::from_raw(primary.raw()))
        })
        .collect();
    *allocator = candidate_allocator;
    Ok(LiveResolvedOutputTopology {
        primary_output,
        primary_heads,
        outputs,
        logical_viewports,
        disabled_heads,
        targets,
        mirror_grouping,
    })
}

/// Builds the protocol-visible topology that becomes authoritative only after
/// the candidate's first-presentation barrier completes.
///
/// This is intentionally separate from native resolution. Resolution may
/// prepare modes, targets, and output identities, but the session must retain
/// the old snapshot until Engine settles the corresponding topology
/// transaction as committed.
pub fn project_live_output_authority_candidate_snapshot(
    published: &OutputAuthoritySnapshot,
    candidate: &OutputTopologyCandidate,
    resolved: &LiveResolvedOutputTopology,
    topology_epoch: u64,
) -> Result<OutputAuthoritySnapshot, LiveOutputAuthorityProjectionError> {
    candidate
        .validate_against(published)
        .map_err(LiveOutputAuthorityProjectionError::InvalidCandidate)?;
    if topology_epoch <= published.topology_epoch
        || resolved.outputs.len() != candidate.groups.len()
        || resolved.targets.len() != candidate.heads.len()
        || resolved.logical_viewports.len() != candidate.groups.len()
        || resolved.primary_heads.len() != candidate.groups.len()
    {
        return Err(LiveOutputAuthorityProjectionError::CandidateSnapshotMismatch);
    }

    let targets = candidate
        .heads
        .iter()
        .map(|target| (target.head, target))
        .collect::<BTreeMap<_, _>>();
    let mut heads = published.heads.clone();
    for descriptor in &mut heads {
        let enabled = targets.get(&descriptor.head).copied();
        if let Some(target) = enabled {
            descriptor.current_mode = Some(target.mode);
            descriptor.enabled = true;
        } else {
            descriptor.current_mode = None;
            descriptor.enabled = false;
        }
        // A committed candidate creates a new physical target contract even
        // when its selected timing is unchanged: group membership, mapping,
        // transform, or VRR may have changed outside this capability record.
        descriptor.generation = descriptor
            .generation
            .checked_add(1)
            .ok_or(LiveOutputAuthorityProjectionError::GenerationExhausted)?;
    }

    let published_groups = published
        .groups
        .iter()
        .map(|group| (group.output, group))
        .collect::<BTreeMap<_, _>>();
    let mut groups = Vec::with_capacity(candidate.groups.len());
    for (index, group) in candidate.groups.iter().enumerate() {
        let output = resolved.outputs[index].id;
        let primary = group
            .members
            .first()
            .expect("validated output group is nonempty")
            .head;
        if resolved.primary_heads.get(&output).copied()
            != Some(RenderHeadId::from_raw(primary.raw()))
        {
            return Err(LiveOutputAuthorityProjectionError::CandidateSnapshotMismatch);
        }
        if resolved.logical_viewports[index]
            != (LiveOutputAuthorityLogicalViewport {
                output,
                logical: group.logical,
            })
        {
            return Err(LiveOutputAuthorityProjectionError::CandidateSnapshotMismatch);
        }
        let native = &resolved.outputs[index];
        if !resolved.logical_viewports[index].matches_output(native)
            || (native.scale > 1
                && !resolved.targets.iter().any(|target| {
                    target.head.raw() == primary.raw()
                        && target.output == output
                        && target.native_size == native.size
                }))
        {
            return Err(LiveOutputAuthorityProjectionError::CandidateSnapshotMismatch);
        }
        let generation = published_groups
            .get(&output)
            .map(|published| published.generation.checked_add(1))
            .unwrap_or(Some(topology_epoch))
            .ok_or(LiveOutputAuthorityProjectionError::GenerationExhausted)?;
        groups.push(OutputLogicalGroupState {
            output,
            generation,
            logical: group.logical,
            members: group.members.clone(),
        });
    }
    if !groups
        .iter()
        .any(|group| group.output == resolved.primary_output)
    {
        return Err(LiveOutputAuthorityProjectionError::CandidateSnapshotMismatch);
    }
    let snapshot = OutputAuthoritySnapshot {
        topology_epoch,
        primary_output: resolved.primary_output,
        heads,
        groups,
    };
    snapshot
        .validate()
        .map_err(LiveOutputAuthorityProjectionError::InvalidSnapshot)?;
    Ok(snapshot)
}

impl LiveResolvedOutputTopology {
    /// Every physical head whose KMS state changes in this candidate, including
    /// heads that transition to disabled and therefore have no render target.
    pub fn affected_heads(&self) -> impl Iterator<Item = RenderHeadId> + '_ {
        self.targets
            .iter()
            .map(|target| target.head)
            .chain(self.disabled_heads.iter().map(|disabled| disabled.head))
    }

    pub fn head_render_targets(&self) -> Vec<HeadRenderTarget> {
        self.targets
            .iter()
            .filter_map(|target| {
                let output = self.outputs.iter().find(|row| row.id == target.output)?;
                Some(HeadRenderTarget {
                    head: target.head,
                    output: target.output,
                    target_generation: target.target_generation,
                    native_size: target.native_size,
                    scale: output.scale,
                    refresh_millihz: target.timing.refresh_millihz,
                    transform: target.transform,
                    mapping: target.mapping,
                })
            })
            .collect()
    }
}

fn bounded_modes(
    capability: &LibdrmNativeOutputCapability,
    head: RenderHeadId,
) -> Result<Vec<OutputModeDescriptor>, LiveOutputAuthorityProjectionError> {
    let preferred = capability.preferred_mode();
    bounded_timings(capability)
        .into_iter()
        .enumerate()
        .map(|(index, timing)| {
            let raw = head
                .raw()
                .checked_mul(256)
                .and_then(|base| base.checked_add(u64::try_from(index).ok()?.checked_add(1)?))
                .ok_or(LiveOutputAuthorityProjectionError::MissingMode(
                    DisplayHeadId::from_raw(head.raw()),
                ))?;
            Ok(OutputModeDescriptor {
                mode: DisplayModeId::from_raw(raw),
                pixel_size: timing_size(timing).ok_or(
                    LiveOutputAuthorityProjectionError::ModeExtentUnsupported(
                        DisplayHeadId::from_raw(head.raw()),
                    ),
                )?,
                refresh_millihz: timing.refresh_millihz,
                preferred: preferred == Some(timing),
            })
        })
        .collect()
}

fn bounded_timings(capability: &LibdrmNativeOutputCapability) -> Vec<LibdrmNativeOutputTiming> {
    let selected = capability.selected_mode();
    let preferred = capability.preferred_mode();
    let mut timings = Vec::new();
    timings.push(selected);
    if let Some(preferred) = preferred
        && !timings.contains(&preferred)
    {
        timings.push(preferred);
    }
    for timing in capability.modes() {
        if timings.len() == MAX_OUTPUT_AUTHORITY_MODES_PER_HEAD {
            break;
        }
        if !timings.contains(timing) {
            timings.push(*timing);
        }
    }
    timings
}

fn timing_size(timing: LibdrmNativeOutputTiming) -> Option<Size> {
    Some(Size {
        width: i32::try_from(timing.width).ok()?,
        height: i32::try_from(timing.height).ok()?,
    })
}

fn ceil_div_positive(value: i32, divisor: i32) -> Option<i32> {
    (value > 0 && divisor > 0).then(|| value.checked_add(divisor - 1)?.checked_div(divisor))?
}
