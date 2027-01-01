use super::*;

#[derive(Default)]
pub(super) struct PresentedPolicyFrameEvidence<'a> {
    pub(super) publication: Option<LivePresentedPolicyPublication>,
    pub(super) completed: bool,
    pub(super) visible: bool,
    pub(super) heads: &'a [Option<&'a OutputFrameDamageSnapshot>],
}

/// Each head's own scope, aggregated without requiring the heads to agree on
/// a publication: a mirror two generations apart still shows Held twice. A
/// head with no retired frame is unknown and counts as Modal; a frame with no
/// stamp shows no publication.
pub fn presented_keyboard_scope(
    heads: &[Option<&sophia_engine::OutputFrameDamageSnapshot>],
) -> sophia_engine::PresentedKeyboardScope {
    heads
        .iter()
        .map(|frame| match frame {
            None => sophia_engine::PresentedKeyboardScope::Modal,
            Some(frame) => frame
                .compositor_display_list
                .presentation_stamp()
                .map_or(sophia_engine::PresentedKeyboardScope::None, |stamp| {
                    stamp.keyboard
                }),
        })
        .max()
        .unwrap_or_default()
}

/// Every window in what the heads of an output show, as itself or as a preview,
/// also where others cover it. None if there is no head, or one with no retired
/// frame.
pub fn presented_surfaces(
    heads: &[Option<&sophia_engine::OutputFrameDamageSnapshot>],
) -> Option<BTreeSet<SurfaceId>> {
    let mut surfaces = BTreeSet::new();
    for frame in heads {
        let frame = (*frame)?;
        surfaces.extend(frame.surfaces.iter().map(|state| state.surface));
        let previews = frame.compositor_display_list.surface_instances();
        surfaces.extend(previews.map(|instance| instance.source));
    }
    (!heads.is_empty()).then_some(surfaces)
}

mod content;
mod retirement;
pub(super) use content::presented_content_list_matches;
use content::{content_binding_from_frame, presented_content_bindings, same_content_binding};

// A region is not Copy, so neither is this since t064; it is cloned where
// a projection is built.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(super) struct LiveSurfaceProjectionMetadata {
    namespace: Option<NamespaceId>,
    /// The surface's newest SHAPE input region (t064, t404). Both input
    /// projections carry it into the hit test, which skips the layer outside
    /// it; without it a shaped panel took every click over its bounds.
    input_region: Option<Region>,
}

impl LiveProductionVisualRuntime {
    /// Blocks ordinary and retained repaints while another frame owns retirement.
    /// Replacing that frame, even with identical pixels, would strand its proof.
    pub(super) fn native_publication_blocked(&self) -> bool {
        self.native_suspended
            || self.present_scheduler.has_in_flight()
            || !self.software_present_frames_bound.is_empty()
    }

    pub(super) fn observe_surface_metadata(
        &mut self,
        transactions: &[SurfaceTransaction],
        removed_surfaces: &[SurfaceId],
    ) {
        self.surface_metadata
            .retain(|surface, _| !removed_surfaces.contains(surface));
        self.input_regions
            .retain(|surface, _| !removed_surfaces.contains(surface));
        for transaction in transactions {
            self.surface_metadata.insert(
                transaction.surface,
                LiveSurfaceProjectionMetadata {
                    namespace: transaction.namespace,
                    // Not the transaction's own: it may have waited behind a
                    // fence while the client shaped the window again.
                    input_region: self.input_regions.get(&transaction.surface).cloned(),
                },
            );
        }
    }

