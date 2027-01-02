use super::*;

impl LiveProductionVisualRuntime {
    pub fn drive_gpu_presentation(
        &mut self,
        scene: &LiveProductionCpuScene,
        native_scanout: Option<&mut LiveProductionNativeScanout>,
    ) -> Result<crate::LiveBackendRuntimeTickReport, Box<dyn std::error::Error>> {
        self.drive_gpu_presentation_on_target(scene, native_scanout)
    }

    pub(super) fn drive_gpu_presentation_on_target<T: NativePresentTarget>(
        &mut self,
        scene: &LiveProductionCpuScene,
        native_scanout: Option<&mut T>,
    ) -> Result<crate::LiveBackendRuntimeTickReport, Box<dyn std::error::Error>> {
        let transaction = match self
            .present_scheduler
            .poll_gate(self.presentation_feedback.resources_mut(), Instant::now())?
        {
            LiveProductionPresentGate::Idle
            | LiveProductionPresentGate::SubmittedInFlight
            | LiveProductionPresentGate::WaitingAcquire => {
                return self.run_observation_tick();
            }
            LiveProductionPresentGate::Reject(transaction) => {
                self.reject_gpu_presentation(transaction);
                return self.run_observation_tick();
            }
            LiveProductionPresentGate::Ready(transaction) => transaction,
        };
        let Some(native_scanout) = native_scanout else {
            self.present_scheduler.pop_front();
            self.reject_gpu_presentation(transaction);
            return self.run_observation_tick();
        };
        native_scanout
            .set_translation_motion_active(self.translations.active(self.translation_time()));
        let paced_interval = super::background_present::BACKGROUND_PRESENT_INTERVAL;
        let queued = self
            .present_scheduler
            .front()
            .ok_or("ready Present gate has no queued presentation")?;
        let queued_surface = queued.surface;
        let queued_candidate = queued.candidate.key();
        // A candidate that has already spent its first-visibility budget is
        // not parked again; it takes the ordinary rejection below, which is
        // what bounds the wait.
        let first_presentation = !self
            .production
            .committed_surfaces()
            .iter()
            .any(|state| state.surface == queued_surface)
            && !self.present_scheduler.front_first_visibility_exhausted();
        if !self.presentation_order.contains(&queued_surface)
            && self.instance_outputs(queued_surface).is_empty()
        {
            if first_presentation {
                self.present_scheduler.defer_first_visibility(
                    queued_candidate,
                    crate::LiveProductionFirstVisibilityReason::OutsidePresentationOrder,
                    std::time::Instant::now(),
                );
                return self.run_observation_tick();
            }
            self.skip_unpresentable(
                transaction,
                queued_candidate,
                queued_surface,
                crate::LiveProductionFirstVisibilityReason::OutsidePresentationOrder,
                paced_interval,
                Instant::now(),
            );
            return self.run_observation_tick();
        }

        tracing::trace!(
            transaction = transaction.raw(),
            candidate_surfaces = 1,
            committed_scene_surfaces = self.production.committed_surfaces().len(),
            queued_presents = self.present_scheduler.has_queued(),
            "preparing queued Present against committed scene"
        );
        let prepared = self
            .production
            .prepare_present_transaction(&queued.candidate);
        if !prepared.is_ready() {
            self.present_scheduler.pop_front();
            self.reject_gpu_presentation(transaction);
            return self.run_observation_tick();
        }
        let previous_geometry = self
            .production
            .committed_surfaces()
            .iter()
            .find(|state| state.surface == queued_surface)
            .map(|state| state.geometry);
        let candidate_geometry = prepared
            .candidate()
            .iter()
            .find(|state| state.surface == queued_surface)
            .map(|state| state.geometry)
            .ok_or("ready Present candidate lost its surface geometry")?;
        let applicable_outputs =
            self.present_retirement_outputs(queued_surface, previous_geometry, candidate_geometry)?;
        if applicable_outputs.is_empty() {
            if first_presentation {
                self.present_scheduler.defer_first_visibility(
                    queued_candidate,
                    crate::LiveProductionFirstVisibilityReason::NoApplicableOutput,
                    std::time::Instant::now(),
                );
                return self.run_observation_tick();
            }
            self.skip_unpresentable(
                transaction,
                queued_candidate,
                queued_surface,
                crate::LiveProductionFirstVisibilityReason::NoApplicableOutput,
                paced_interval,
                Instant::now(),
            );
            return self.run_observation_tick();
        }
        // Present's MSC belongs to one physical CRTC clock. Bind it before
        // submission so a multi-output cohort cannot change clock domains
        // according to whichever callback happens to arrive last.
        let clock_output = applicable_outputs[0];
        for output in &applicable_outputs {
            let index = self
                .outputs
                .output_index(*output)
                .ok_or("Present cohort targets an unknown logical output")?;
            let in_flight = self
                .outputs
                .output_native_scanout_in_flight(index)
                .ok_or("Present output in-flight state was not registered")?;
            let cleanup_pending = self
                .outputs
                .output_native_cleanup_pending(index)
                .ok_or("Present output cleanup state was not registered")?;
            let pending_frame = native_scanout.pending_frame(*output);
            // Mirrors can queue ordinary repaints while a sibling is still
            // presenting. A new Present must instead wait for every head's
            // existing retirement owner before claiming its own frame.
            if in_flight
                || cleanup_pending
                || !native_scanout.frame_queue_ready(*output)
                || native_scanout.output_retirement_protected(*output)
            {
                // The primary can no longer reach this: the reducer withholds
                // the presentation effect while it owes a native frame. A
                // cohort spanning outputs can still find a secondary busy, and
                // that one is drained by this same pass. Deferring silently is
                // what let the earlier deadlock hide, so it is said out loud --
                // at info, because the sessions that need this run at info and
                // a debug line there is the same silence by another name.
                // Coalesced on powers of two so a flood stays legible.
                self.present_output_busy_defers = self.present_output_busy_defers.saturating_add(1);
                if self.present_output_busy_defers.is_power_of_two() {
                    tracing::info!(
                        target: "sophia_scanout_evidence",
                        "sophia_live_present_defer schema=1 status=output_busy defers={} transaction={} output={} in_flight={in_flight} cleanup_pending={cleanup_pending} pending_frame={pending_frame}",
                        self.present_output_busy_defers,
                        transaction.raw(),
                        output.raw(),
                    );
                }
                return self.run_observation_tick();
            }
        }
        let mut mixed = self.presentation_feedback.resources().build_mixed_frame(
            transaction,
            None,
            queued.target,
            Some(queued.surface_clip),
            1.0,
        )?;
        let current_layer = mixed
            .layers
            .iter()
            .find_map(|layer| match layer {
                LiveOwnedMixedCompositionLayer::DmaBuf {
                    image_id,
                    frame,
                    placement,
                } => Some(LiveRetainedRendererImageLayer {
                    image_id: *image_id,
                    size: Size {
                        width: i32::try_from(frame.width).ok()?,
                        height: i32::try_from(frame.height).ok()?,
                    },
                    format: frame.format,
                    placement: *placement,
                }),
                #[cfg(feature = "experimental-shell-capture")]
                LiveOwnedMixedCompositionLayer::ManagedCapture { .. } => None,
                #[cfg(all(
                    feature = "experimental-panel-loan",
                    target_os = "linux",
                    target_pointer_width = "64",
                    target_has_atomic = "64"
                ))]
                LiveOwnedMixedCompositionLayer::Panel { .. } => None,
                LiveOwnedMixedCompositionLayer::Cpu { .. }
                | LiveOwnedMixedCompositionLayer::RendererImage { .. }
                | LiveOwnedMixedCompositionLayer::Snapshot { .. }
                | LiveOwnedMixedCompositionLayer::Solid { .. } => None,
            })
            .ok_or("ready Present frame did not retain its DMA-BUF")?;
        if !current_layer.has_unit_scale() {
            self.present_scheduler.pop_front();
            tracing::warn!(
                transaction = transaction.raw(),
                surface = queued_surface.index(),
                source_width = current_layer.size.width,
                source_height = current_layer.size.height,
                logical_width = current_layer
                    .placement
                    .clip
                    .unwrap_or(current_layer.placement.target)
                    .width,
                logical_height = current_layer
                    .placement
                    .clip
                    .unwrap_or(current_layer.placement.target)
                    .height,
                "rejected Present whose pixels do not match the logical X11 surface"
            );
            self.reject_gpu_presentation(transaction);
            return self.run_observation_tick();
        }
        let current_owned = mixed
            .layers
            .pop()
            .ok_or("ready Present frame lost its current DMA-BUF layer")?;
        let current_source = match current_owned {
            LiveOwnedMixedCompositionLayer::DmaBuf {
                image_id, frame, ..
            } => sophia_renderer_live::LiveOwnedHeadCompositionSource {
                surface: queued_surface,
                source: queued.candidate.target_buffer(),
                kind: sophia_renderer_live::LiveOwnedHeadCompositionSourceKind::DmaBuf {
                    image_id,
                    frame,
                },
            },
            _ => return Err("ready Present source changed renderer kind".into()),
        };
        let output_display_lists = applicable_outputs
            .iter()
            .map(|output| {
                let logical_viewport = self
                    .outputs
                    .logical_viewport(*output)
                    .ok_or("Present targets an unknown logical output")?;
                Ok((
                    *output,
                    self.display_list_for_present(
                        *output,
                        logical_viewport,
                        prepared.candidate(),
                        &self.presentation_order,
                        Some(queued_surface),
                    )?,
                ))
            })
            .collect::<Result<Vec<_>, Box<dyn std::error::Error>>>()?;
        // Sources are read from the scene against the candidate this Present plans,
        // never from a set captured when it was enqueued. A Present held behind a
        // layout epoch plans a scene that moved on while it waited.
        let cpu_layers =
            scene.presentation_variant_layers(prepared.candidate(), &self.sampled_surface_order());
        let head_sources = live_present_head_composition_sources(
            queued_surface,
            current_source,
            self.present_sampling(&applicable_outputs),
            prepared.candidate(),
            output_display_lists.iter().map(|(_, list)| list),
            &cpu_layers,
            |surface| {
                self.displayed_surfaces
                    .get(&surface)
                    .map(|displayed| &displayed.layer)
            },
            // A neighbouring surface still displayed by a direct flip has no
            // renderer image to compose from; its source is the client's
            // still-held planes, exactly as on the retained requeue path.
            |surface| {
                self.displayed_surfaces
                    .get(&surface)
                    .and_then(|displayed| self.displayed_direct_frame(displayed.layer.image_id))
            },
        )?;
        let mut output_head_frames = output_display_lists
            .into_iter()
            .map(|(output, output_display_list)| {
                Ok((
                    output,
                    self.compose_native_head_frames_from_sources(
                        native_scanout,
                        output,
                        prepared.candidate(),
                        output_display_list,
                        (transaction.raw(), Some(&prepared)),
                        &head_sources,
                    )?,
                ))
            })
            .collect::<Result<Vec<_>, Box<dyn std::error::Error>>>()?;
        // Old geometry can require repainting a head after the current pixels
        // have scrolled completely out of it. Such a frame captures no image
        // for this Present, so it cannot own its copy-completion retirement.
        // Keep the clearing repaint, but settle the invisible client as Skipped.
        if !live_present_head_frames_capture_image(&output_head_frames, current_layer.image_id) {
            self.settle_uncaptured_present(
                native_scanout,
                UncapturedPresent {
                    transaction,
                    candidate: queued_candidate,
                    surface: queued_surface,
                    image: current_layer.image_id,
                    first_presentation,
                    paced_interval,
                },
                prepared.candidate(),
                output_head_frames,
                std::time::Instant::now(),
            )?;
            return self.run_observation_tick();
        }
        if self.present_scheduler.take_diagnose_first_mixed_export() {
            let (cpu_layers, dmabuf_layers) =
                head_sources
                    .iter()
                    .fold((0usize, 0usize), |(cpu, dmabuf), source| {
                        match source.kind {
                    sophia_renderer_live::LiveOwnedHeadCompositionSourceKind::Cpu(_) => {
                        (cpu.saturating_add(1), dmabuf)
                    }
                    sophia_renderer_live::LiveOwnedHeadCompositionSourceKind::DmaBuf { .. }
                    | sophia_renderer_live::LiveOwnedHeadCompositionSourceKind::RendererImage {
                        ..
                    } => (cpu, dmabuf.saturating_add(1)),
                }
                    });
            let (diagnostic_output, diagnostic_frames) = output_head_frames
                .first_mut()
                .ok_or("head planner produced no diagnostic output")?;
            let diagnostic = diagnostic_frames
                .pop()
                .ok_or("head planner produced no diagnostic frame")?;
            let (status, detail) =
                native_scanout.diagnose_mixed_frame(*diagnostic_output, diagnostic.frame);
            native_scanout.rollback_renderer_image(current_layer.image_id)?;
            self.present_scheduler.pop_front();
            self.reject_gpu_presentation(transaction);
            let _ = self.presentation_feedback.disconnect();
            return Err(Box::new(crate::LiveNativeMixedDiagnosticComplete {
                status,
                detail,
                cpu_layers,
                dmabuf_layers,
                live_sources: self.presentation_feedback.resources().source_count(),
                live_fences: self.presentation_feedback.resources().fence_count(),
                live_transactions: self.presentation_feedback.resources().presentation_count(),
            }));
        }
        let output_count = self.outputs.output_count();
        // Chrome is observed only for frames that reach a head. A Present
        // deferred or rejected above composed nothing the screen will show, and
        // recording it would seed a pair of generations no scanout produced.
        self.record_focus_ring_observation(
            prepared.candidate(),
            LiveChromeObservationSource::Present,
            false,
        )?;
        let frames = match native_scanout
            .queue_present_output_head_composition_frames(transaction, output_head_frames)
        {
            Ok(frames) => frames,
            Err(error) if self.handle_preview_refusal(error.as_ref()) => {
                return self.run_observation_tick();
            }
            Err(error) => return Err(error),
        };
        self.present_scheduler.pop_front();
        let mut submitted = LiveProductionSubmittedPresent::new(
            frames.clone(),
            clock_output,
            queued_candidate,
            transaction,
            queued_surface,
            prepared,
            current_layer,
        )
        .ok_or("Present rendering has no output cohort")?;
        submitted.image_reads = self.image_reads_for_sources(&head_sources);
        submitted.recovery_sources = head_sources;
        submitted.recovery_order = self.presentation_order.clone();
        self.present_scheduler.mark_rendering(submitted);

        let production = &self.production;
        let surface_metadata = &self.surface_metadata;
        let outputs = &mut self.outputs;
        let mut adapter = crate::LiveProductionOutputRuntimeAdapter::new(
            output_count,
            |index, committed: &[CommittedSurfaceState]| -> Result<_, Box<dyn std::error::Error>> {
                let output_id = outputs
                    .output_id(index)
                    .ok_or("production output index was not registered")?;
                outputs.run_output(index, committed, |runtime| {
                    native_scanout.run_tick(
                        output_id,
                        runtime,
                        compositor_tick_input_for_committed(
                            committed,
                            surface_metadata,
                            0,
                            Vec::new(),
                            None,
                        ),
                    )
                })
            },
        );
        let reports = production.run_outputs(&mut adapter)?;
        use crate::LiveTrackedRenderedPrimaryPlaneScanoutSubmitStatus as Status;
        let mut selected_report = None;
        for (index, report) in reports.into_iter().enumerate() {
            let output = self
                .outputs
                .output_id(index)
                .ok_or("Present tick report lost its logical output")?;
            super::native::check_frame_service_report(
                &report,
                native_scanout.has_preview_frame_failure(output),
            )?;
            if !frames.contains_key(&output) {
                if report
                    .rendered_primary_plane_scanout_submit
                    .is_some_and(|submit| submit.status == Status::SubmittedWaitingForPageFlip)
                {
                    let content = native_scanout
                        .submitted_content(output)
                        .ok_or("independent native submit lost its content")?;
                    self.settle_submission_ownership(native_scanout, output, content, None)?;
                    self.observe_software_present_frame_submitted(content.frame())?;
                }
                continue;
            }
            if selected_report.is_none() {
                selected_report = Some(report.clone());
            }
            match report
                .rendered_primary_plane_scanout_submit
                .map(|submit| submit.status)
            {
                Some(Status::SubmittedWaitingForPageFlip) => {
                    native_scanout.discard_presentation_feedback(Some(output));
                    if let Some(submitted_transaction) =
                        self.present_scheduler.mark_output_submitted(output)?
                    {
                        self.presentation_feedback
                            .resources_mut()
                            .mark_submitted(submitted_transaction)?;
                    }
                    self.observe_software_present_frame_submitted(frames[&output])?;
                }
                Some(Status::ScanoutExportPending)
                | Some(Status::AlreadyInFlight | Status::CleanupPending)
                | None => {}
                Some(status) => {
                    if status == Status::ScanoutExportFailed
                        && let Some(detail) = report
                            .rendered_primary_plane_scanout_submit
                            .and_then(|submit| submit.export_detail)
                    {
                        if native_scanout.has_preview_frame_failure(output) {
                            continue;
                        }
                        return Err(detail.into());
                    }
                    return Err(format!(
                        "Present output cohort failed after admission: output={} status={status:?}",
                        output.raw()
                    )
                    .into());
                }
            }
        }
        selected_report.ok_or_else(|| "Present cohort produced no output tick report".into())
    }
}

