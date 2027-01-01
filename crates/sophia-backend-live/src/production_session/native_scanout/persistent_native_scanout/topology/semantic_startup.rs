/// One output's first picture, from its start until a commit takes it over.
pub(crate) struct LiveProductionFirstPicture {
    frame: LiveProductionNativeFrameId,
    identities: BTreeMap<sophia_engine::RenderHeadId, (u64, u64, sophia_protocol::OutputHeadMapping)>,
    workers: BTreeSet<sophia_engine::RenderHeadId>,
    prepared: BTreeMap<sophia_engine::RenderHeadId, LiveProductionPreparedTopologyHead>,
}

impl LiveProductionNativeScanout {
    /// Starts the first pictures of several outputs together and waits for all
    /// of them within one limit. Nothing is shown yet. A failure releases them
    /// all and names every head that gave none.
    pub(crate) fn prepare_first_pictures(
        &mut self,
        batches: Vec<(OutputId, Vec<LiveProductionHeadCompositionFrame>)>,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let result = batches
            .into_iter()
            .try_for_each(|(output, frames)| self.start_first_picture(output, frames))
            .and_then(|()| self.wait_for_first_pictures());
        result.map_err(|error| self.abandon_first_pictures(error))
    }

    fn start_first_picture(
        &mut self,
        output: OutputId,
        frames: Vec<LiveProductionHeadCompositionFrame>,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let indices = self.head_indices(output);
        if indices.is_empty() {
            return Err("semantic startup requires at least one head".into());
        }
        if indices.iter().any(|index| {
            let custody = &self.heads[*index].scanout_custody;
            !custody.can_adopt_displayed() || custody.cleanup_pending()
        }) {
            return Err("semantic startup found pre-existing native head custody".into());
        }
        let group = self.heads[indices[0]].group;
        if indices
            .iter()
            .any(|index| self.heads[*index].group != group)
        {
            return Err("one mirrored logical output cannot span DRM cards".into());
        }
        let identities = frames
            .iter()
            .map(|frame| {
                (
                    frame.head,
                    (
                        frame.scene_generation,
                        frame.target_generation,
                        frame.mapping,
                    ),
                )
            })
            .collect::<BTreeMap<_, _>>();
        let frame = self.queue_initial_head_composition_frames(output, frames)?;
        // Registered before a worker can take work, so a failure finds it.
        self.first_pictures.insert(
            output,
            LiveProductionFirstPicture {
                frame,
                identities,
                workers: BTreeSet::new(),
                prepared: BTreeMap::new(),
            },
        );
        for index in indices {
            let started = self.enable_head_renderer_worker(index).and_then(|()| {
                if self.exporters[index].worker_enabled() {
                    Ok(())
                } else {
                    Err("semantic startup renderer worker was not established".into())
                }
            });
            self.blame_borrowed_picture(index, started)?;
            // `workers` counts renderer threads this head can reach, which is
            // one whether it owns the thread or shares its group's. How many
            // threads the session actually runs is a session-wide fact and is
            // reported as one, in the resource record.
            tracing::info!(
                "sophia_live_head_bootstrap schema=1 status=worker_ready output={} head={} workers=1",
                output.raw(),
                self.heads[index].head.raw(),
            );
            let head = self.heads[index].head;
            self.first_pictures
                .get_mut(&output)
                .expect("just registered")
                .workers
                .insert(head);
        }
        Ok(())
    }

    fn wait_for_first_pictures(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        let limit = self.first_picture_limit;
        let mut pictures = std::mem::take(&mut self.first_pictures);
        let waiting = pictures
            .keys()
            .flat_map(|output| {
                self.head_indices(*output)
                    .into_iter()
                    .map(|index| (*output, index))
            })
            .collect();
        let missing = live_production_poll_all_within(
            limit,
            Instant::now,
            waiting,
            |(output, index)| {
                let head = self.heads[*index].head;
                let selection = self.heads[*index].selection;
                let vrr_enabled = topology_vrr_enabled(self.heads[*index].vrr);
                let prepared = self.prepare_output_topology_head(head, selection, vrr_enabled);
                let Some(owner) = self.blame_borrowed_picture(*index, prepared)? else {
                    return Ok::<_, Box<dyn std::error::Error>>(false);
                };
                pictures
                    .get_mut(output)
                    .expect("this output is waited for")
                    .prepared
                    .insert(head, owner);
                Ok(true)
            },
        );
        self.first_pictures = pictures;
        let missing = missing?;
        if missing.is_empty() {
            return Ok(());
        }
        Err(LiveFirstPictureTimeout {
            heads: missing
                .into_iter()
                .map(|(_, index)| self.heads[index].head)
                .collect(),
            limit,
            cleanup: None,
        }
        .into())
    }

