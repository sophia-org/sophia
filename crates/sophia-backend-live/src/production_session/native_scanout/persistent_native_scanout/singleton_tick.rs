impl LiveProductionNativeScanout {
    pub fn run_tick(
        &mut self,
        output: OutputId,
        runtime: &mut crate::LiveBackendRuntimeAssembly,
        input: CompositorBackendTickInput,
    ) -> Result<crate::LiveBackendRuntimeTickReport, Box<dyn std::error::Error>> {
        self.retry_output_topology_cleanup();
        if !self.output_topology_allows_frame_service() {
            return Err(
                "ordinary native frame scheduling is quarantined during topology preparation"
                    .into(),
            );
        }
        if self.preview_recovery_blocks(output)? {
            self.retire_ready_and_retry_cleanup(output, runtime)?;
            return Ok(runtime.run_tick(input)?);
        }
        self.activate_deferred_mirror_generation(output)?;
        if self.head_indices(output).len() > 1 {
            let report = self.run_mirror_group_scene_tick(output, runtime, input)?;
            if self.mirror_poison_drained(output) {
                return Err("mirror generation failed after physical ownership drained".into());
            }
            // Sampled here too: a mirror output is where concurrent depth
            // is expected to exceed one, so omitting it would leave the
            // measurement blind to the case it exists to describe.
            self.observe_in_flight_depth();
            return Ok(report);
        }
        let index = self.primary_head(output)?;
        if self.heads[index].first_flip_refused() {
            self.retire_ready_and_retry_cleanup(output, runtime)?;
            return Ok(runtime.run_tick(input)?);
        }
        // Keep the exporter queue intact until this CRTC is available.
        if self.heads[index].cursor_flight.is_some() {
            return Ok(runtime.run_tick(input)?);
        }
        if !self.exporter_mut(output)?.pending_frame() {
            self.retire_ready_and_retry_cleanup(output, runtime)?;
            return Ok(runtime.run_tick(input)?);
        }
        #[cfg(all(
            feature = "experimental-panel-loan",
            target_os = "linux",
            target_pointer_width = "64",
            target_has_atomic = "64"
        ))]
        let panel_expected = {
            let head = &self.heads[index];
            let content = if self.exporters[index].worker_in_flight() {
                head.rendering_content
            } else {
                head.pending_content
            };
            content
                .filter(|_| {
                    head.enabled
                        && self.enabled_head_count() == 1
                        && self.logical_outputs.len() == 1
                        && !self.output_topology_preparation_active()
                })
                .map(|c| self.native_frame_identity(index, output, c.frame()))
        };
        #[cfg(all(
            feature = "experimental-panel-loan",
            feature = "libdrm-events",
            target_os = "linux",
            target_pointer_width = "64",
            target_has_atomic = "64"
        ))]
        if let Some(id) = panel_expected
            && crate::sheet_cadence::active()
        {
            let head = &self.heads[index];
            let period = head
                .selection
                .mode()
                .and_then(|mode| {
                    super::refresh::mode_field_interval(
                        mode.clock(),
                        mode.hsync().2,
                        mode.vsync().2,
                        mode.flags().contains(::drm::control::ModeFlags::INTERLACE),
                    )
                })
                .unwrap_or_default();
            crate::sheet_cadence::start(id, Self::monotonic_ust_usec(), period);
        }
        self.arm_singleton_retirement(index, output, runtime);
        self.prepare_layout_probe_turn(index);
        let group = self.heads[index].group;
        // Arm the cursor to ride this frame's commit, when one is
        // pending. The request is being built anyway, so the ride costs
        // nothing -- and it is the only way a cursor moves while frames
        // are flowing, since the CRTC is then never free for a
        // cursor-only commit. Settled below only when the submit was
        // accepted; a deferred or failed submission leaves the position
        // pending, because a cursor must never be lost to a frame that
        // did not happen.
        // Its cursor stays pending for the next commit, so that what the driver
        // may call busy is the picture alone.
        let first_borrowed_flip =
            self.exporters[index].borrows_renderer() && self.heads[index].owes_first_flip();
        let cursor_ride = if first_borrowed_flip {
            None
        } else {
            self.arm_cursor_ride(index)
        };
        runtime.set_cursor_ride_request(output, cursor_ride.map(|(cursor, _)| cursor));
        let (mut report, exported_nonzero, worker_was_in_flight, submitted_direct, busy_flip) = {
            let groups = &mut self.groups;
            let head = &mut self.heads[index];
            let exporter = self
                .exporters
                .get_mut(index)
                .ok_or_else(|| format!("native output {} has no exporter", output.raw()))?;
            #[cfg(feature = "experimental-panel-overlay-flip")]
            if let Some(plane) = &groups[group].panel_overlay.reserved
                && plane.active()
            {
                exporter.panel_trial.plane = Some(plane.clone());
            }
            let worker_was_in_flight = exporter.worker_in_flight();
            let export_attempts_before = exporter.cpu_frame_export_attempts();
            let direct_flips_before = exporter.direct_scanout_flips();
            let device = crate::TargetPropertyDevice::new(
                groups[group].session.card(),
                &head.primary_properties,
                groups[group].session.card().property_identity(),
                head.target_generation,
            )
            .repeat_busy_flip(first_borrowed_flip);
            #[cfg(all(
                feature = "experimental-panel-loan",
                target_os = "linux",
                target_pointer_width = "64",
                target_has_atomic = "64"
            ))]
            exporter.expect_panel_frame(panel_expected);
            let report = runtime
                .run_tick_with_native_gbm_rendered_primary_plane_scanout_exporter_with(
                    input, &device, exporter,
                );
            #[cfg(all(
                feature = "experimental-panel-loan",
                target_os = "linux",
                target_pointer_width = "64",
                target_has_atomic = "64"
            ))]
            exporter.expect_panel_frame(None);
            let report = report?;
            let exported_nonzero = exporter.cpu_frame_export_attempts() > export_attempts_before
                && head.pending_nonzero_pixel_bytes > 0;
            // Whether the submission this tick produced -- if it produced
            // one -- put the client's own buffer on the plane. Read as a
            // difference rather than a flag because the exporter is
            // several calls away from the submit that consumed its export,
            // and a flag would have to be cleared by whichever of those
            // calls ran last.
            let submitted_direct = exporter.direct_scanout_flips() > direct_flips_before;
            if !exporter.pending_cpu_frame() {
                head.pending_nonzero_pixel_bytes = 0;
            }
            (
                report,
                exported_nonzero,
                worker_was_in_flight,
                submitted_direct,
                device.busy_flip(),
            )
        };
        if let Some(busy) = busy_flip {
            tracing::info!(
                target: "sophia_scanout_evidence",
                "sophia_native_first_flip schema=1 status=busy output={} head={} retries={} waited_usec={} end={:?}",
                output.raw(),
                self.heads[index].head.raw(),
                busy.retries,
                busy.waited.as_micros(),
                busy.end,
            );
        }
        if exported_nonzero {
            self.nonzero_exports = self.nonzero_exports.saturating_add(1);
            self.heads[index].nonzero_exports = self.heads[index].nonzero_exports.saturating_add(1);
        }
        if let Some(retire) = report.rendered_primary_plane_scanout_retire {
            self.observe_retire(index, retire);
        }
        self.observe_callbacks(index, report.page_flip_callbacks.clone());
        if report.page_flip_callbacks.accepted > 0 {
            self.trace_singleton_shell_native_completion(index, runtime);
        }
        let worker_is_in_flight = self
            .exporter(output)
            .is_some_and(crate::NativeGbmRenderedScanoutBufferDiscoveryExporter::worker_in_flight);
        let renderer_started = {
            let head = &mut self.heads[index];
            advance_live_production_renderer_content(
                worker_was_in_flight,
                worker_is_in_flight,
                &mut head.pending_content,
                &mut head.rendering_content,
            )?
        };
        if renderer_started && self.heads[index].output_frames.pending().is_some() {
            self.heads[index]
                .output_frames
                .mark_rendering()
                .map_err(|error| {
                    format!("compositor display-list render transition failed: {error}")
                })?;
        }
        let refused_first_flip = report
            .rendered_primary_plane_scanout_submit
            .is_some_and(|submit| first_flip_was_refused(submit.status, busy_flip));
        if let Some(submit) = report.rendered_primary_plane_scanout_submit {
            self.heads[index].last_submit_report = Some(submit);
            use crate::LiveTrackedRenderedPrimaryPlaneScanoutSubmitStatus as Status;
            match submit.status {
                Status::SubmittedWaitingForPageFlip => {
                    let native_frame = self.heads[index].accepted_native_frame(
                        runtime
                            .submitted_rendered_frame_correlation(output)
                            .and_then(|correlation| correlation.native),
                        self.native_frame_owner,
                        output,
                    )?;
                    let nonzero_rgb_pixels = self
                        .exporter(output)
                        .map_or(0, |exporter| exporter.composition_nonzero_rgb_pixels());
                    let content = self.heads[index]
                        .take_accepted_content(native_frame, nonzero_rgb_pixels)?;
                    trace_live_native_lifecycle("kms_submit_accepted");
                    self.submissions = self.submissions.saturating_add(1);
                    self.heads[index].submissions = self.heads[index].submissions.saturating_add(1);
                    self.heads[index].submitted_clock_source =
                        self.clock_source_for_submission(index);
                    self.heads[index].submitted_at = Some(Instant::now());
                    self.heads[index].first_flip =
                        LiveHeadFirstFlip::Accepted(self.heads[index].target_generation);
                    self.heads[index].completion_fence_status =
                        crate::LibdrmNativeCompletionFenceStatus::Unsupported;
                    self.heads[index].submitted_ust_usec = Some(Self::monotonic_ust_usec());
                    self.heads[index].submitted_checksum = Some(self.heads[index].last_checksum);
                    self.heads[index].submitted_sequence = Some(self.heads[index].submissions);
                    self.heads[index].submitted_content = content;
                    self.heads[index].submitted_direct = submitted_direct;
                    self.observe_layout_witness_submit(index, submit);
                    // Settled only if the cursor actually rode: a
                    // combined commit the driver refused retries with the
                    // primary alone, and settling then would record a
                    // cursor the plane is not showing. The position stays
                    // pending instead, for a later commit.
                    if let Some((_, placement)) = cursor_ride {
                        if submit.cursor_dropped {
                            self.cursor_combined_drops =
                                self.cursor_combined_drops.saturating_add(1);
                        } else {
                            self.settle_atomic_cursor(index, placement, true);
                        }
                    }
                    if matches!(
                        content,
                        Some(
                            LiveProductionScanoutContent::MixedPresent {
                                nonzero_rgb_pixels: 1..,
                                ..
                            } | LiveProductionScanoutContent::RetainedMixed {
                                nonzero_rgb_pixels: 1..,
                                ..
                            } | LiveProductionScanoutContent::HeadComposition {
                                nonzero_rgb_pixels: 1..,
                                ..
                            }
                        )
                    ) {
                        self.nonzero_exports = self.nonzero_exports.saturating_add(1);
                        self.heads[index].nonzero_exports =
                            self.heads[index].nonzero_exports.saturating_add(1);
                    }
                    let output = self.heads[index].output.id;
                    let cycle = u64::try_from(self.heads[index].submissions).unwrap_or(u64::MAX);
                    let frame = content.map_or(0, |content| content.frame().raw());
                    tracing::trace!(
                        "sophia_live_native_page_flip schema=1 status=submitted output={} submission={} content={:?} frame={}",
                        output.raw(),
                        cycle,
                        content,
                        frame,
                    );
                    tracing::trace!(
                        "sophia_live_native_head_page_flip schema=2 status=submitted output={} head={} submission={} content={:?} frame={}",
                        output.raw(),
                        self.heads[index].head.raw(),
                        cycle,
                        content,
                        frame,
                    );
                    if let Err(error) = self.production_page_flips.submit(output, cycle) {
                        self.vsync_overlap_rejections =
                            self.vsync_overlap_rejections.saturating_add(1);
                        tracing::error!(
                            "sophia_live_native_pacing schema=1 status=submit_rejected output={} submission={} error={error:?}",
                            output.raw(),
                            cycle,
                        );
                    }
                }
                _ if refused_first_flip => {
                    self.submit_failures = self.submit_failures.saturating_add(1);
                }
                Status::ScanoutExportPending => {
                    if worker_was_in_flight && !worker_is_in_flight {
                        self.settle_deferred_renderer_content(index)?;
                    }
                    self.submit_deferred = self.submit_deferred.saturating_add(1);
                }
                Status::AlreadyInFlight | Status::CleanupPending => {
                    self.submit_deferred = self.submit_deferred.saturating_add(1);
                }
                status => {
                    if status == Status::ScanoutExportFailed
                        && let Some(failure) = self.preview_failure_for_head(
                            index,
                            worker_was_in_flight,
                            submit.export_detail,
                        )
                    {
                        self.record_preview_failure(failure)?;
                    }
                    let failed_content =
                        self.heads[index].take_failed_content(worker_was_in_flight);
                    self.submit_failures = self.submit_failures.saturating_add(1);
                    tracing::warn!(
                        "sophia_live_native_submit schema=1 status=failed output={} reason={status:?} content={failed_content:?} export={:?} scanout_buffer={:?} resources={:?} framebuffer={:?} submit={:?} commit={:?}",
                        self.heads[index].output.id.raw(),
                        submit.export,
                        submit.scanout_buffer,
                        submit.resources,
                        submit.framebuffer,
                        submit.submit,
                        submit.commit_submit,
                    );
                }
            }
        }
        if refused_first_flip
            && let Some(submit) = report.rendered_primary_plane_scanout_submit.as_mut()
        {
            self.heads[index].refuse_first_flip(worker_was_in_flight, &mut submit.status);
        }
        self.max_in_flight_ticks = self
            .max_in_flight_ticks
            .max(report.rendered_primary_plane_scanout_in_flight_ticks);
        self.observe_in_flight_depth();
        Ok(report)
    }
}

