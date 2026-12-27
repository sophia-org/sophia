use super::*;

impl LiveProductionVisualRuntime {
    /// The retained sources, holding no read custody. `direct` None is metadata-only:
    /// no DMA-BUF is cloned, so a directly displayed surface lowers as its renderer image.
    pub(in crate::production_visual_runtime) fn retained_composition_sources(
        &self,
        scene: &LiveProductionCpuScene,
        direct: Option<Option<TransactionId>>,
    ) -> Result<LiveProductionRetainedCompositionSourceSet, Box<dyn std::error::Error>> {
        let committed = self.displayed_surface_view().to_vec();
        Ok(self
            .retained_sources_and_lists(scene, direct, None, committed)?
            .0)
    }

    /// The sources of a software Present's frame. It is shown after a GPU
    /// Present in flight, whose candidate is older than what `surfaces` have
    /// committed since.
    pub(in crate::production_visual_runtime) fn software_present_sources(
        &self,
        scene: &LiveProductionCpuScene,
        surfaces: impl Iterator<Item = SurfaceId>,
    ) -> Result<LiveProductionRetainedCompositionSourceSet, Box<dyn std::error::Error>> {
        let mut view = self.displayed_surface_view().to_vec();
        let in_flight = self.present_scheduler.in_flight_surface();
        for surface in surfaces.filter(|surface| Some(*surface) != in_flight) {
            let committed = self.production.committed_surfaces().iter();
            if let Some(state) = committed.clone().find(|state| state.surface == surface) {
                match view.iter_mut().find(|state| state.surface == surface) {
                    Some(older) => *older = state.clone(),
                    None => view.push(state.clone()),
                }
            }
        }
        let mut set = self
            .retained_sources_and_lists(scene, Some(None), None, view)?
            .0;
        set._image_reads = self.image_reads_for_sources(&set.sources);
        Ok(set)
    }

    fn retained_sources_and_lists(
        &self,
        scene: &LiveProductionCpuScene,
        direct: Option<Option<TransactionId>>,
        only: Option<OutputId>,
        committed: Vec<CommittedSurfaceState>,
    ) -> Result<
        (
            LiveProductionRetainedCompositionSourceSet,
            Vec<CompositorDisplayList>,
        ),
        Box<dyn std::error::Error>,
    > {
        let retained_order =
            live_production_retained_surface_order(&self.presentation_order, &committed);
        let display_lists = self
            .outputs
            .logical_viewports()
            .filter(|(id, _)| only.is_none_or(|one| one == *id))
            .map(|(output, viewport)| {
                self.display_list_for_output(output, viewport, &committed, &retained_order)
            })
            .collect::<Result<Vec<_>, _>>()?;
        let cpu_layers =
            scene.presentation_variant_layers(&committed, &self.sampled_surface_order());
        let in_flight = self.present_scheduler.in_flight_displayed_layer();
        let mut sources = Vec::new();
        let mut seen = BTreeSet::new();
        for command in display_lists.iter().flat_map(|list| &list.commands) {
            // Repeated and preview-only sources share one lease per surface.
            let surface = match command {
                CompositorDisplayCommand::Surface { surface } => surface,
                CompositorDisplayCommand::SurfaceInstance(instance) => &instance.source,
                _ => continue,
            };
            if !seen.insert(*surface) {
                continue;
            }
            let committed_source = committed
                .iter()
                .find(|state| state.surface == *surface)
                .map(CommittedSurfaceState::buffer)
                .ok_or("retained display list escaped committed Engine membership")?;
            let in_flight = in_flight
                .filter(|(in_flight_surface, _)| *in_flight_surface == *surface)
                .map(|(_, displayed)| displayed);
            let retained = self
                .displayed_surfaces
                .get(surface)
                .map(|displayed| &displayed.layer);
            let in_flight_direct = in_flight
                .and(direct.flatten())
                .and_then(|transaction| self.cloned_direct_frame(transaction));
            let retained_direct = retained
                .filter(|_| direct.is_some())
                .and_then(|displayed| self.displayed_direct_frame(displayed.image_id));
            sources.extend(retained_surface_sources(
                *surface,
                committed_source,
                &cpu_layers,
                in_flight,
                in_flight_direct,
                retained,
                retained_direct,
            )?);
        }
        let scene_generation = committed
            .iter()
            .map(|state| state.committed_generation)
            .max()
            .unwrap_or(1);
        Ok((
            LiveProductionRetainedCompositionSourceSet {
                _image_reads: Vec::new(),
                committed,
                presentation_order: retained_order,
                scene_generation,
                sources,
            },
            display_lists,
        ))
    }

    pub(in crate::production_visual_runtime) fn panel_projection_frames<
        T: NativeCompositionTarget,
    >(
        &self,
        scene: &LiveProductionCpuScene,
        native: &T,
        output: OutputId,
    ) -> Result<HeadCompositionFramesByOutput, Box<dyn std::error::Error>> {
        let (mut sources, lists) = self.retained_sources_and_lists(
            scene,
            Some(self.in_flight_direct(native)),
            Some(output),
            self.displayed_surface_view().to_vec(),
        )?;
        sources._image_reads = self.image_reads_for_sources(&sources.sources);
        let list = lists
            .into_iter()
            .next()
            .ok_or("panel output has no committed viewport")?;
        let frames = self.compose_native_head_frames_from_sources(
            native,
            output,
            &sources.committed,
            list,
            (sources.scene_generation, None),
            &sources.sources,
        )?;
        Ok(vec![(output, frames)])
    }
}