impl LiveProductionVisualRuntime {
    /// Settle a Present no head can carry, paced to the background interval.
    ///
    /// An onscreen client is paced by retirement: its Present completes from a
    /// real page flip, so it redraws at the head's rate. A client whose window
    /// cannot reach a screen used to be settled in the same owner pass its
    /// Present arrived in, which paced it by nothing at all -- `glxgears`
    /// dragged offscreen ran at nine thousand frames a second, and every one of
    /// them cost owner-loop present handling, a protocol completion and its
    /// evidence. Parking the candidate withholds the Idle that frees its
    /// buffer, so the client blocks on its own back buffers exactly as a
    /// visible one does. Completion waits at most one background interval.
    ///
    /// The verdict is not revisited at the tick. A surface that becomes
    /// visible again releases its parked buffers early and presents a newer
    /// buffer, which enters the queue runnable and is composed normally.
    ///
    /// A candidate that has already spent its first-visibility budget is not
    /// made to wait a second time; the budget exists to bound exactly this
    /// kind of wait.
    fn skip_unpresentable(
        &mut self,
        transaction: TransactionId,
        candidate: sophia_protocol::SurfaceTransactionKey,
        surface: SurfaceId,
        reason: crate::LiveProductionFirstVisibilityReason,
        interval: std::time::Duration,
        now: Instant,
    ) {
        let fallback = self
            .present_scheduler
            .front()
            .map(|queued| queued.candidate.target_geometry);
        let visible_at_park = fallback.is_some_and(|geometry| {
            !self
                .background_visible_surfaces([(surface, geometry)])
                .is_empty()
        });
        if !self.present_scheduler.front_first_visibility_exhausted()
            && self
                .present_scheduler
                .defer_to_frame_tick(candidate, now, interval, visible_at_park)
        {
            // Coalesced on powers of two, like the busy-output defer above: a
            // paced client produces one of these per frame, and a line each
            // would be the evidence flood this pacing exists to stop.
            let paced = self.present_scheduler.paced_skips();
            if paced.is_power_of_two() {
                tracing::info!(
                    "sophia_live_present_pace schema=1 status=parked paced={paced} transaction={} surface={} reason={reason:?} interval_usec={}",
                    transaction.raw(),
                    surface.index(),
                    interval.as_micros(),
                );
            }
            for overflowed in self.present_scheduler.bound_frame_tick_parking() {
                self.reject_gpu_presentation(overflowed);
            }
            return;
        }
        self.present_scheduler.pop_front();
        self.reject_gpu_presentation(transaction);
    }