    /// Releases every picture that no commit took over and returns `error`,
    /// with what went wrong meanwhile.
    pub(crate) fn abandon_first_pictures(
        &mut self,
        mut error: Box<dyn std::error::Error>,
    ) -> Box<dyn std::error::Error> {
        for (output, picture) in std::mem::take(&mut self.first_pictures) {
            self.cancel_semantic_startup_resources(picture.prepared);
            if let Err(abort) = self.abort_semantic_startup_head_work(output) {
                error = live_production_initialization_error(
                    error,
                    "renderer abort",
                    &abort.to_string(),
                );
            }
        }
        error
    }

    /// Establishes the first displayed generation of a logical output from
    /// its prepared pictures.
    ///
    /// Every framebuffer and modeset property owner was prepared without KMS
    /// mutation. Because a mirror group is card-local, one blocking card-scoped
    /// atomic commit makes the complete set visible; no head can expose a
    /// prepared prefix.
    pub(super) fn present_semantic_head_transaction(
        &mut self,
        output: OutputId,
        runtime: &mut crate::LiveBackendRuntimeAssembly,
    ) -> Result<LiveProductionNativeFrameId, Box<dyn std::error::Error>> {
        let indices = self.head_indices(output);
        let singleton = indices.len() == 1;
        if singleton
            && (runtime.rendered_primary_plane_scanout_displayed()
                || runtime.rendered_primary_plane_scanout_in_flight()
                || runtime.rendered_primary_plane_scanout_cleanup_pending())
        {
            return Err("semantic singleton startup found pre-existing runtime ownership".into());
        }
        let picture = self
            .first_pictures
            .get(&output)
            .ok_or("the output has no prepared first picture")?;
        let required = indices
            .iter()
            .map(|index| self.heads[*index].head)
            .collect::<Vec<_>>();
        let prepared_heads = picture.prepared.keys().copied().collect::<BTreeSet<_>>();
        if reduce_live_production_semantic_startup_barrier(&required, &picture.workers, &prepared_heads)
            != LiveProductionSemanticStartupBarrier::Ready
        {
            return Err("semantic multi-head startup prepare barrier was incomplete".into());
        }
        let group = self.heads[indices[0]].group;

        let changes = indices
            .iter()
            .map(|index| {
                let owner = picture
                    .prepared
                    .get(&self.heads[*index].head)
                    .expect("semantic startup prepared complete head coverage");
                crate::LibdrmNativeAtomicTopologyChange::Enabled(owner.atomic_head())
            })
            .collect::<Vec<_>>();
        // The commit has a limit of its own, whatever the pictures took.
        let mut outcome = crate::NativeTopologySubmitOutcome::Busy;
        live_production_poll_within(Duration::from_secs(2), Instant::now, || {
            outcome = self.submit_session_topology(group, &changes)?;
            Ok::<_, Box<dyn std::error::Error>>(
                outcome != crate::NativeTopologySubmitOutcome::Busy,
            )
        })?;
        if outcome != crate::NativeTopologySubmitOutcome::Accepted {
            return Err(
                format!("semantic multi-head startup atomic commit failed: {outcome:?}").into(),
            );
        }

        let LiveProductionFirstPicture { frame, identities, mut prepared, .. } = self
            .first_pictures
            .remove(&output)
            .expect("the commit used this picture");
        let mut adoption_errors = Vec::new();
        for index in indices {
            let head_id = self.heads[index].head;
            let owner = prepared
                .remove(&head_id)
                .expect("accepted semantic startup retained every head owner");
            let displayed = crate::adopt_prepared_rendered_topology_head_after_commit(owner);
            if singleton {
                if let Err(displayed) =
                    runtime.try_adopt_presented_rendered_primary_plane_scanout(displayed)
                {
                    self.heads[index]
                        .scanout_custody
                        .adopt_displayed(
                            displayed.map_scanout_buffer(|owner| {
                                Box::new(owner) as Box<dyn std::any::Any>
                            }),
                        )
                        .expect("startup fallback custody prevalidated before commit");
                    adoption_errors.push(
                        "semantic singleton startup runtime rejected its displayed owner"
                            .to_owned(),
                    );
                }
            } else {
                self.heads[index]
                    .scanout_custody
                    .adopt_displayed(
                        displayed
                            .map_scanout_buffer(|owner| Box::new(owner) as Box<dyn std::any::Any>),
                    )
                    .expect("startup head custody prevalidated before commit");
            }
            let exported_nonzero = self.exporters[index].composition_nonzero_rgb_pixels() > 0;
            if exported_nonzero {
                self.nonzero_exports = self.nonzero_exports.saturating_add(1);
                self.heads[index].nonzero_exports =
                    self.heads[index].nonzero_exports.saturating_add(1);
            }
            self.submissions = self.submissions.saturating_add(1);
            trace_live_native_lifecycle("initial_modeset_complete");
            let head = &mut self.heads[index];
            head.submissions = head.submissions.saturating_add(1);
            head.presented_logical_checksum = head.last_checksum;
            head.presented_submissions = head.submissions;
            head.presented_content = head.pending_content.take();
            if head.output_frames.pending().is_some() {
                match head.output_frames.mark_initial_presented() {
                    Ok(presented) => {
                        trace_presented_output_damage(
                            "initial_presented",
                            head.output.id,
                            &presented,
                        );
                    }
                    Err(error) => adoption_errors.push(format!(
                        "initial compositor display-list transition failed for head {}: {error}",
                        head_id.raw(),
                    )),
                }
            }
            head.initial_modeset_submission = Some(head.submissions);
            let transition = self
                .output_lifecycles
                .get_mut(&output)
                .expect("a registered output has a head lifecycle")
                .mark_initialized(head_id);
            if !matches!(
                transition,
                LiveProductionMirrorHeadTransition::Accepted
                    | LiveProductionMirrorHeadTransition::GroupReady
            ) {
                adoption_errors.push(format!(
                    "semantic startup lifecycle rejected initialized head {}: {transition:?}",
                    head_id.raw(),
                ));
            }
            let (scene_generation, target_generation, mapping) = identities
                .get(&head_id)
                .copied()
                .expect("semantic startup retained head plan identity");
            tracing::info!(
                "sophia_live_head_bootstrap schema=1 status=worker_composed output={} head={} frame={} scene_generation={} target_generation={} mapping={} exports=1",
                output.raw(),
                head_id.raw(),
                frame.raw(),
                scene_generation,
                target_generation,
                mapping.reduced_name(),
            );
        }
        if !prepared.is_empty() {
            return Err("semantic startup retained an unadopted head owner".into());
        }
        if !adoption_errors.is_empty() {
            return Err(format!(
                "semantic startup adoption failed after retaining every KMS owner: {}",
                adoption_errors.join("; "),
            )
            .into());
        }
        Ok(frame)
    }