    /// Where surfaces answer the pointer from now on, `None` for all of one.
    ///
    /// Takes effect on what is on screen at once and makes no frame: a region
    /// chooses among pixels that are already there and changes none. A region
    /// equal to the present one changes nothing, not even the epoch.
    pub fn observe_input_regions(
        &mut self,
        regions: impl IntoIterator<Item = (SurfaceId, Option<Region>)>,
    ) {
        let mut changed = BTreeSet::new();
        for (surface, region) in regions {
            if self.input_regions.get(&surface) == region.as_ref() {
                continue;
            }
            if let Some(metadata) = self.surface_metadata.get_mut(&surface) {
                metadata.input_region = region.clone();
            }
            match region {
                Some(region) => self.input_regions.insert(surface, region),
                None => self.input_regions.remove(&surface),
            };
            changed.insert(surface);
        }
        if changed.is_empty() {
            return;
        }
        for projection in &mut self.input_projections {
            let mut moved = false;
            for layer in &mut projection.layers {
                let region = self.input_regions.get(&layer.surface);
                if changed.contains(&layer.surface) && layer.input_region.as_ref() != region {
                    layer.input_region = region.cloned();
                    moved = true;
                }
            }
            if moved {
                projection.epoch = projection
                    .epoch
                    .checked_add(1)
                    .expect("presented input epoch exhausted");
            }
        }
    }

    /// Drops input layers for surfaces that have left the presentation order.
    ///
    /// The published projection is a record of retired pixels, and on the
    /// native path nothing rebuilds it until the next accepted page flip. A
    /// window unmapped between two flips would therefore keep answering the
    /// pointer until one arrives. This removes it on the cycle its layout
    /// changed instead, and bumps the epoch so consumers holding a route see
    /// the projection move.
    ///
    /// Removal only. Nothing is added, so this can never route input to pixels
    /// that have not reached scanout.
    pub(super) fn prune_input_projections_to_presentation_order(&mut self) {
        let eligible: BTreeSet<SurfaceId> = self.presentation_order.iter().copied().collect();
        for projection in &mut self.input_projections {
            let before = projection.layers.len();
            projection
                .layers
                .retain(|layer| eligible.contains(&layer.surface));
            if projection.layers.len() != before {
                projection.epoch = projection
                    .epoch
                    .checked_add(1)
                    .expect("presented input epoch exhausted");
            }
        }
    }

    /// Publishes the committed scene for runtimes whose output tick is also
    /// their presentation boundary (currently the non-native/headless path).
    pub(super) fn publish_committed_input_layers(&mut self) {
        if self.native_suspended {
            return;
        }
        self.native_tabs_presented = None;
        let input_layers = input_layer_snapshots(
            self.production.committed_surfaces(),
            &self.presentation_order,
            &self.surface_metadata,
        );
        for index in 0..self.input_projections.len() {
            let Some(output) = self.outputs.output_id(index) else {
                continue;
            };
            if let Some(bounds) = self.outputs.logical_viewport(output)
                && let Ok(list) = self.display_list_for_output(
                    output,
                    bounds,
                    self.production.committed_surfaces(),
                    &self.presentation_order,
                )
            {
                self.tab_frames.insert(output, list.into());
            }
            let (descriptor_targets, descriptor_occlusion) = direct_descriptor_projection(
                self.descriptor_overlay.as_ref(),
                output,
                self.descriptor_overlay_interactive,
            );
            self.replace_presented_input_projection(
                index,
                PresentedPolicyFrameEvidence::default(),
                input_layers.clone(),
                Vec::new(),
                None,
                descriptor_targets,
                descriptor_occlusion,
                self.shell_content
                    .iter()
                    .filter(|((id, _), _)| *id == output)
                    .filter(|(_, frame)| {
                        !self.output_bars.get(&output).is_some_and(|bar| {
                            bar.blocks_committed_input(frame, self.session_lock.is_some())
                        })
                    })
                    .map(|(_, frame)| {
                        content_binding_from_frame(
                            frame,
                            self.outputs.logical_viewport(output).unwrap_or_default(),
                            self.content_layout_generation,
                        )
                    })
                    .collect(),
            );
        }
        tracing::trace!(
            committed_scene_surfaces = self.production.committed_surfaces().len(),
            input_layers = input_layers.len(),
            "rebuilt input projection from committed scene"
        );
    }