    /// Settle a Present no composed head frame captures: its surface scrolled
    /// out of every head, or a WM presentation replaced it on every
    /// applicable output without a preview of it (t246). A first Present is
    /// parked for first visibility, within that budget; any other takes the
    /// clearing repaint to the heads and is skipped, parked until the background
    /// deadline while the pacing allows, else rejected. The driver's own branch,
    /// moved here unchanged so the lifecycle target can execute it.
    pub(super) fn settle_uncaptured_present<T: NativeCompositionTarget>(
        &mut self,
        native_scanout: &mut T,
        present: UncapturedPresent,
        candidate: &[CommittedSurfaceState],
        output_head_frames: Vec<(OutputId, Vec<LiveProductionHeadCompositionFrame>)>,
        now: Instant,
    ) -> Result<(), Box<dyn std::error::Error>> {
        if present.first_presentation {
            // The settled column can be onscreen while its animated
            // position is still outside the head. Keep its first buffer
            // and admission debt; other surfaces may run while it waits.
            self.present_scheduler.defer_first_visibility(
                present.candidate,
                crate::LiveProductionFirstVisibilityReason::OutsideHeadFrames,
                now,
            );
            return Ok(());
        }
        tracing::debug!(
            transaction = present.transaction.raw(),
            surface = present.surface.index(),
            image = present.image.raw(),
            "skipped Present absent from lowered physical head frames"
        );
        // The clearing repaint reaches the heads, so its chrome is observed
        // as the Present turn's view of the scene.
        self.record_focus_ring_observation(candidate, LiveChromeObservationSource::Present, false)?;
        if let Err(error) =
            native_scanout.queue_retained_batch(output_head_frames, &BTreeSet::new())
        {
            if preview_custody::image_pending(error.as_ref()) {
                // The clearing repaint and the skip must settle together.
                return Ok(());
            }
            return Err(error);
        }
        self.skip_unpresentable(
            present.transaction,
            present.candidate,
            present.surface,
            crate::LiveProductionFirstVisibilityReason::OutsideHeadFrames,
            present.paced_interval,
            now,
        );
        Ok(())
    }