impl LiveProductionNativeHead {
    /// The native frame an accepted submission names, when its captured
    /// identity is this owner's, head's and current target's. Shared with
    /// the combined accept controls.
    pub(crate) fn accepted_native_frame(
        &self,
        captured: Option<crate::LiveNativeFrameIdentity>,
        owner: crate::NativeFrameOwner,
        output: OutputId,
    ) -> Result<LiveProductionNativeFrameId, &'static str> {
        let identity =
            captured.ok_or("accepted native submission has no captured native identity")?;
        let native_frame = LiveProductionNativeFrameId::from_raw(identity.frame());
        if identity != owner.frame(output, self.head, self.target_generation, native_frame.raw()) {
            return Err("accepted native submission belongs to another owner/head/target");
        }
        Ok(native_frame)
    }

    /// Takes the one content owner an accepted submission names and moves
    /// its frame on: rendering promotes to submitted, pending marks
    /// submitted.
    pub(crate) fn take_accepted_content(
        &mut self,
        native_frame: LiveProductionNativeFrameId,
        nonzero_rgb_pixels: usize,
    ) -> Result<Option<LiveProductionScanoutContent>, String> {
        let selected_rendering = self
            .rendering_content
            .is_some_and(|content| content.frame() == native_frame);
        let selected_pending = self
            .pending_content
            .is_some_and(|content| content.frame() == native_frame);
        if selected_rendering == selected_pending {
            return Err(
                "accepted native submission must name exactly one retained content owner".into(),
            );
        }
        let content = if selected_rendering {
            self.rendering_content.take()
        } else {
            self.pending_content.take()
        };
        // This is the head's pixel proof, not a measurement of this frame: a
        // readback costs a whole framebuffer, so a renderer context takes a
        // bounded number of them and then keeps the last. It answers "this
        // head has put light on a screen", which is what startup readiness
        // asks of it.
        let content = content.map(|content| content.with_nonzero_rgb_pixels(nonzero_rgb_pixels));
        if selected_rendering && self.output_frames.rendering().is_some() {
            self.output_frames
                .promote_rendering_to_submitted()
                .map_err(|error| format!("compositor display-list worker promotion failed: {error}"))?;
        } else if !selected_rendering && self.output_frames.pending().is_some() {
            self.output_frames
                .mark_submitted()
                .map_err(|error| format!("compositor display-list submit transition failed: {error}"))?;
        }
        Ok(content)
    }

    /// A failed submission's content: the rendering frame when the worker
    /// was in flight, else the pending one, with its output frame discarded.
    pub(crate) fn take_failed_content(
        &mut self,
        worker_was_in_flight: bool,
    ) -> Option<LiveProductionScanoutContent> {
        let failed_content = if worker_was_in_flight {
            self.rendering_content.take()
        } else {
            self.pending_content.take()
        };
        if worker_was_in_flight {
            self.output_frames.discard_rendering();
        } else {
            self.output_frames.discard_pending();
        }
        failed_content
    }
}