    /// Publishes only pixels whose native frame has crossed an accepted page
    /// flip. Each output keeps its own snapshot and semantic epoch so one
    /// head's retirement cannot publish or invalidate another head's input.
    pub(super) fn publish_presented_input_layers<T: NativeCompositionTarget>(
        &mut self,
        native_scanout: &T,
    ) {
        self.recheck_session_notice(native_scanout);
        // A single shell candidate covers every bar. A partial flip cannot
        // make the first head clickable while the shell still awaits the rest.
        self.native_tabs_presented = Some(self.tab_bars.iter().all(|bar| {
            let Some(viewport) = self.outputs.logical_viewport(bar.output) else {
                return false;
            };
            native_scanout.every_presented_head(bar.output, |target, frame| {
                bar.presented_on_head(viewport, target, frame)
            })
        }));
        for index in 0..self.outputs.output_count() {
            let Some(output) = self.outputs.output_id(index) else {
                continue;
            };
            let presented_frame = native_scanout.presented_frame_id(output);
            if let Some(frame) = presented_frame {
                self.settle_shell_retirement_claims(output, frame);
            }
            if let Some(frame) = native_scanout.presented_frame(output) {
                self.tab_frames
                    .insert(output, frame.compositor_display_list.clone());
            } else {
                self.tab_frames.remove(&output);
            }
            let (
                input_layers,
                chrome_targets,
                chrome_occlusion,
                descriptor_targets,
                descriptor_occlusion,
                mut content,
                presented_scene_surfaces,
            ) = native_scanout.presented_frame(output).map_or_else(
                || {
                    (
                        Vec::new(),
                        Vec::new(),
                        None,
                        Vec::new(),
                        None,
                        Vec::new(),
                        0,
                    )
                },
                |presented| {
                    let logical_viewport =
                        self.outputs.logical_viewport(output).unwrap_or_default();
                    let (chrome_targets, chrome_occlusion) =
                        presented_chrome_projection(presented, logical_viewport);
                    let (descriptor_targets, descriptor_occlusion) =
                        presented_descriptor_projection(
                            presented,
                            self.descriptor_overlay.as_ref(),
                            output,
                            self.descriptor_overlay_interactive,
                        );
                    (
                        presented_input_layer_snapshots(
                            presented,
                            &self.surface_metadata,
                            &self.presentation_order,
                        ),
                        chrome_targets,
                        chrome_occlusion,
                        descriptor_targets,
                        descriptor_occlusion,
                        presented_content_bindings(
                            presented,
                            &self.shell_content,
                            &self.input_projections[index].content,
                            output,
                            logical_viewport,
                            self.content_layout_generation,
                        ),
                        presented.surfaces.len(),
                    )
                },
            );
            let heads = native_scanout.presented_head_frames(output);
            // A primary can flip before its mirror. Do not restore input from
            // a suspended bar until the whole output has the new frame.
            if presented_frame.is_none()
                && let Some(bar) = self.output_bars.get(&output)
            {
                content.retain(|binding| !bar.awaits_first_frame(binding));
            }
            let publication = LivePresentedPolicyPublication::from_presented_heads(&heads);
            let policy_visible = heads
                .iter()
                .flatten()
                .any(|frame| frame.compositor_display_list.presentation_stamp().is_some());
            let frame_completed = !heads.is_empty()
                && heads.iter().all(Option::is_some)
                && (!policy_visible || publication.is_some());
            self.replace_presented_input_projection(
                index,
                PresentedPolicyFrameEvidence {
                    publication,
                    completed: frame_completed,
                    visible: policy_visible,
                    heads: &heads,
                },
                input_layers,
                chrome_targets,
                chrome_occlusion,
                descriptor_targets,
                descriptor_occlusion,
                content,
            );
            self.drop_overtaken_content(output);
            tracing::trace!(
                output = output.raw(),
                presented_scene_surfaces,
                input_layers = self.input_projections[index].layers.len(),
                "published output-local input projection from retired native frame"
            );
        }
    }

