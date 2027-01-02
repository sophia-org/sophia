{
    #[cfg(feature = "remote-login")]
    if let Some(owner) = &mut scripting.remote {
        owner.drain();
    }
    include!("lifecycle/seat.rs");
    if render_owners.seat_active && !output_topology_owner.input_quarantined() {
        application_launches.service_captures(native_scanout.as_mut(), runtime.as_mut(), scene);
    } else {
        application_launches.revoke_captures();
    }
    include!("lifecycle/applications.rs");
        InputDeliveryPhase {
                    sender: Some(input_sender),
            receiver: input_delivery_receiver,
            state: &mut input_delivery,
            client_key_release_barrier: &mut client_key_release_barrier,
            proof_started_at: &mut input_proof_started_at,
            post_input_deadline: &mut post_input_deadline,
        }
        .drain()?;
        if emergency_exit_requested && input_delivery.pending.is_empty() {
            break;
        }
        if !input_text_match
            && let (Some(expected), Some(result)) = (
                config
                    .inject_text
                    .as_deref()
                    .or(config.expect_physical_text.as_deref()),
                input_proof_result,
            )
            && let Some(received) = result.received()?
        {
            if received != expected.as_bytes() {
                return Err(format!(
                    "persistent live session terminal received incorrect input: expected_bytes={} received_bytes={}",
                    expected.len(),
                    received.len(),
                )
                .into());
            }
            input_text_match = true;
            crate::session_println!(
                "sophia_live_session_input schema=3 status=semantic_complete source={} text_match=true bytes={}",
                if config.inject_text.is_some() {
                    "synthetic"
                } else {
                    "physical"
                },
                received.len(),
            );
            std::io::stdout().flush()?;
        }
        if let Some(post_input_deadline) = post_input_deadline
            && Instant::now() >= post_input_deadline
            && !input_text_match
        {
            return Err(
                "persistent live session timed out waiting for the terminal to receive exact text and Return"
                    .into(),
            );
        }
        if input_presented_latency.is_none()
            && let Some(post_input_deadline) = post_input_deadline
            && Instant::now() >= post_input_deadline
        {
            if !input_pixel_change {
                return Err(format!(
                    "persistent live session timed out waiting for pixels after flushed X11 input: expected={} flushed={} authority_batches_after_input={} cpu_updates_after_input={} baseline_checksum={injection_checksum:?} final_checksum={:?} baseline_generation={input_surface_generation:?} final_generation={:?} input_surface_pixel_change={input_surface_pixel_change} native_submission_baseline={input_change_submission_baseline:?} native_submissions={} native_callbacks={}",
                    input_delivery.events_expected,
                    input_delivery.events_flushed,
                    metrics.batches.saturating_sub(input_batch_baseline.unwrap_or(metrics.batches)),
                    metrics.cpu_buffer_updates.saturating_sub(input_cpu_update_baseline.unwrap_or(metrics.cpu_buffer_updates)),
                    scene.last_report().map(|report| report.checksum),
                    input_surface.and_then(|surface| {
                        runtime.as_ref().and_then(|runtime| {
                            scene.surface_buffer_generation(runtime.committed_surfaces(), surface)
                        })
                    }),
                    native_scanout.as_ref().map_or(0, |native| native.submissions),
                    native_scanout.as_ref().map_or(0, |native| native.callback_accepted),
                )
                .into());
            }
            return Err("persistent live session input pixels were not presented within the post-flush proof window".into());
        }
        if matches!(seat_state, sophia_backend_live::LiveSeatState::Suspended
            | sophia_backend_live::LiveSeatState::AcquirePending)
            && session_quiescence.is_none()
        {
            if logout_requested {
                application_launches.cut_logout_wait();
                begin_session_quiescence!("logout_complete");
            } else {
                std::thread::sleep(Duration::from_millis(5));
                continue;
            }
        }
    #[cfg(feature = "experimental-shell-capture")]
    if let Some(native) = native_scanout.as_mut() {
        // Capture withdrawal/close progresses even when no component frame runs.
        let _ = native.service_shell_capture_lifecycle();
    }
    #[cfg(feature = "experimental-shell-capture")]
    if let (Some(components), Some(native)) = (shell_components.as_mut(), native_scanout.as_mut()) {
        // Install only on reserved demand, then drain old receipts even when
        // runtime/frame service is paused. Admission still cannot create demand.
        components.service_capture_maintenance(native, &owner_notifier);
        // Maintenance runs even without a new frame or during topology changes.
        // Busy/error keeps the eviction obligation and both budgets. The component
        // owner's maintenance deadline schedules a bounded retry, not permission.
        let _ = components.retire_captured_imports(native);
    }
    include!("lifecycle/native_service.rs");
        if let Some(runtime) = runtime.as_mut() {
            present_observer.drain_pending_feedback_with_layout(
                runtime,
                &mut present_feedback,
                &mut layout,
                |layout, runtime, outcome| outcome.layout_comparison.as_deref().and_then(|evidence| window_allocation::LiveWindowAllocationView {
                    publisher: &window_allocation_publisher,
                    native: native_scanout.as_ref(),
                    layout,
                    outputs: &outputs,
                    topology_generation: output_topology_owner.publication_generation,
                }.comparison(runtime.committed_surfaces(), evidence)),
            )?;
            visual_progress.observe_committed(runtime.committed_surfaces());
        }
        if let Some(native) = native_scanout.as_ref() {
            visual_progress.observe_native(native);
        }
        let mut input_routing_mode = physical_input_routing_mode(
            primary_child_exited,
            focus.focused_surface(seat),
            input_surface,
            wm_session.as_ref().is_some_and(|wm| wm.shortcuts.is_some()),
        );
        if config.expect_physical_text.is_some() && physical_input_ready_at.is_none() {
            input_routing_mode = PhysicalInputRoutingMode::CursorOnly;
        }
        if focus.focused_surface(seat) != applied_client_focus {
            input_routing_mode = routing_mode_while_focus_moves(input_routing_mode);
        }
        if output_topology_owner.input_quarantined() {
            input_routing_mode = PhysicalInputRoutingMode::ShortcutsOnly;
        } else if let Some(record) = output_topology_owner.take_dropped_inputs() {
            crate::session_println!("{record}");
        }
        if runtime_deadline_key_drain.is_draining() || session_quiescence.is_some() {
            input_routing_mode = PhysicalInputRoutingMode::Suppressed;
        }
        // Leaving keyboard matching ends the open chords cancelled now, on the
        // transition itself, before input or the chord timers run: no further
        // key or poller is needed for it.
        if let Some(wm) = wm_session.as_mut() {
            // A locked seat matches no WM chord: its keys belong to the lock.
            wm.observe_keyboard_matching(
                !session_lock.holds_input()
                    && (native_scanout.is_some() || !output_topology_owner.input_quarantined())
                    && !matches!(
                        input_routing_mode,
                        PhysicalInputRoutingMode::CursorOnly | PhysicalInputRoutingMode::Suppressed
                    ),
            );
        }
        let explicit_controls = drain_explicit_pointer_grab_controls(
            explicit_pointer_grabs,
            &mut application_route_leases,
            &mut explicit_grab_queue,
            &layout,
            &mut pending_lease_input,
            route_lease_release_sender,
            chrome_captures.capture(seat).is_some() || descriptor_captures.capture(seat).is_some() || reference_capture.active() || launcher_capture.active() || pointer_focus_handoff.target().is_some(),
            &focus,
            seat,
            u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
        )?;
        if explicit_controls.prepared + explicit_controls.activated + explicit_controls.released
            + explicit_controls.aborted + explicit_controls.rejected + explicit_controls.cancelled != 0 {
            crate::session_println!(
                "sophia_live_explicit_pointer_grab schema=1 prepared={} activated={} released={} aborted={} rejected={} deferred={} cancelled={}",
                explicit_controls.prepared,
                explicit_controls.activated,
                explicit_controls.released,
                explicit_controls.aborted,
                explicit_controls.rejected,
                explicit_controls.deferred,
                explicit_controls.cancelled,
            );
        }
        reconcile_lease_presentation(
            &mut application_route_leases, &layout.client_routes, route_lease_release_sender,
            &mut pending_lease_input, seat,
            pointer.output_index().and_then(|index| outputs.get(index)).map(|output| output.id),
            runtime.as_ref().map_or(&[][..], |runtime| runtime.input_projections()),
            u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
        )?;
        // Every pass, whether or not physical input runs: an XTEST session
        // is often `--no-input`, and its pointer is hit-tested against this.
        if let Some(runtime) = runtime.as_ref() {
            xtest_scene.publish(&output_bounds, runtime.input_projections());
        }
        let input_phase_started = Instant::now();
        // No release is seen in such a pass, and no step would be taken.
        if input_routing_mode == PhysicalInputRoutingMode::Suppressed || physical_input.is_none() {
            scripting.held_command.stop();
        }
        #[cfg(feature = "remote-login")]
        if (input_routing_mode == PhysicalInputRoutingMode::Suppressed || physical_input.is_none())
            && let Some(remote) = &mut scripting.remote
        {
            remote.stop();
        }
        input_sender.keep_keys(layout.lock_focus.keeps_keys());
        let input_requested_exit = input_routing_mode != PhysicalInputRoutingMode::Suppressed
            && drain_physical_input!(
                input_routing_mode,
                &mut routed_input_coalescer,
                primary_frame_pacer.repaint_due(Instant::now()),
                &mut routed_input_motion_held_since,
                primary_frame_interval
            );
        metrics.max_input_phase = metrics.max_input_phase.max(input_phase_started.elapsed());
        service_session_lock!();
        // Chords owe the WM whatever physical input is doing: Held falls due by
        // the clock, and seat resets, reloads and removals leave cancellations in
        // the router. Both join the same FIFO behind everything routed before,
        // and the queue is dispatched every turn, suppressed or not, so nothing
        // owed is stranded and an overdue deadline never spins the wait.
        {
            let chord_now = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
            let mut chord_report = PhysicalInputRouteReport::default();
            if let Some(wm) = wm_session.as_mut() {
                chord_report.policy_inputs.extend(
                    wm.service_shortcuts(chord_now)
                        .into_iter()
                        .map(PhysicalPolicyInput::from_shortcut),
                );
            }
            if !chord_report.policy_inputs.is_empty() || physical_policy_inputs.has_pending() {
                dispatch_physical_policy_inputs!(&chord_report);
            }
        }
        if input_requested_exit {
            break;
        }
        // `Queued` transfers ownership to the backend. Observe completion on
        // the following owner pass instead of claiming visible pixels merely
        // because the desired position entered the latest-wins cell.
        if !cursor_updates.dirty
            && cursor_updates.dirty_since.is_some()
            && native_scanout
                .as_ref()
                .is_some_and(|native| {
                    native.pending_atomic_cursor_count() == 0 && !native.composed_cursor_pending()
                })
        {
            pointer_pixel_change |= metrics.physical_pointer_routed > 0;
            if let Some(started) = cursor_updates.dirty_since.take() {
                metrics.cursor_max_motion_to_submit =
                    metrics.cursor_max_motion_to_submit.max(started.elapsed());
            }
            if !cursor_visible_reported {
                crate::session_println!(
                    "sophia_live_session_pointer schema=2 status=visible source={}",
                    if native_scanout.as_ref().is_some_and(|native| native.has_composed_pointer()) {
                        "composed_cursor"
                    } else {
                        "hardware_cursor"
                    }
                );
                cursor_visible_reported = true;
            }
            if config.expect_physical_pointer
                && physical_input_completion_reported
                && input_pixel_change
                && pointer_phase_started_at.is_none()
            {
                pointer_checksum = Some(0);
                pointer_phase_started_at = Some(Instant::now());
                crate::session_println!(
                    "sophia_live_session_pointer schema=1 status=visible source=physical position=center"
                );
                crate::session_println!(
                    "sophia_live_session_pointer schema=1 status=ready source=physical action=select"
                );
                std::io::stdout().flush()?;
            }
        }
        // Shake-to-find, before the move is submitted: the gesture is read from
        // the same positions the hardware cursor is about to be placed at, so
        // there is no second source of pointer truth to keep in step.
        //
        // The pointer is watched whatever input routing is doing. A client
        // that has grabbed the pointer has not taken the cursor -- the Engine
        // owns that -- and someone who cannot find it is exactly as lost
        // either way.
        if config.cursor_shake_resolution.is_some() && !cursor_service.shake_refused {
            let now_msec =
                u64::try_from(cursor_shake_epoch.elapsed().as_millis()).unwrap_or(u64::MAX);
            let at = pointer
                .position()
                .map(|position| (position.x as i32, position.y as i32));
            let action = match at {
                Some(at) if Some(at) != cursor_shake_seen => {
                    cursor_shake_seen = Some(at);
                    cursor_shake.observe_motion(true, at.0, at.1, now_msec)
                }
                _ => cursor_shake.tick(true, now_msec),
            };
            if let Some(action) = action {
                let resolution = match action {
                    sophia_engine::CursorShakeAction::Enlarge => config
                        .cursor_shake_resolution
                        .as_ref()
                        .unwrap_or(&config.cursor_resolution),
                    sophia_engine::CursorShakeAction::Restore => &config.cursor_resolution,
                };
                cursor_service.shake_enlarged =
                    matches!(action, sophia_engine::CursorShakeAction::Enlarge);
                crate::session_println!(
                    "sophia_live_cursor schema=1 status=shake action={action:?} size={}",
                    resolution.effective_nominal_size,
                );
            }
        }
        include!("application_cursor_phase.rs");
        // A locked head shows the cover and nothing else, the cursor
        // included; a hide that fails, mid-topology say, is tried again.
        if session_lock.holds_input() {
            if !session_lock_cursor_hidden
                && let (Some(native), Some(runtime)) = (native_scanout.as_mut(), runtime.as_ref())
            {
                session_lock_cursor_hidden = matches!(
                    native.hide_hardware_cursor(&runtime.logical_viewports()),
                    Ok(update) if update != ClassicHardwareCursorUpdate::Deferred
                );
            }
            cursor_updates.dirty = false;
        } else if session_lock_cursor_hidden {
            session_lock_cursor_hidden = false;
            cursor_updates.dirty = pointer.position().is_some();
        }
        if cursor_updates.dirty
            && let (Some(native_scanout), Some(runtime), Some(position)) =
                (native_scanout.as_mut(), runtime.as_ref(), pointer.position())
        {
            let logical_viewports = runtime.logical_viewports();
            match native_scanout
                .update_classic_hardware_cursor(position, &logical_viewports)
            {
                Ok(ClassicHardwareCursorUpdate::Visible) => {
                    pointer_pixel_change |= metrics.physical_pointer_routed > 0;
                    if let Some(started) = cursor_updates.dirty_since.take() {
                        metrics.cursor_max_motion_to_submit =
                            metrics.cursor_max_motion_to_submit.max(started.elapsed());
                    }
                    cursor_updates.dirty = false;
                    if !cursor_visible_reported {
                        crate::session_println!(
                            "sophia_live_session_pointer schema=2 status=visible source={}",
                            if native_scanout.has_composed_pointer() {
                                "composed_cursor"
                            } else {
                                "hardware_cursor"
                            }
                        );
                        cursor_visible_reported = true;
                    }
                    if config.expect_physical_pointer
                        && physical_input_completion_reported
                        && input_pixel_change
                        && pointer_phase_started_at.is_none()
                    {
                        pointer_checksum = Some(0);
                        pointer_phase_started_at = Some(Instant::now());
                        crate::session_println!(
                            "sophia_live_session_pointer schema=1 status=visible source=physical position=center"
                        );
                        crate::session_println!(
                            "sophia_live_session_pointer schema=1 status=ready source=physical action=select"
                        );
                        std::io::stdout().flush()?;
                    }
                }
                Ok(ClassicHardwareCursorUpdate::Hidden) => {
                    cursor_updates.dirty = false;
                }
                Ok(ClassicHardwareCursorUpdate::Queued) => {
                    // The backend owns progress from here. Leaving `dirty`
                    // set would resubmit the same position on every owner
                    // pass and defeat latest-wins coalescing.
                    cursor_updates.dirty = false;
                }
                Ok(ClassicHardwareCursorUpdate::Deferred) => {}
                Err(error) => {
                    crate::session_eprintln!(
                        "sophia_live_session_pointer schema=2 status=unavailable source=hardware_cursor error={error}"
                    );
                    return Err(format!(
                        "native session cannot provide an owned atomic cursor: {error}"
                    )
                    .into());
                }
            }
        }
        if let Some(candidate) = pointer_cursor_checksum
            && native_scanout.as_ref().is_none_or(|native| {
                native.heads.first().is_some_and(|head| {
                    head.presented_logical_checksum == candidate && head.nonzero_exports > 0
                })
            })
        {
            pointer_checksum = Some(candidate);
            pointer_cursor_checksum = None;
            pointer_phase_started_at = Some(Instant::now());
            crate::session_println!(
                "sophia_live_session_pointer schema=1 status=visible source=physical position=center"
            );
            crate::session_println!(
                "sophia_live_session_pointer schema=1 status=ready source=physical action=select"
            );
            std::io::stdout().flush()?;
        }

        if let Some(surface) = focus.focused_surface(seat) {
            let cpu_visual_detail = runtime.as_ref().and_then(|runtime| {
                runtime
                    .committed_surfaces()
                    .iter()
                    .any(|committed| committed.surface == surface)
                    .then(|| {
                        scene.surface_has_visual_detail(runtime.committed_surfaces(), surface)
                    })
            });
            let stable_gpu_pixels = startup_surface_presentations.nonzero_rgb_pixels(surface);
            let stable_gpu_detail = startup_surface_presentations.visual_detail(surface);
            let visual_detail =
                startup_surface_visual_detail(cpu_visual_detail, stable_gpu_pixels);
            if visual_detail {
                let _ = reduce_session_startup(
                    &mut startup_readiness,
                    SessionStartupEvent::VisualDetail(surface),
                );
            }
            if stable_gpu_detail {
                let _ = reduce_session_startup(
                    &mut startup_readiness,
                    SessionStartupEvent::StablePresented(surface),
                );
            }
            if input_content_surface != Some(surface) && visual_detail {
                input_content_surface = Some(surface);
                crate::session_println!(
                    "sophia_live_session_input_pipeline schema=2 status=content_ready source={}",
                    if stable_gpu_detail {
                        "stable_present_scanout"
                    } else {
                        "cpu_visual_detail"
                    }
                );
                std::io::stdout().flush()?;
            }
            if !startup_content_ready && visual_detail {
                startup_content_ready = true;
                crate::session_println!(
                    "sophia_live_session_startup schema=2 status=content_ready source={} nonzero_rgb_pixels={stable_gpu_pixels}",
                    if stable_gpu_detail {
                        "stable_present_scanout"
                    } else {
                        "cpu_visual_detail"
                    }
                );
                std::io::stdout().flush()?;
            }
        }
        let focused_surface = focus.focused_surface(seat);
        let focused_client_ready =
            focused_surface.is_some() && applied_client_focus == focused_surface;
        let missing_output_callback = native_scanout.as_ref().is_some_and(|native| {
            native
                .heads
                .iter()
                .any(|head| {
                    head.callback_accepted == 0 && head.initial_modeset_submission.is_none()
                })
        });
        if !startup_outputs_ready_reported
            && let Some(native) = native_scanout.as_ref()
            && startup_output_evidence(native, None)
                .is_some_and(|outputs| all_startup_outputs_presented(&outputs))
        {
            startup_outputs_ready_reported = true;
            for record in logical_synchronous_modeset_records(native.heads.iter().map(|head| {
                (head.output.id, head.initial_modeset_submission)
            })) {
                crate::session_println!("{record}");
            }
            let _ = reduce_session_startup(
                &mut startup_readiness,
                SessionStartupEvent::OutputsPresented,
            );
            let (ready_outputs, output_count) = logical_startup_output_progress(
                native.heads.iter().map(|head| {
                    (
                        head.output.id,
                        head.callback_accepted > 0 || head.initial_modeset_submission.is_some(),
                    )
                }),
            );
            crate::session_println!(
                "sophia_live_session_startup schema=2 status=output_baseline_ready outputs={}/{}",
                ready_outputs,
                output_count,
            );
            // The profile's topology is applied by the output-authority
            // transaction, not from here: it quiesces presentation, prepares a
            // framebuffer per head and retains a rollback, which is what a
            // modeset needs and what this point in startup cannot offer.
            //
            // A second apply used to be attempted here, judged against the
            // legacy CRTC framebuffer. Atomic commits leave that field unset,
            // so it declined every session with `reason=heads` -- harmless in
            // itself, but it read as "output configuration does nothing" for
            // long enough to be worth removing, and had the read ever
            // succeeded it would have modeset without quiescing first.
            crate::session_println!(
                "sophia_live_native_topology_apply schema=2 status=owned_by_output_authority"
            );
            std::io::stdout().flush()?;
        }
        // Pixel content is application-readiness evidence, not transport
        // liveness. A valid black Present may have more client work queued;
        // rebuilding its renderer here would invalidate retained snapshots.
        let recovery_reason =
            startup_native_recovery_reason(missing_output_callback, started.elapsed());
        if !native_presentation_admitted
            && !startup_native_recovery_attempted
            && let Some(recovery_reason) = recovery_reason
            && runtime.is_some()
            && native_scanout.is_some()
            && seat_controller.is_some()
        {
            include!("startup_native_recovery.rs");
        }
        let startup_frame_presented = native_scanout.as_ref().map_or(
            !output_topology_owner.input_quarantined(),
            |native| {
            let all_outputs_presented = startup_required_submissions
                .as_ref()
                .and_then(|required| startup_output_evidence(native, Some(required)))
                .is_some_and(|outputs| all_startup_outputs_presented(&outputs));
            let focused_mixed_presented = startup_readiness.surface.is_some_and(|surface| {
                startup_surface_presentations.stable_presented(surface)
            });
            let every_output_has_retired = startup_output_evidence(native, None)
                .is_some_and(|outputs| all_startup_outputs_presented(&outputs));
                (focused_mixed_presented && every_output_has_retired) || all_outputs_presented
            },
        );
        if !startup_ready_reported
            && startup_readiness.surface.is_some()
            && startup_readiness.client_focus_applied
            && startup_readiness.visual_detail
            && startup_frame_presented
        {
            if startup_frame_presented
                && let Some(surface) = startup_readiness.surface
            {
                let _ = reduce_session_startup(
                    &mut startup_readiness,
                    SessionStartupEvent::StablePresented(surface),
                );
            }
            if startup_outputs_ready_reported || native_scanout.is_none() {
                let _ = reduce_session_startup(
                    &mut startup_readiness,
                    SessionStartupEvent::OutputsPresented,
                );
            }
        }
        // The cursor proof, when the session asked for it. Moves the pointer
        // through `place`, the same entry physical input uses, so what it
        // exercises is the cursor path the product runs rather than a route
        // built for the proof.
        if let Some(native) = native_scanout.as_mut() {
            let flips = native.direct_scanout_totals().flips;
            let flipping_output = native.direct_scanout_output();
            match direct_cursor_proof.tick(flips, flipping_output) {
                crate::live_session::direct_cursor_proof::DirectCursorAction::Move {
                    output,
                    step,
                } => {
                    if let Some(runtime) = runtime.as_ref() {
                        let head = runtime
                            .logical_viewports()
                            .into_iter()
                            .find(|(candidate, _)| *candidate == output)
                            .map(|(_, logical)| logical)
                            .ok_or("the cursor proof's output has no logical viewport")?;
                        let position =
                            crate::live_session::direct_cursor_proof::cursor_position(head, step);
                        pointer.place(position, None);
                        cursor_updates.dirty_since.get_or_insert_with(Instant::now);
                        cursor_updates.dirty = true;
                        if step == 0 {
                            crate::session_println!(
                                "sophia_live_direct_scanout_cursor_proof schema=1 status=started output={} flips_before={flips}",
                                output.raw()
                            );
                        }
                    }
                }
                crate::live_session::direct_cursor_proof::DirectCursorAction::Finished {
                    moves,
                } => {
                    crate::session_println!(
                        "sophia_live_direct_scanout_cursor_proof schema=1 status=finished moves={moves} flips_after={flips}"
                    );
                }
                crate::live_session::direct_cursor_proof::DirectCursorAction::Idle => {}
            }
        }
        // The overlay proof, when the session asked for it. Placed on the tick
        // rather than in the input phase because nothing here is driven by
        // input: the shell would open this overlay from a shortcut, and this
        // session has no shell to press one in.
        if let Some(native) = native_scanout.as_mut() {
            let flips = native.direct_scanout_totals().flips;
            let flipping_output = native.direct_scanout_output();
            match direct_overlay_proof.tick(flips, flipping_output) {
                crate::live_session::direct_overlay_proof::DirectOverlayAction::Activate(
                    output,
                ) => {
                    let head = runtime
                        .as_ref()
                        .and_then(|runtime| {
                            runtime
                                .logical_viewports()
                                .into_iter()
                                .find(|(id, _)| *id == output)
                        })
                        .map(|(_, viewport)| viewport);
                    if let (Some(runtime), Some(head)) = (runtime.as_mut(), head) {
                        let overlay =
                            crate::live_session::direct_overlay_proof::overlay_projection(
                                output,
                                direct_overlay_generation,
                                head,
                            );
                        // The same entry the shell uses. A proof that drove a
                        // private path would prove nothing about the product.
                        match runtime.set_descriptor_overlay(
                            Some(overlay),
                            scene,
                            native_scanout.as_mut(),
                        ) {
                            Ok(_) => crate::session_println!(
                                "sophia_live_direct_scanout_overlay_proof schema=1 status=activated output={} flips_before={flips}",
                                output.raw(),
                            ),
                            Err(error) => {
                                return Err(format!(
                                    "direct-scanout overlay proof could not activate: {error}"
                                )
                                .into());
                            }
                        }
                    }
                }
                crate::live_session::direct_overlay_proof::DirectOverlayAction::Withdraw => {
                    if let Some(runtime) = runtime.as_mut() {
                        match runtime.set_descriptor_overlay(
                            None,
                            scene,
                            native_scanout.as_mut(),
                        ) {
                            Ok(_) => crate::session_println!(
                                "sophia_live_direct_scanout_overlay_proof schema=1 status=withdrawn output=0 flips_before={flips}",
                            ),
                            Err(error) => {
                                return Err(format!(
                                    "direct-scanout overlay proof could not withdraw: {error}"
                                )
                                .into());
                            }
                        }
                    }
                }
                crate::live_session::direct_overlay_proof::DirectOverlayAction::Idle => {}
            }
        }
        if startup_proof_requested && !startup_ready_reported && startup_readiness.ready {
            startup_ready_reported = true;
            startup_ready_msec.get_or_insert_with(|| started.elapsed().as_millis());
            let (presented_submissions, presented_checksum, refresh_millihz) = native_scanout
                .as_ref()
                .and_then(|native| native.heads.first())
                .map_or((0, None, 0), |head| {
                    (
                        head.presented_submissions,
                        presented_logical_checksum(head.presented_content),
                        head.refresh_millihz,
                    )
                });
            cpu_visual_progress.observe_ready(
                Instant::now(), presented_submissions, presented_checksum, refresh_millihz,
            );
            let logical_output_progress = native_scanout.as_ref().map(|native| {
                logical_startup_output_progress(native.heads.iter().map(|head| {
                    (
                        head.output.id,
                        head.callback_accepted > 0 || head.initial_modeset_submission.is_some(),
                    )
                }))
            });
            crate::session_println!(
                "sophia_live_session_startup schema=2 status=ready elapsed_msec={} surface=true visual_detail=true presented=true outputs_ready={}/{} recovery_attempts={}",
                started.elapsed().as_millis(),
                logical_output_progress.map_or(1, |progress| progress.0),
                logical_output_progress.map_or(1, |progress| progress.1),
                usize::from(startup_native_recovery_attempted),
            );
            std::io::stdout().flush()?;
        }
        // Rendering eligibility follows completed presentation, not whether
        // the user chose to open a focusable application. Explicit proofs
        // still require their exact surface before bypassing composition.
        let native_outputs_presented = native_scanout.as_ref().is_some_and(|native| {
            startup_output_evidence(native, None)
                .is_some_and(|outputs| all_startup_outputs_presented(&outputs))
        }) && !output_topology_owner.input_quarantined();
        if !native_presentation_admitted
            && native_outputs_presented
            && (!startup_proof_requested || startup_readiness.ready)
        {
            native_presentation_admitted = true;
            if let Some(native) = native_scanout.as_mut() {
                native.admit_direct_scanout();
                // The cursor moves atomically from here, if the session asked
                // and the card agreed. Chosen at readiness rather than at
                // setup because the probe runs when the cursor is first
                // prepared, which is after the first frames.
                //
                // Recorded either way, and with what was asked beside what was
                // taken. A session that opted out records the legacy path
                // rather than nothing, because an absent record cannot be told
                // apart from a session that never reached readiness; and a card
                // that refused the plane is a different run from an operator
                // who asked for the ioctl, which `path` alone cannot say.
                let requested = if config.atomic_cursor {
                    "atomic_plane"
                } else {
                    "legacy_ioctl"
                };
                let path = if config.atomic_cursor {
                    match native.use_atomic_cursor_plane() {
                        sophia_backend_live::HardwareCursorPath::AtomicPlane => "atomic_plane",
                        sophia_backend_live::HardwareCursorPath::LegacyIoctl => "legacy_ioctl",
                    }
                } else {
                    "legacy_ioctl"
                };
                crate::session_println!(
                    "sophia_live_cursor_path schema=2 status=selected requested={requested} path={path}"
                );
                for record in native.display_path_records() {
                    crate::session_println!("{record}");
                }
            }
        }
        include!("startup_watchdog.rs");

        if input_presented_latency.is_none()
            && input_pixel_change
            && let Some(started) = input_proof_started_at
            && native_scanout.as_ref().is_none_or(|native| {
                input_change_submission_baseline.is_some_and(|baseline| {
                    native
                        .heads
                        .first()
                        .is_some_and(|head| head.presented_submissions > baseline)
                })
            })
        {
            input_presented_latency = Some(started.elapsed());
        }
        if require_startup_focus
            && focus.focused_surface(seat).is_none()
            && focus_deadline_started_at
                .is_some_and(|started: Instant| started.elapsed() >= Duration::from_secs(5))
        {
            return Err(
                "live-session input focus was not ready within five seconds of the first presented frame"
                    .into(),
            );
        }
        let physical_sequence_complete = physical_text_proof
            .as_ref()
            .is_none_or(PhysicalTextProof::is_complete);
        let waiting_for_keyboard_sequence =
            physical_input_ready_at.is_some() && !physical_sequence_complete;
        let waiting_for_pointer_selection = crate::input_proof::pointer_selection_waiting(
            config.expect_physical_pointer,
            physical_sequence_complete,
            input_pixel_change,
            pointer_checksum.is_some(),
            metrics.physical_pointer_buttons_routed,
            pointer_pixel_change,
        );
        if waiting_for_keyboard_sequence {
            let ready_at = physical_input_ready_at.expect("checked above");
            if ready_at.elapsed()
                >= Duration::from_millis(config.physical_sequence_timeout_msec)
            {
                let proof = physical_text_proof.as_ref().expect("checked above");
                return Err(format!(
                    "persistent live session timed out waiting for exact physical input sequence: matched_events={} expected_events={} keyboard_routed={physical_keys_routed}",
                    proof.matched_events(),
                    proof.expected_events(),
                    physical_keys_routed = metrics.physical_keys_routed,
                )
                .into());
            }
        } else if waiting_for_pointer_selection {
            let started_at = pointer_phase_started_at.expect("set above");
            if started_at.elapsed()
                >= Duration::from_millis(config.physical_sequence_timeout_msec)
            {
                return Err(format!(
                    "persistent live session timed out waiting for a routed physical pointer button: pointer_observed={physical_pointer_events} pointer_routed={physical_pointer_routed} pointer_buttons={physical_pointer_buttons_routed} pointer_pixels={pointer_pixel_change}",
                    physical_pointer_events = metrics.physical_pointer_events,
                    physical_pointer_routed = metrics.physical_pointer_routed,
                    physical_pointer_buttons_routed =
                        metrics.physical_pointer_buttons_routed,
                )
                .into());
            }
        } else if input_delivery.wait_started_at.is_none()
            && (input_proof_started_at.is_none() || input_presented_latency.is_some())
        {
            if config
                .max_ticks
                .is_some_and(|max_ticks| metrics.session_ticks >= max_ticks)
            {
                begin_session_quiescence!("tick_limit");
            }
            // COUNT TICKS THE SESSION RAN, NOT TICKS IT SPENT LEAVING.
            // `begin_session_quiescence!` is idempotent and does not leave the
            // loop, so the drain that follows is made of ordinary idle turns.
            // Counting those makes `session_ticks` overshoot its own limit by
            // however long the drain happened to take -- 315 and 342 on two
            // runs of the same 300-tick scenario -- and the number stops being
            // the thing `--max-ticks` bounds. It reads 300 exactly here, as it
            // did on the last passing run, because the session stops counting
            // once it has decided to stop. Only reachable since the session
            // began surviving its own quiescence; before that it failed out of
            // the loop here and the counter stopped by accident.
            if session_quiescence.is_none() {
                metrics.session_ticks = metrics.session_ticks.saturating_add(1);
            }
        }

        
}