    /// Idle the client buffer a successor flip has just replaced on `output`.
    ///
    /// Does nothing unless a direct frame is recorded as displayed there. The
    /// caller is any retirement on that output, because both a direct and a
    /// composed successor take the plane away from the displayed buffer, and
    /// only after that has happened is releasing it lawful.
    ///
    /// A Present the registry no longer knows -- torn down with its client, or
    /// already released along some other path -- is not an error here: the
    /// obligation this discharges is "do not release too early", and a buffer
    /// that is already gone cannot be released too early.
    /// Release every directly displayed buffer, because the session is ending.
    ///
    /// The successor that would normally retire one is not coming. Errors are
    /// swallowed deliberately: shutdown reports its own outcome, and a Present
    /// the registry has already forgotten is not a reason to fail a teardown.
    pub(super) fn release_displayed_direct_presents(&mut self) {
        let outputs = self
            .displayed_direct_presents
            .keys()
            .copied()
            .collect::<Vec<_>>();
        for output in outputs {
            // Shutdown has no successor and nothing left to compose from a
            // snapshot, so there is nothing to promote.
            let _ = self.idle_superseded_direct_present(output, None);
        }
    }

    pub(super) fn idle_superseded_direct_present(
        &mut self,
        output: OutputId,
        native_scanout: Option<&mut crate::LiveProductionNativeScanout>,
    ) -> Result<(), Box<dyn std::error::Error>> {
        self.idle_superseded_direct_present_on_target(output, native_scanout)
    }