    fn replace_presented_input_projection(
        &mut self,
        index: usize,
        policy: PresentedPolicyFrameEvidence<'_>,
        input_layers: Vec<LayerSnapshot>,
        chrome_targets: Vec<sophia_engine::IndicatorChromeHitTarget>,
        chrome_occlusion: Option<Rect>,
        descriptor_targets: Vec<sophia_engine::PresentedChromeTarget>,
        descriptor_occlusion: Option<Rect>,
        mut content: Vec<sophia_engine::PresentedContentBinding>,
    ) {
        let PresentedPolicyFrameEvidence {
            publication: policy_publication,
            completed: frame_completed,
            visible: policy_visible,
            heads,
        } = policy;
        let presented_keyboard = presented_keyboard_scope(heads);
        let Some(shown) = self.input_projections.get(index) else {
            return;
        };
        let output = shown.output;
        let was_shown = |grant, popout: &sophia_engine::PresentedContentPopout| {
            shown.content.iter().any(|b| {
                b.grant == grant && b.popouts.iter().any(|p| p.allocation == popout.allocation)
            })
        };
        for binding in &content {
            if binding.popouts.iter().any(|p| !was_shown(binding.grant, p)) {
                self.opened_popouts.add(binding.grant);
            }
        }
        let descriptor_projection = self.tab_frames.get(&output).and_then(|frame| {
            frame.rects().find_map(|rect| match rect.node {
                sophia_engine::CompositorNodeId::DescriptorOverlay {
                    projection,
                    slot: u16::MAX,
                    role: sophia_engine::DescriptorOverlayNodeRole::Panel,
                } => Some(projection),
                _ => None,
            })
        });
        let mut descriptor_targets = descriptor_targets;
        // A surface loses input on removal but covers the tab until every head repaints.
        let covered = |geometry| {
            if heads.is_empty() {
                return input_layers
                    .iter()
                    .any(|layer| sophia_engine::tab_rects_overlap(layer.geometry, geometry));
            }
            heads.iter().flatten().any(|frame| {
                frame.surfaces.iter().any(|surface| {
                    sophia_engine::tab_rects_overlap(surface.logical_geometry, geometry)
                })
            })
        };
        let mut tab_occlusions = Vec::new();
        if let Some(frame) = self.tab_frames.get(&output) {
            for rect in frame.rects() {
                if let sophia_engine::CompositorNodeId::TabBar { group, .. } = rect.node {
                    let bar = self.tab_bars.iter().find(|b| {
                        b.output == output && b.group == group && b.generation == rect.generation
                    });
                    let geometry = bar
                        .and_then(|b| {
                            b.commands.iter().find_map(|c| match c {
                                CompositorDisplayCommand::Rect(logical)
                                    if logical.node == rect.node =>
                                {
                                    Some(logical.geometry)
                                }
                                _ => None,
                            })
                        })
                        .unwrap_or(rect.geometry);
                    tab_occlusions.push(geometry);
                    if let Some(bar) = bar
                        && self.native_tabs_presented != Some(false)
                        && self
                            .indicator_publication
                            .as_ref()
                            .is_some_and(|p| p.tab_groups.contains(&bar.policy))
                    {
                        descriptor_targets.extend(
                            bar.targets
                                .iter()
                                .filter(|t| t.geometry == geometry && !covered(geometry))
                                .cloned(),
                        );
                    }
                }
            }
        }
        let Some(projection) = self.input_projections.get_mut(index) else {
            return;
        };
        if projection.frame_completed != frame_completed
            || projection.policy_visible != policy_visible
            || projection.presented_keyboard != presented_keyboard
            || projection.policy_publication != policy_publication
            || !same_interaction_projection(&projection.layers, &input_layers)
            || projection.chrome_targets != chrome_targets
            || projection.chrome_occlusion != chrome_occlusion
            || projection.descriptor_targets != descriptor_targets
            || projection.descriptor_occlusion != descriptor_occlusion
            || projection.descriptor_projection != descriptor_projection
            || projection.tab_occlusions != tab_occlusions
            || (projection.content.len() != content.len()
                || !projection
                    .content
                    .iter()
                    .zip(&content)
                    .all(|(old, new)| same_content_binding(Some(old), Some(new))))
        {
            projection.epoch = projection
                .epoch
                .checked_add(1)
                .expect("presented input epoch exhausted");
        }
        projection.layers = input_layers;
        projection.policy_publication = policy_publication;
        projection.frame_completed = frame_completed;
        projection.policy_visible = policy_visible;
        projection.presented_keyboard = presented_keyboard;
        projection.chrome_targets = chrome_targets;
        projection.chrome_occlusion = chrome_occlusion;
        projection.descriptor_targets = descriptor_targets;
        projection.descriptor_occlusion = descriptor_occlusion;
        projection.descriptor_projection = descriptor_projection;
        projection.tab_occlusions = tab_occlusions;
        for binding in &mut content {
            let resumed = self
                .output_bars
                .get_mut(&output)
                .and_then(|bar| bar.take_previous(binding));
            let previous = projection
                .content
                .iter()
                .find(|old| old.grant == binding.grant)
                .or(resumed.as_ref());
            sophia_engine::reconcile_content_continuity(previous, binding);
            // Another component changing does not reissue this presentation.
            binding.presentation_epoch = previous
                .filter(|old| same_content_binding(Some(old), Some(binding)))
                .map_or(projection.epoch.max(1), |old| old.presentation_epoch);
            let owned = self.shell_content.values_mut().find(|owned| {
                owned.frame.output == output
                    && owned.frame.content_output == binding.output
                    && owned.frame.grant == binding.grant
                    && owned.frame.candidate_generation == binding.candidate_generation
            });
            if let Some(owned) = owned {
                owned.unpresented = None;
                if binding.authority_current {
                    // Repainting the same candidate restores its receipt. A new
                    // press still needs the continuity minted above.
                    binding.presentation_epoch = *owned
                        .retained_content_epoch
                        .get_or_insert(binding.presentation_epoch);
                }
            }
            for target in &mut binding.targets {
                target.presentation_epoch = binding.presentation_epoch;
            }
        }
        projection.content = content;
    }