    fn cancel_semantic_startup_resources(
        &mut self,
        prepared: BTreeMap<sophia_engine::RenderHeadId, LiveProductionPreparedTopologyHead>,
    ) {
        for (head, owner) in prepared {
            let index = self.head_index_for_head(head).expect("prepared on this head");
            let cancelled = crate::cancel_prepared_rendered_topology_head(
                self.groups[self.heads[index].group].session.card(),
                owner,
            );
            if let Some(cleanup) = cancelled.cleanup {
                let cleanup =
                    cleanup.map_scanout_buffer(|owner| Box::new(owner) as Box<dyn std::any::Any>);
                if let Err(cleanup) = self.heads[index].scanout_custody.accept_cleanup(cleanup) {
                    self.output_topology_cleanup.push((head, cleanup));
                }
            }
            if cancelled.destroy != crate::LibdrmNativePrimaryPlaneResourceDestroyStatus::Destroyed
            {
                self.retire_failures = self.retire_failures.saturating_add(1);
            }
        }
    }

    /// Releases semantic startup work that never reached KMS.
    ///
    /// A worker command is affine even before framebuffer preparation. It must
    /// be polled to a terminal owner and dropped; merely clearing the head's
    /// passive bookkeeping would detach that renderer lease from cleanup.
    fn abort_semantic_startup_head_work(
        &mut self,
        output: OutputId,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let indices = self.head_indices(output);
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            let mut pending = false;
            for index in indices.iter().copied() {
                if !self.exporters[index].pending_frame() {
                    continue;
                }
                if !self.exporters[index].worker_in_flight() {
                    self.exporters[index].discard_pending_frame();
                    continue;
                }
                let selection = self.heads[index].selection;
                let export =
                    crate::LiveRenderedScanoutBufferExporter::export_rendered_scanout_buffer(
                        &mut self.exporters[index],
                        crate::LiveGbmEglFrameTargetRecord::new(selection.size()),
                    );
                pending |= export.status == crate::LiveRendererScanoutBufferExportStatus::Pending;
                // A terminal worker export has not acquired DRM ownership yet;
                // dropping it here returns the renderer lease to its worker.
                drop(export);
            }
            if !pending
                && indices
                    .iter()
                    .all(|index| !self.exporters[*index].pending_frame())
            {
                break;
            }
            if Instant::now() >= deadline {
                return Err("semantic startup renderer abort deadline expired".into());
            }
            std::thread::yield_now();
        }
        for index in indices {
            let head = &mut self.heads[index];
            head.pending_content = None;
            head.rendering_content = None;
            head.output_frames.discard_pending();
            tracing::info!(
                "sophia_live_head_bootstrap schema=1 status=aborted output={} head={} renderer_pending=0",
                output.raw(),
                head.head.raw(),
            );
        }
        Ok(())
    }
}