    pub(super) fn idle_superseded_direct_present_on_target<T: NativeRetirementTarget>(
        &mut self,
        output: OutputId,
        native_scanout: Option<&mut T>,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let Some(transaction) = self.displayed_direct_presents.remove(&output) else {
            return Ok(());
        };
        // If a composed successor sampled this buffer, its compose captured a
        // compositor-owned snapshot under this id; promoting it now, before
        // the release, is what lets every later retained frame show these
        // pixels after the client has its buffer back. A direct successor
        // captured nothing -- the surface's newest content is that successor
        // itself -- so a promotion that finds nothing is ordinary.
        if let Some(native_scanout) = native_scanout {
            let image = crate::presentation::renderer_image_for_present(transaction);
            if let Err(error) = native_scanout.promote_renderer_image(image) {
                tracing::warn!(
                    transaction = transaction.raw(),
                    ?error,
                    "a superseded direct present could not promote its captured snapshot"
                );
            }
        }
        match self.presentation_feedback.idle_displayed(transaction) {
            Ok(outcome) => self.route_present_feedback(outcome),
            // The only way this can fail is that the registry no longer knows
            // the Present -- torn down with its client, or released along some
            // other path. Not an error: the obligation being discharged is
            // "do not release too early", and a buffer already gone cannot be
            // released too early.
            Err(crate::LivePresentFeedbackError::UnknownPresentation { .. }) => {
                tracing::debug!(
                    transaction = transaction.raw(),
                    output = output.raw(),
                    "directly displayed Present was released before its successor retired it"
                );
            }
        }
        Ok(())
    }
}

/// A Present the driver composed but no head frame captures.
#[derive(Clone, Copy, Debug)]
pub(super) struct UncapturedPresent {
    pub transaction: TransactionId,
    pub candidate: sophia_protocol::SurfaceTransactionKey,
    pub surface: SurfaceId,
    pub image: LiveRendererImageId,
    pub first_presentation: bool,
    pub paced_interval: std::time::Duration,
}

/// A copy Present requires a capture of its exact image in at least one
/// physical head frame. Geometry overlap before clipping or animation is not
/// proof that a renderer will consume the candidate pixels.
pub fn live_present_head_frames_capture_image(
    frames: &[(OutputId, Vec<LiveProductionHeadCompositionFrame>)],
    image: LiveRendererImageId,
) -> bool {
    frames.iter().flat_map(|(_, heads)| heads).any(|head| {
        head.frame.layers.iter().any(|layer| {
            matches!(layer,
            LiveOwnedMixedCompositionLayer::DmaBuf { image_id, .. } if *image_id == image)
        })
    })
}