    pub(super) fn compositor_layer_templates(&self) -> Vec<LayerSnapshot> {
        committed_layer_snapshots(self.production.committed_surfaces(), &self.surface_metadata)
    }

    /// Both views of the scene, from one read.
    ///
    /// The engine pairs a tick's committed surfaces against its layer templates
    /// by `SurfaceId` and fails closed on a committed surface with no template.
    /// Templates travel in the tick input while the committed list is cloned from
    /// the per-output assembly, so any site that captures them at different
    /// moments -- or from different coordinators -- can violate that invariant.
    /// Building the templates FROM the committed slice makes the two set-equal by
    /// construction, which turns a discipline every tick site had to remember
    /// into a property none of them can break.
    pub(super) fn scene_views(&self) -> (Vec<LayerSnapshot>, Vec<CommittedSurfaceState>) {
        let committed = self.production.committed_surfaces().to_vec();
        let templates = committed_layer_snapshots(&committed, &self.surface_metadata);
        (templates, committed)
    }
}

fn direct_descriptor_projection(
    overlay: Option<&sophia_engine::DescriptorOverlayProjection>,
    output: OutputId,
    interactive: bool,
) -> (Vec<sophia_engine::PresentedChromeTarget>, Option<Rect>) {
    overlay
        .filter(|overlay| overlay.output == output)
        .map_or_else(
            || (Vec::new(), None),
            |overlay| {
                (
                    if interactive {
                        overlay.targets.clone()
                    } else {
                        Default::default()
                    },
                    Some(overlay.geometry),
                )
            },
        )
}

