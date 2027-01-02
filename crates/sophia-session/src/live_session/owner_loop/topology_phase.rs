{
    if let Some(wm) = wm_session.as_ref()
        && let Some(focused) = wm.reference_output()
        && let Some(public) = wm.public.as_ref()
        && pending_hardware_output_publication.is_none()
    {
        output_realization.observe_focus(focused, public.output_policy_capabilities.as_deref().unwrap_or(&public.output_capabilities));
    }
    // The initial owner has no hotplug publication to settle. Its ordinary
    // startup presentation barrier supplies the same evidence, before a later
    // rescan can use it as the committed fallback and focus preference.
    if native_presentation_admitted
        && pending_hardware_output_publication.is_none()
        && output_topology_owner.phase == LiveOutputTopologyPhase::Stable
        && active_output_topology_preparation.is_none()
        && wm_session.as_ref().is_none_or(|wm| !wm.output_candidate_active())
        && let Some(native) = native_scanout.as_ref()
    {
        let initial_binding = output_realization::OutputRealizationBinding {
                transition: 0,
                notice_sequence: 0,
                native_owner: native.retirement_owner_identity(),
        };
        if let Some(initial) = output_realization.pending(initial_binding, config.output_profile.current()) {
            let capabilities = native.output_capabilities()?;
            let snapshot = wm_session.as_ref().and_then(|wm| wm.published_output_snapshot())
                .map(Ok).unwrap_or_else(|| native.output_authority_snapshot(output_topology_owner.topology_epoch))?;
            let settings_match = initial.outputs.iter().filter(|state| state.enabled).all(|state| {
                capabilities.iter().find(|cap| cap.connector_key() == state.connector)
                    .and_then(|cap| cap.head())
                    .and_then(|head| native.heads.iter().find(|candidate| candidate.head == head))
                    .is_some_and(|head| head.transform == sophia_protocol::OutputTransform::Normal
                        && state.transform == sophia_config::DesktopOutputTransform::Normal
                        && head.vrr == match state.vrr {
                            sophia_config::DesktopOutputVrrMode::Disabled => sophia_protocol::OutputVrrPolicy::Disabled,
                            sophia_config::DesktopOutputVrrMode::Automatic => sophia_protocol::OutputVrrPolicy::Automatic,
                            sophia_config::DesktopOutputVrrMode::Always => sophia_protocol::OutputVrrPolicy::Always,
                        })
            });
            if settings_match && output_realization::matches_presented(initial, &capabilities, &outputs, &snapshot, initial_head_mapping)? {
                output_realization.commit(initial_binding, config.output_profile.current());
            } else {
                // One observation per owner: a refused startup candidate must
                // not turn every idle pass into another capability read.
                output_realization.abandon();
                tracing::warn!(target: "sophia_scanout_evidence", "sophia_live_output_resolution schema=1 phase=startup status=uncommitted reason=presented_settings_differ");
            }
        }
    }
    if let Some(devices) = client_render_devices.as_mut() {
        let now = Instant::now();
        if let Some(monitor) = output_topology_monitor.as_mut() {
            match monitor.poll_render_inventory_notice() {
                Ok(true) => {
                    if let Some(snapshot) = monitor.render_inventory_snapshot() {
                        devices.observe_inventory(snapshot, now)?;
                        let (generation, inventory) = devices.observed_inventory();
                        tracing::info!(generation, devices=inventory.len(), "render-device inventory changed");
                    }
                }
                Ok(false) => {}
                Err(error) => tracing::warn!(%error, "render inventory comparison deferred"),
            }
        }
        devices.poll(now, frontend_service_sender)?;
        // Loss revokes immediately. Replacement waits for frontend acknowledgement.
        if let Some(shell) = metadata_shell.as_mut() {
            shell.observe_gpu_device(devices.shell_gpu_device().ok())?;
        }
        if let Some(components) = shell_components.as_mut() {
            components.observe_gpu_device(devices.shell_gpu_device().ok())?;
        }
        if now >= render_inventory_service_at {
            render_inventory_service_at = now + Duration::from_millis(250);
            if let (Some(native), Some((generation, inventory))) =
                (native_scanout.as_mut(), devices.admitted_inventory())
            {
                if generation > native.image_import_inventory_generation() {
                    let files = inventory.iter().map(|device| device.file.try_clone())
                        .collect::<std::io::Result<Vec<_>>>();
                    match files.and_then(|files| native.request_image_import_inventory(generation, files)) {
                        Ok(()) => {}
                        Err(error) => tracing::warn!(generation, %error, "renderer device inventory handoff deferred"),
                    }
                }
                if let Err(error) = native.poll_image_import_inventory() {
                    tracing::warn!(%error, "renderer device inventory acknowledgement deferred");
                }
            }
        }
    }
    if let Some(runtime) = runtime.as_mut() {
        silent_monitors.hold_aside(runtime.silent_monitors());
        silent_monitors.occupied = runtime.silent_routes();
    }
    if native_scanout.is_none()
        && silent_monitors.reported()
        && runtime.is_some()
        && seat_state == sophia_backend_live::LiveSeatState::Active
        && session_quiescence.is_none()
        && active_output_topology_preparation.is_none()
    {
        schedule_output_topology_rebuild!("late_picture", false);
    }
    // Seen by the native service of the last turn. An owner replaced since then
    // has no such page flip.
    if let Some(stalled) = stalled_monitor.take()
        && let Some(native) = native_scanout.as_mut()
        && native.page_flip_stall() == Some(stalled)
        // During a monitor change the native service or the phase answers, and
        // a stall that outlives the change is seen again after it.
        && stalled_monitor_answer(
            active_output_topology_preparation.as_ref().map(|execution| execution.phase),
        ) == StalledMonitorAnswer::LeaveOut
    {
        if !silent_monitors.observe_stall(stalled, native) {
            return Err(stalled.into());
        }
        output_recovery = output_replacement::OutputRecovery::default();
        output_topology_owner.rebuild_owed = Some("silent_monitor");
    }
    // A screen without its own GPU that never took its first flip. As above, a
    // monitor change in progress is answered first.
    while stalled_monitor_answer(
        active_output_topology_preparation.as_ref().map(|execution| execution.phase),
    ) == StalledMonitorAnswer::LeaveOut
        && let Some(native) = native_scanout.as_mut()
        && let Some(refused) = native.borrowed_flip_refusal()
    {
        if !silent_monitors.observe_refused_flip(refused, native) {
            return Err(refused.into());
        }
        output_recovery = output_replacement::OutputRecovery::default();
        output_topology_owner.rebuild_owed = Some("refused_monitor");
    }
    if let Some(wm) = wm_session.as_mut() {
        wm.profile_report.silent_monitors(silent_monitors.since());
    }
    // A lid event shares the rescan and deferral path without inventing a
    // kernel sequence number. The most recent state also applies on seat return.
    if laptop_panel.changed() {
        output_topology_owner.lid_changed();
    }
    let polled_monitor_notice = output_topology_monitor
        .as_mut()
        .map(sophia_backend_live::LiveDrmTopologyMonitor::poll_notice)
        .transpose()?
        .flatten();
    if let Some(notice) = output_topology_owner.take_monitor_notice(
        polled_monitor_notice.map(|n| n.sequence), active_output_topology_preparation.is_some(),
    )? {
        // Revoke at observation, before the rescan's debounce or retirement.
        application_launches.revoke_captures();
        let advance_security_epoch = output_topology_owner.begin_rescan(notice)?;
        output_topology_retry_at = Some(output_replacement::runtime_output_notice_deadline(
            Instant::now(), output_topology_retry_at,
        ));
        // A new notice starts a new bounded rescan series.
        output_topology_retry_attempts = 0;
        output_topology_waiting_attempts = 0;
        output_recovery = output_replacement::OutputRecovery::default();
        silent_monitors.clear();
        if advance_security_epoch {
            let revoked_input_leases = advance_application_epoch!()?;
            revoke_floating_pointer_interaction!("output_topology");
            revoke_chrome_captures!("output_topology");
            keyboard_focus_handoff = KeyboardFocusHandoffState::default();
            deferred_physical_key_timings.clear();
            key_repeat.cancel_seat(seat);
            crate::session_println!(
                "sophia_live_input_epoch schema=1 reason=output_topology transition={} epoch={} revoked_leases={revoked_input_leases}",
                output_topology_owner.transition,
                application_route_leases.control_epoch(),
            );
        }
    }

    // Under a policy candidate the owner must not stop: its first frames are
    // what ends the candidate.
    if active_output_topology_preparation.is_none()
        && seat_state == sophia_backend_live::LiveSeatState::Active
        && session_quiescence.is_none()
        && let Some(reason) = output_topology_owner.rebuild_owed
        && native_scanout.as_mut().is_none_or(|native| native.stop_for_replacement())
    {
        output_topology_owner.rebuild_owed = None;
        schedule_output_topology_rebuild!(@same_budget reason, false);
    }

    // Only a hotplug quarantine is this path's to consume. Arming the retry on
    // a policy quarantine is what let a rescan tear down the scanout a
    // candidate was mid-apply on, and release the quarantine it was holding.
    let hotplug_quarantined = output_topology_owner.phase
        == LiveOutputTopologyPhase::Quarantined(LiveOutputTopologyQuarantine::Hotplug);
    let probe_allowed = seat_state == sophia_backend_live::LiveSeatState::Active
        && session_quiescence.is_none();
    if !probe_allowed {
        // An expired deadline must neither open an off-seat device nor keep
        // owner_held_work spinning. Seat enable schedules a fresh series.
        output_topology_retry_at = None;
        // A seat release and the end of the session drain it themselves.
        if let Some(native) = native_scanout.as_mut() {
            native.stay();
        }
    }
    let retry_due = output_topology_retry_at.is_some_and(|deadline| Instant::now() >= deadline);
    let rebuild_requested = retry_due
        && output_recovery != output_replacement::OutputRecovery::Exhausted
        && hotplug_quarantined
        && probe_allowed
        && runtime.is_some();
    // The old owner is asked once per turn whether it has left. Its retry stays
    // due meanwhile. A failed look goes on to the forced detach below.
    let rebuild_requested = rebuild_requested
        && match (runtime.as_mut(), native_scanout.as_mut()) {
            (Some(runtime), Some(native)) => runtime
                .leave_native_scanout(native)
                .inspect_err(|error| tracing::warn!(%error, "native owner failed while it stopped"))
                .map_or(true, |leave| leave == sophia_backend_live::LiveNativeLeave::Left),
            _ => true,
        };
    // A deferred notice starts a new series. Hardware refusals eventually stop
    // retrying. A genuinely unavailable output instead keeps a slow probe so
    // a runtime-suspended GPU can discover a return without an HPD event.
    let deferred_notice =
        !hotplug_quarantined && output_topology_owner.take_deferred_hotplug_notice();
    if deferred_notice {
        output_topology_retry_attempts = 0;
        output_topology_waiting_attempts = 0;
        output_recovery = output_replacement::OutputRecovery::default();
        silent_monitors.clear();
    }
    if (hotplug_quarantined || deferred_notice)
        && probe_allowed
        && output_recovery != output_replacement::OutputRecovery::Exhausted
        && output_topology_retry_at.is_none()
        && let Some(delay) = output_replacement::runtime_output_retry_delay(output_topology_retry_attempts)
    {
        output_topology_retry_at = Some(Instant::now() + delay);
    }
    if rebuild_requested {
        // A dispatched authority effect owns Policy quarantine, which cannot
        // enter this branch; its monitor notice waits for rollback/settlement.
        debug_assert!(active_output_topology_preparation.is_none());
        output_topology_retry_at = None;
        output_topology_owner.rebuild_owed = None;
        if let Some(wm) = wm_session.as_mut() {
            wm.abandon_unstarted_output_topology_for_rebuild()?;
        }
        output_realization.abandon();
        pending_hardware_output_publication = None;
        hardware_output_publication_presented = false;
        pause_metadata_shell_presentation!("topology_rebuild");
        let mut retirement_mode = RetirementMode::Abandoned;
        if let (Some(runtime), Some(native)) = (runtime.as_mut(), native_scanout.as_mut()) {
            match runtime.suspend_native_scanout_with_feedback(
                native,
                &outputs,
                // It has left. This is one more look after a failed one.
                Duration::from_millis(5),
                metadata_shell::component_session::ShellComponentSession::before_detach(shell_components.as_mut()),
            ) {
                Ok(report) => {
                    retirement_mode = RetirementMode::from_suspend(report.outcome);
                        native_evidence.observe_settlement(report.outcome.drained(), report.abandoned_scanouts);
                    *suspended_renderer_images = Some(capture_renderer_image_handoff(
                        runtime,
                        native,
                    )?);
                    tracing::info!(
                        "sophia_live_output_topology schema=1 status=quiesced transition={} outcome={} abandoned_scanouts={}",
                        output_topology_owner.transition,
                        report.outcome.reduced_name(),
                        report.abandoned_scanouts,
                    );
                }
                Err(error) => {
                    native_evidence.observe_settlement(false, 0);
                    let report = runtime.suspend_revoked_native_scanout(&outputs)?;
                    native_evidence.observe_settlement(report.outcome.drained(), report.abandoned_scanouts);
                    let discarded = runtime.discard_retained_renderer_images();
                    *suspended_renderer_images = None;
                    tracing::warn!(
                        "sophia_live_output_topology schema=1 status=forced_detach transition={} error={error} abandoned_scanouts={} discarded_images={discarded}",
                        output_topology_owner.transition,
                        report.abandoned_scanouts,
                    );
                }
            }
        }
        // A fresh DRM file can lose the right to modeset while the kernel
        // still holds the old one. Let the active seat share its admitted
        // card file through this probe only. Never carry a revoked owner.
        let reprobe_cards = match (retirement_mode, native_scanout.as_ref()) {
            (RetirementMode::Drained, Some(native)) => Some(native.hold_seat_cards_for_reprobe()),
            _ => None,
        };
        close_native_owner!("topology_rebuild", retirement_mode);

        if !native_recovery_allowed!() { continue; }
        native_owner_retirement::finish_before_replacement(runtime.as_ref(), native_retirement)
            .map_err(|held| silent_monitors.ends_rebuild(held))?;
        // Policy resolves against admitted probes only; the suspended images
        // and the hotplug quarantine stay as they are until a replacement is
        // constructed, and waiting or a refusal is unavailability, never a
        // session failure.
        // The owner that just retired may have left a monitor behind.
        if let Some(runtime) = runtime.as_mut() {
            silent_monitors.owner_left(runtime.silent_monitors());
            silent_monitors.occupied = runtime.silent_routes();
        }
        let replacement_head_mapping = output_replacement::profile_head_mapping(config.output_profile.current());
        let replacement = match seat_controller.as_ref() {
            Some(controller) => output_replacement::resolve_runtime_output_replacement(
                controller,
                config.output_profile.current(),
                output_realization.committed(),
                replacement_head_mapping,
                &config.cursor_resolution.asset,
                output_recovery,
                &silent_monitors,
                &mut laptop_panel,
                &native_retirement.outputs,
            ),
            None => output_replacement::RuntimeOutputReplacement::Refused(
                output_replacement::RuntimeOutputRefusal::new("seat", &std::io::Error::other(
                    "DRM topology rescan lost its seat controller")),
            ),
        };
        drop(reprobe_cards);
        match replacement {
            output_replacement::RuntimeOutputReplacement::Waiting
            | output_replacement::RuntimeOutputReplacement::Refused(_) => {
                // An adaptive login goes on and waits for one, as without a cable.
                if startup_topology_recovery_pending
                    && config.output_profile.current().availability == sophia_config::DesktopOutputAvailability::Strict
                    && matches!(replacement, output_replacement::RuntimeOutputReplacement::Waiting)
                    && let Some(error) = silent_monitors.ends_login("no other monitor is left")
                {
                    return Err(error);
                }
                let _ = output_topology_owner.observe_rebuild(Vec::new(), Vec::new())?;
                let available = match &replacement {
                    output_replacement::RuntimeOutputReplacement::Refused(error) => error.observed_availability(),
                    _ => Some(false),
                };
                output_replacement::runtime_output_observe_availability(
                    available,
                    &mut output_topology_waiting_for_output,
                    &mut output_topology_retry_attempts,
                );
                let (stage, code, errno, validation) = match &replacement {
                    output_replacement::RuntimeOutputReplacement::Refused(error) =>
                        (error.stage, error.code, error.errno, error.validation),
                    _ => ("availability", "none", 0, "not_attempted"),
                };
                let waiting_identity = (available != Some(true)).then_some((stage, code, errno, validation));
                // A changed identity is reported without restarting cadence:
                // alternating success/error probes must still settle at 5 s.
                let identity_changed = output_topology_waiting_identity != waiting_identity;
                output_topology_waiting_identity = waiting_identity;
                let (attempt, retry, report) = output_replacement::runtime_output_retry_after_observation(
                    available, &mut output_recovery, config.output_profile.current(),
                    &mut output_topology_retry_attempts, &mut output_topology_waiting_attempts,
                );
                output_topology_retry_at = retry.map(|delay| Instant::now() + delay);
                output_recovery.record_exhausted_after("runtime", output_topology_retry_attempts);
                if report || identity_changed {
                    let retry_msec = retry.map_or("none".to_owned(), |delay| delay.as_millis().to_string());
                    let status = if matches!(replacement, output_replacement::RuntimeOutputReplacement::Waiting) { "waiting" } else { "refused" };
                    tracing::info!(target: "sophia_scanout_evidence",
                        "sophia_live_output_resolution schema=1 phase=runtime status={status} reason=unavailable generation={} transition={} notice={} attempt={} stage={stage} failure_code={code} errno={errno} validation={validation}",
                        config.output_profile.current().generation.raw(), output_topology_owner.transition,
                        output_topology_owner.notice_sequence, attempt.saturating_add(1));
                    match replacement {
                        output_replacement::RuntimeOutputReplacement::Refused(error) => tracing::warn!(
                            "sophia_live_output_topology schema=1 status=unavailable transition={} attempt={} retry_msec={retry_msec} error={error}",
                            output_topology_owner.transition,
                            attempt.saturating_add(1),
                        ),
                        _ => tracing::info!(
                            "sophia_live_output_topology schema=1 status=waiting transition={} attempt={} retry_msec={retry_msec}",
                            output_topology_owner.transition,
                            attempt.saturating_add(1),
                        ),
                    }
                }
            }
            output_replacement::RuntimeOutputReplacement::Active(replacement, realization, policy_layout) => {
                output_replacement::runtime_output_observe_availability(
                    Some(true), &mut output_topology_waiting_for_output, &mut output_topology_retry_attempts,
                );
                output_topology_waiting_attempts = 0;
                output_topology_waiting_identity = None;
                *native_scanout = Some(*replacement);
                cursor_service.reconfigured(); // built with the configured cursor
                native_retirement.admit(native_scanout.as_ref().expect("just adopted"))?;
                // Open the adopted owner's evidence before resume: a refused
                // resume closes it through close_native_owner!. This names the
                // adopted owner, not a presentation; readiness follows resume.
                let epoch = native_evidence.open("topology_rebuild");
                native_evidence.record_owner_heads(
                    epoch,
                    native_scanout.as_ref().expect("just adopted").output_capabilities(),
                );
                let replacement = native_scanout.as_mut().expect("just adopted");
                let replacement_outputs = replacement.outputs();
                let replacement_capabilities = policy_layout.capabilities.clone();
                let realization_changed = output_realization.committed().is_none_or(|before| {
                    before.outputs != realization.outputs || before.policy_keys != realization.policy_keys
                });
                let binding = output_realization::OutputRealizationBinding {
                    transition: output_topology_owner.transition,
                    notice_sequence: output_topology_owner.notice_sequence,
                    native_owner: replacement.retirement_owner_identity(),
                };
                // Staged for the realization owner before anything downstream
                // publishes; the owner decides commit and abandonment.
                output_realization.stage(
                    binding,
                    *realization,
                )?;
                // Keep the old published topology until resume succeeds. A
                // partially applied replacement still belongs to quarantine.
                let mut replacement_owner = output_topology_owner.clone();
                let mut replacement_authority = replacement.output_authority_snapshot(
                    replacement_owner.topology_epoch,
                )?;
                policy_layout.apply_authority_geometry(&mut replacement_authority)?;
                let mut replacement_publication = output_realization::PendingOutputPublication {
                    binding,
                    snapshot: replacement_authority,
                    capabilities: replacement_capabilities,
                    already_published: false,
                };
                let published = wm_session.as_ref().and_then(|wm| wm.published_outputs());
                let rebuild = replacement_owner.observe_publication_rebuild(
                    replacement_outputs.clone(), replacement.head_fingerprint(), realization_changed,
                    &mut replacement_publication, published,
                )?;
                let topology_changed = rebuild == LiveOutputTopologyRebuild::TopologyChanged;
                let replacement_primary = replacement_outputs.iter()
                    .find(|output| output.id == policy_layout.primary).copied()
                    .ok_or("replacement lost its resolved primary output")?;
                if scene.reconfigure_output_descriptors(&replacement_outputs)? {
                    let committed = runtime
                        .as_ref()
                        .map(|runtime| runtime.committed_surfaces().to_vec())
                        .unwrap_or_default();
                    scene.compose(&committed, None, pointer.position())?;
                }
                // Before the first picture of a login nothing waits for the loop.
                if !startup_topology_recovery_pending { replacement.limit_rebuild_pictures(); }
                let attempt = try_resume_native_scanout_from_scene_at(
                    runtime.as_mut().ok_or("DRM topology rescan lost the visual runtime")?,
                    replacement,
                    &replacement_outputs,
                    scene,
                    suspended_renderer_images,
                    &policy_layout.bounds,
                )?;
                let restored = match attempt {
                    ResumeAttempt::Resumed(restored) => restored,
                    ResumeAttempt::Abandoned { error, mode } => {
                        output_realization.abandon();
                        let silent = startup_topology_recovery_pending
                            && silent_monitors.observe(error.as_ref(), native_scanout.as_ref())
                            || silent_monitors.observe_refused_picture(
                                error.as_ref(), config.output_profile.current(), native_scanout.as_ref(),
                            );
                        close_native_owner!("replacement_refused", mode);
                        if let Err(held) = native_owner_retirement::finish_before_replacement(runtime.as_ref(), native_retirement) {
                            return Err(silent.then(|| silent_monitors.ends_login(&held.to_string())).flatten().unwrap_or(held));
                        }
                        if scene.reconfigure_output_descriptors(&outputs)? {
                            let committed = runtime.as_ref().expect("retained runtime").committed_surfaces().to_vec();
                            scene.compose(&committed, None, pointer.position())?;
                        }
                        output_topology_retry_at = if silent {
                            Some(Instant::now())
                        } else {
                            output_replacement::runtime_output_retry_after_failure(
                                &mut output_recovery, config.output_profile.current(), &mut output_topology_retry_attempts,
                            ).map(|delay| Instant::now() + delay)
                        };
                        output_recovery.record_exhausted_after("runtime", output_topology_retry_attempts);
                        let refusal = output_replacement::RuntimeOutputRefusal::new("resume", error.as_ref());
                        tracing::warn!(target: "sophia_scanout_evidence",
                            "sophia_live_output_resolution schema=1 phase=runtime status=refused reason=hardware transition={} notice={} owner={} stage=resume failure_code={} errno={} attempt={}",
                            binding.transition, binding.notice_sequence, binding.native_owner,
                            refusal.code, refusal.errno, output_topology_retry_attempts);
                        tracing::warn!(%error, "replacement resume refused; retained handoff kept");
                        continue;
                    }
                };
                output_topology_retry_attempts = 0;
                let runtime = runtime.as_mut().expect("retained runtime");
                output_topology_owner = replacement_owner;
                physical_output_topology_replaced |= topology_changed;
                output_startup_activation::record_ready_heads(&replacement_publication.capabilities)?;

                if topology_changed {
                    let snapshot = policy_layout.frontend_snapshot(
                        &replacement_outputs,
                        output_topology_owner.publication_generation,
                    )?;
                    let (ack_sender, ack_receiver) = sync_channel(1);
                    frontend_service_sender.update_output_topology(snapshot, ack_sender)?;
                    match ack_receiver.recv_timeout(Duration::from_secs(1))? {
                        sophia_protocol::AuthorityOutputUpdateOutcome::Applied { .. } => {}
                        outcome => {
                            return Err(format!(
                                "X frontend rejected owner topology publication: {outcome:?}"
                            )
                            .into());
                        }
                    }
                }

                outputs = replacement_outputs;
                output = replacement_primary;
                output_bounds.clone_from(&policy_layout.bounds);
                pointer.set_output_bounds(
                    output_bounds.iter()
                        .map(|(_, bounds)| *bounds)
                        .collect(),
                );
                cursor_updates.dirty = pointer.position().is_some();
                cursor_updates.dirty_since = cursor_updates.dirty.then(Instant::now);

                let mut policy_required = false;
                if let Some(wm) = wm_session.as_mut()
                {
                    let admission = wm.update_output_work_areas_for_realization(&layout, &outputs, &policy_layout)?;
                    // A full queue keeps the update owed. Later passes retry it,
                    // and input stays quarantined until the WM answers it or
                    // its time is over.
                    policy_required = admission != LiveWmRequestAdmission::Duplicate
                        || wm.has_current_relayout_request(&layout);
                    output_topology_policy_commit_baseline =
                        LiveOutputTopologyOwner::policy_answer_baseline(
                            policy_required,
                            output_topology_policy_commit_baseline,
                            wm.topology_policy_commit_serial(),
                        );
                }
                let presentation_baseline = replacement.retirements;
                output_topology_owner
                    .mark_published(presentation_baseline, policy_required)?;
                if !policy_required {
                    // A blocking initial modeset retires no flip. Request an
                    // observation frame even when the WM has no changed scene,
                    // so this replacement can cross the publication barrier.
                    schedule_topology_repaint(scene, &mut primary_frame_pacer, Instant::now());
                }
                // The replacement's first frame is a blocking modeset, which
                // retires no page flip. With no policy commit to force another,
                // a still screen would hold input quarantined until some client
                // repaints, so wait the same bounded time a policy commit does.
                topology_presentation_deadline = (output_topology_owner.phase
                    == LiveOutputTopologyPhase::AwaitingPresentation)
                    .then(|| Instant::now() + OUTPUT_TOPOLOGY_PRESENTATION_TIMEOUT);
                pending_hardware_output_publication = Some(replacement_publication);
                // A replacement snapshot owes its own presentation before it
                // may be published, so it does not inherit the previous one's.
                hardware_output_publication_presented = false;
                if !startup_ready_reported {
                    startup_required_submissions = startup_readiness.surface.and_then(|surface| {
                        let geometry = runtime
                            .committed_surfaces()
                            .iter()
                            .find(|committed| committed.surface == surface)?
                            .geometry;
                        let bounds = &policy_layout.bounds;
                        Some(
                            replacement
                                .heads
                                .iter()
                                .map(|head| {
                                    let intersects = bounds
                                        .iter()
                                        .find(|(output, _)| *output == head.output.id)
                                        .is_some_and(|(_, bounds)| {
                                            rects_intersect(geometry, *bounds)
                                        });
                                    (
                                        head.head,
                                        StartupHeadRequirement {
                                            submission: startup_submission_requirement(
                                                head.submissions,
                                                head.presented_submissions,
                                                intersects,
                                            ),
                                            content_frame: newest_head_composition_frame(
                                                [
                                                    head.pending_content,
                                                    head.rendering_content,
                                                    head.submitted_content,
                                                    head.presented_content,
                                                ]
                                                .map(|content| {
                                                    content
                                                        .map(|content| content.frame().raw())
                                                }),
                                            ),
                                        },
                                    )
                                })
                                .collect(),
                        )
                    });
                }
                native_presentation_admitted = false;
                tracing::info!(
                    "sophia_live_output_topology schema=1 status=published transition={} topology_epoch={} generation={} outputs={} changed={} restored_images={} policy_required={} input=quarantined",
                    output_topology_owner.transition,
                    output_topology_owner.topology_epoch,
                    output_topology_owner.publication_generation,
                    outputs.len(),
                    topology_changed,
                    restored,
                    policy_required,
                );
            }
        }
    }

    if let Some(end) = output_topology_owner.policy_wait_end(
        wm_session.as_ref().map_or(0, LiveWmSession::topology_policy_commit_serial),
        output_topology_policy_commit_baseline,
        wm_session.as_ref().is_some_and(|wm| !wm.degraded),
        &mut topology_presentation_deadline,
        Instant::now(),
    ) {
        if end == LivePolicyWaitEnd::Silent && let Some(wm) = wm_session.as_mut() {
            wm.go_on_without_an_answer();
        }
        let presentation_baseline = native_scanout
            .as_ref()
            .map_or(0, |native| native.retirements);
        output_topology_owner.mark_policy_committed(presentation_baseline)?;
        if runtime.is_some() && native_scanout.is_some() {
            schedule_topology_repaint(scene, &mut primary_frame_pacer, Instant::now());
            tracing::info!(
                "sophia_live_output_topology schema=2 status=repaint_scheduled transition={} presentation_baseline={presentation_baseline} reason={}",
                output_topology_owner.transition,
                end.reason(),
            );
        }
        topology_presentation_deadline =
            Some(Instant::now() + OUTPUT_TOPOLOGY_PRESENTATION_TIMEOUT);
        tracing::info!(
            "sophia_live_output_topology schema=1 status=policy_settled transition={} presentation_baseline={presentation_baseline} reason={}",
            output_topology_owner.transition,
            end.reason(),
        );
    }
    if let Some(retirements) = native_scanout.as_ref().map(|native| native.retirements)
        && output_topology_owner.observe_presentation(retirements)
    {
        // Arm rather than publish. A snapshot must not reach policy before the
        // topology it describes has presented, but it must also not reach a
        // live candidate, and those two conditions do not become true in the
        // same pass. `observe_presentation` reports the edge exactly once, so
        // publishing from here is the only chance the snapshot ever gets.
        hardware_output_publication_presented = true;
        if startup_topology_recovery_pending {
            let _ = reduce_session_startup(
                &mut startup_readiness,
                SessionStartupEvent::NativeRecovered,
            );
            startup_topology_recovery_pending = false;
        }
        topology_presentation_deadline = None;
        tracing::info!(
            "sophia_live_output_topology schema=1 status=settled transition={} retirements={retirements} input=enabled",
            output_topology_owner.transition,
        );
    }
    // A relayout that moves nothing produces no damage and so no flip, which is
    // indistinguishable from a slow client. In that case the displayed layout is
    // already the committed one, so continuing to wait protects nothing and
    // holds input at shortcuts-only indefinitely. Say what was missing and
    // restore input.
    if let Some(deadline) = topology_presentation_deadline
        && Instant::now() >= deadline
    {
        topology_presentation_deadline = None;
        let retirements = native_scanout
            .as_ref()
            .map_or(0, |native| native.retirements);
        if output_topology_owner.release_presentation_wait() {
            if startup_topology_recovery_pending {
                // Invalidate the retired owner's readiness even if no new
                // flip arrived. This does not mark the replacement ready.
                let _ = reduce_session_startup(&mut startup_readiness, SessionStartupEvent::NativeRecovered);
                startup_topology_recovery_pending = false;
            }
            tracing::warn!(
                "sophia_live_output_topology schema=2 status=presentation_timed_out transition={} retirements={retirements} presentation_baseline={} timeout_msec={} input=enabled",
                output_topology_owner.transition,
                output_topology_owner.presentation_baseline,
                OUTPUT_TOPOLOGY_PRESENTATION_TIMEOUT.as_millis(),
            );
        }
    }
    // Retried every pass, because the candidate that blocks publication clears
    // on its own schedule. One slot is enough: a newer hardware snapshot
    // supersedes an older unpublished one rather than queueing behind it.
    if hardware_output_publication_presented
        && wm_session.as_ref().is_none_or(|wm| !wm.output_candidate_active())
        && let Some(publication) = pending_hardware_output_publication.take()
    {
        hardware_output_publication_presented = false;
        let current_owner = native_scanout.as_ref().map(|native| native.retirement_owner_identity());
        let binding = publication.binding;
        let profile = config.output_profile.current();
        let current_binding = binding.transition == output_topology_owner.transition
            && binding.notice_sequence == output_topology_owner.notice_sequence
            && Some(binding.native_owner) == current_owner;
        let current_profile = output_realization.pending(binding, profile).is_some();
        let current_epoch = wm_session.as_ref().and_then(|wm| wm.output_authority_topology_epoch());
        let stale_epoch = publication.has_stale_epoch(current_epoch);
        if !current_binding || stale_epoch {
            tracing::info!(target: "sophia_scanout_evidence",
                "sophia_live_output_resolution schema=1 phase=runtime status=uncommitted reason=stale transition={} notice={} owner={}",
                binding.transition, binding.notice_sequence, binding.native_owner);
            tracing::warn!(
                "sophia_live_output_authority schema=2 status=hardware_snapshot_dropped snapshot_epoch={} current_epoch={} reason=stale_replacement",
                publication.snapshot.topology_epoch,
                current_epoch.unwrap_or(0),
            );
        } else {
            if !publication.already_published && let Some(wm) = wm_session.as_mut() {
                let _ = wm.publish_output_authority_snapshot(publication.snapshot, publication.capabilities)?;
            }
            if current_profile {
                if !output_realization.commit(binding, profile) {
                    return Err("presented output realization lost its publication binding".into());
                }
            } else {
                // This owner really presented, so publish its hardware facts.
                // A newer desired profile needs a fresh resolution; it cannot
                // rewrite the generation of the realization just presented.
                output_realization.abandon();
                tracing::info!(target: "sophia_scanout_evidence",
                    "sophia_live_output_resolution schema=1 phase=runtime status=uncommitted reason=profile_changed generation={} transition={} notice={} owner={}",
                    profile.generation.raw(), binding.transition, binding.notice_sequence, binding.native_owner);
                schedule_output_topology_rebuild!("profile_changed_during_rebuild", false);
            }
        }
    }
}