fn presented_descriptor_projection(
    presented: &OutputFrameDamageSnapshot,
    overlay: Option<&sophia_engine::DescriptorOverlayProjection>,
    output: OutputId,
    interactive: bool,
) -> (Vec<sophia_engine::PresentedChromeTarget>, Option<Rect>) {
    let presented_identity =
        presented
            .compositor_display_list
            .commands
            .iter()
            .find_map(|command| match command {
                sophia_engine::CompositorDisplayCommand::Rect(rect) => match rect.node {
                    sophia_engine::CompositorNodeId::DescriptorOverlay {
                        projection,
                        slot: u16::MAX,
                        role: sophia_engine::DescriptorOverlayNodeRole::Panel,
                    } => Some((projection, rect.geometry)),
                    _ => None,
                },
                _ => None,
            });
    let Some((projection, geometry)) = presented_identity else {
        return (Vec::new(), None);
    };
    let targets = overlay
        .filter(|overlay| {
            interactive
                && overlay.output == output
                && overlay.commands.iter().any(|command| {
                    matches!(
                        command,
                        sophia_engine::CompositorDisplayCommand::Rect(rect)
                            if matches!(
                                rect.node,
                                sophia_engine::CompositorNodeId::DescriptorOverlay {
                                    projection: candidate,
                                    slot: u16::MAX,
                                    role: sophia_engine::DescriptorOverlayNodeRole::Panel,
                                } if candidate == projection
                            )
                    )
                })
        })
        .map(|overlay| overlay.targets.clone())
        .unwrap_or_default();
    (targets, Some(geometry))
}

fn presented_chrome_projection(
    presented: &OutputFrameDamageSnapshot,
    logical_viewport: Rect,
) -> (Vec<sophia_engine::IndicatorChromeHitTarget>, Option<Rect>) {
    let Some(strip) = presented.compositor_display_list.indicator_strips().last() else {
        return (Vec::new(), None);
    };
    if strip.strip.geometry.is_empty() || logical_viewport.is_empty() {
        return (Vec::new(), None);
    }
    let logical_strip = Rect {
        x: logical_viewport.x,
        y: logical_viewport.y,
        width: logical_viewport.width,
        height: sophia_engine::INDICATOR_STRIP_HEIGHT.min(logical_viewport.height),
    };
    let targets = sophia_engine::project_indicator_chrome_targets(
        &strip.strip.hit_targets,
        strip.strip.geometry,
        logical_strip,
    );
    (targets, Some(logical_strip))
}

pub(super) fn same_interaction_projection(
    previous: &[LayerSnapshot],
    next: &[LayerSnapshot],
) -> bool {
    previous.len() == next.len()
        && previous.iter().zip(next).all(|(previous, next)| {
            previous.surface == next.surface
                && previous.namespace == next.namespace
                && previous.stack_rank == next.stack_rank
                && previous.geometry == next.geometry
                && previous.input_region == next.input_region
                && previous.transform == next.transform
                && (previous.opacity > 0.0) == (next.opacity > 0.0)
                && (previous.source != BufferSource::None) == (next.source != BufferSource::None)
        })
}

pub(super) fn committed_layer_snapshots(
    committed: &[CommittedSurfaceState],
    metadata: &BTreeMap<SurfaceId, LiveSurfaceProjectionMetadata>,
) -> Vec<LayerSnapshot> {
    committed
        .iter()
        .enumerate()
        .map(|(index, state)| layer_snapshot(index, state, metadata.get(&state.surface)))
        .collect()
}

pub(super) fn input_layer_snapshots(
    committed: &[CommittedSurfaceState],
    presentation_order: &[SurfaceId],
    metadata: &BTreeMap<SurfaceId, LiveSurfaceProjectionMetadata>,
) -> Vec<LayerSnapshot> {
    presentation_order
        .iter()
        .enumerate()
        .filter_map(|(index, surface)| {
            let state = committed.iter().find(|state| state.surface == *surface)?;
            Some(layer_snapshot(index, state, metadata.get(surface)))
        })
        .collect()
}

/// The layers a retired frame's pixels may route pointer input to.
///
/// Two conditions, both required. The surface's pixels must have reached
/// scanout, which is what this projection is for -- input goes to what is
/// actually on screen, never to something composed but not yet flipped. And
/// the surface must still be in the presentation order the session last
/// published, because a retired frame is a record of the past: a window
/// unmapped this cycle keeps its pixels on screen until the next flip retires,
/// and without this filter it keeps answering the pointer for that whole
/// interval.
///
/// The filter only ever removes. Nothing absent from the retired frame is
/// added, so this cannot route input to pixels a viewer cannot see. That
/// direction is the one `committed_layer_snapshots` must never filter, and
/// this is a different projection with the opposite obligation.
fn presented_input_layer_snapshots(
    presented: &OutputFrameDamageSnapshot,
    metadata: &BTreeMap<SurfaceId, LiveSurfaceProjectionMetadata>,
    presentation_order: &[SurfaceId],
) -> Vec<LayerSnapshot> {
    // Membership is built once rather than scanned per surface: both sides are
    // bounded by MAX_OUTPUT_FRAME_SURFACES (1024), so a linear scan per entry
    // is a million comparisons on a full frame. Retirement is not the pointer
    // path, but it is not the place to add that either.
    let eligible: BTreeSet<SurfaceId> = presentation_order.iter().copied().collect();
    presented
        .surfaces
        .iter()
        .filter(|state| eligible.contains(&state.surface))
        // Ranks are assigned after filtering, so they stay contiguous and keep
        // the retired frame's relative order. This matches the committed path,
        // which also enumerates what survives its own filter.
        .enumerate()
        .map(|(index, state)| LayerSnapshot {
            translation: None,
            // This projection is what the session hands the hit test, so the
            // region rides with the surface's metadata rather than with the
            // retired frame, which records pixels and not shapes (t064).
            input_region: metadata
                .get(&state.surface)
                .and_then(|metadata| metadata.input_region.clone()),
            surface: state.surface,
            authority_local_id: None,
            // Rebuilt from what the Engine committed, which records pixels
            // rather than which policy placed them. Ownership travels with the
            // proposal, not with a read-back.
            output: None,
            namespace: metadata
                .get(&state.surface)
                .and_then(|metadata| metadata.namespace),
            stack_rank: u32::try_from(index).unwrap_or(u32::MAX),
            // Pointer coordinates are desktop-wide. Native damage geometry
            // loses the output origin and scale and cannot serve as input geometry.
            geometry: state.logical_geometry,
            source: state.buffer,
            source_size: state.source_size,
            damage: Region::default(),
            opacity: 1.0,
            crop: None,
            transform: Transform::IDENTITY,
            generation: state.committed_generation,
            resize_sync: ResizeSyncCapability::ImplicitOnly,
        })
        .collect()
}

fn layer_snapshot(
    index: usize,
    state: &CommittedSurfaceState,
    metadata: Option<&LiveSurfaceProjectionMetadata>,
) -> LayerSnapshot {
    LayerSnapshot {
        translation: None,
        // As the presented constructor: the committed record has no shape,
        // the surface's metadata does (t064).
        input_region: metadata.and_then(|metadata| metadata.input_region.clone()),
        surface: state.surface,
        authority_local_id: None,
        // As above: a read-back of committed pixels names no owner.
        output: None,
        namespace: metadata.and_then(|metadata| metadata.namespace),
        stack_rank: u32::try_from(index).unwrap_or(u32::MAX),
        geometry: state.geometry,
        // The committed record measured this raster; the geometry is only
        // where it was placed, and the two part company during a resize.
        source: state.buffer(),
        source_size: state.content.canonical_variant().pixel_size,
        damage: state.damage.clone(),
        opacity: 1.0,
        crop: None,
        transform: Transform::IDENTITY,
        generation: state.committed_generation,
        resize_sync: ResizeSyncCapability::ImplicitOnly,
    }
}

#[cfg(test)]
#[path = "../../tests/support/presented_projection.rs"]
mod tests;

#[cfg(test)]
#[path = "../../tests/support/reference_presentation.rs"]
mod reference_presentation_tests;
