{
macro_rules! schedule_output_topology_rebuild {
    ($reason:literal, $security_epoch_already_advanced:expr) => {{
        output_recovery = output_replacement::OutputRecovery::default();
        silent_monitors.clear();
        schedule_output_topology_rebuild!(@same_budget $reason, $security_epoch_already_advanced);
    }};
    (@same_budget $reason:expr, $security_epoch_already_advanced:expr) => {{
        let notice_sequence = output_topology_owner.next_notice_sequence()?;
        let advance_security_epoch =
            output_topology_owner.begin_rescan(notice_sequence)?;
        if advance_security_epoch && !$security_epoch_already_advanced {
            let revoked_input_leases = advance_application_epoch!()?;
            revoke_floating_pointer_interaction!("output_topology");
            revoke_chrome_captures!("output_topology");
            keyboard_focus_handoff = KeyboardFocusHandoffState::default();
            key_repeat.cancel_seat(seat);
            crate::session_println!(
                "sophia_live_input_epoch schema=1 reason=output_topology transition={} epoch={} revoked_leases={revoked_input_leases}",
                output_topology_owner.transition,
                application_route_leases.control_epoch(),
            );
        }
        output_topology_retry_at = Some(Instant::now());
        output_topology_retry_attempts = 0;
        output_topology_waiting_attempts = 0;
        tracing::warn!(
            "sophia_live_output_topology schema=1 status=deferred transition={} source={} security_epoch_already_advanced={}",
            output_topology_owner.transition,
            $reason,
            $security_epoch_already_advanced,
        );
    }};
}

if let Some(error) = initial_native_activation_failure.take() {
    if let Some(wm) = wm_session.as_mut() {
        wm.abandon_unstarted_output_topology_for_rebuild()?;
    }
    let native = native_scanout.as_mut().ok_or("startup recovery lost its failed owner")?;
    let silent = silent_monitors.observe(error.as_ref(), Some(&*native))
        || silent_monitors.observe_refused_picture(
            error.as_ref(), config.output_profile.current(), Some(&*native),
        );
    let report = runtime.as_mut().ok_or("startup recovery lost its runtime")?
        .abandon_native_resume(native, &outputs, Duration::from_secs(2))?;
    close_native_owner!("startup_apply_refused", RetirementMode::from_resume_abandonment(report));
    if let Err(held) = native_owner_retirement::finish_before_replacement(runtime.as_ref(), native_retirement) {
        // A renderer that never ends cannot be left behind yet.
        return Err(silent.then(|| silent_monitors.ends_login(&held.to_string())).flatten().unwrap_or(held));
    }
    schedule_output_topology_rebuild!(@same_budget "startup_apply_refused", false);
    // The other monitors keep their settings; reducing them is for a refusal
    // that names no monitor.
    if !silent && !output_recovery.refused(config.output_profile.current()) {
        output_topology_retry_at = None;
    }
    output_recovery.record_exhausted("startup", config.output_profile.current());
    output_realization.abandon();
    startup_topology_recovery_pending = true;
    let _ = reduce_session_startup(&mut startup_readiness, SessionStartupEvent::NativeRecovered);
    tracing::warn!(target: "sophia_scanout_evidence", "sophia_live_output_resolution schema=1 phase=startup status=refused reason=hardware failure_code={}", crate::diagnostics::failure_code(error.as_ref()));
    tracing::warn!(%error, "initial native activation refused; session retained for recovery");
}

let mut native_frame_service_preempted_previous_cycle = false;
let mut native_frame_control_priority_cycles = 0_u8;
let mut last_native_frame_service = Instant::now();
// The cadence follows the desktop primary, not whichever head enumerated
// first. Before the session publishes an output authority there is no primary
// to follow, so this opens on the lowest enabled head and the recompute at the
// top of every pass corrects it once the publication lands.
let primary_refresh_millihz = native_scanout
    .as_ref()
    .and_then(|native| {
        native.cadence_head(
            wm_session
                .as_ref()
                .and_then(LiveWmSession::published_primary_output),
        )
    })
    .map_or(60_000, |head| head.refresh_millihz)
    .max(1);
let mut primary_frame_interval = Duration::from_micros(
    (1_000_000_000_u64 / u64::from(primary_refresh_millihz)).max(1),
);
let mut primary_frame_pacer = sophia_engine::PrimaryFramePacer::new(primary_frame_interval);
// Motion is buffered here rather than inside the drain, so a pass that does
// not end on a frame boundary carries its latest motion into the next one.
let mut routed_input_coalescer = sophia_engine::RoutedInputCoalescer::new();
// When the motion it holds was first buffered. A session that composes from
// client submissions asks the pacer for almost no repaints, so the release has
// to be able to happen on the clock rather than only on a paced frame.
let mut routed_input_motion_held_since: Option<Instant> = None;
// Samples the gauges the completion record reports once, so a verifier can ask
// whether they grew rather than only whether they drained.
let mut resource_sampler = LiveResourceSampler::new(started, config.normal_session && crate::diagnostics::recording());
let mut next_surface_sample = started + Duration::from_secs(1);
let mut surface_samples = 0_u32;
// Handed to producers the owner replaces while it runs.
let owner_notifier = owner_wake.notifier();
let session_loop_result = (|| -> Result<(), Box<dyn std::error::Error>> {
    // Gate 4 C3b: the capture opens on the first pass (spec 03 2.3).
    #[cfg(all(
        feature = "experimental-combined-frame-job",
        feature = "experimental-native-frame-transaction",
        feature = "native-session",
        feature = "diagnostic-combined-witness"
    ))]
    let mut witness_capture_open = false;
    let mut next_quiet_card = None;
    let mut stalled_monitor = None;
    'session: loop {
        // A wait can excuse at most the first native service through the next pass.
        let previous_quiet_card = next_quiet_card.take();
        // Before any producer is inspected, so a ring that lands during this
        // pass stays readable and ends the pass's wait at once. Idle waits
        // are bounded by authority_wait_timeout (at most 25 ms).
        owner_wake.begin_pass()?;
        // Gate 4 C3b: the iteration is the wake's existing pass count, read
        // after its saturating increment; saturated is exhausted.
        #[cfg(all(
            feature = "experimental-combined-frame-job",
            feature = "experimental-native-frame-transaction",
            feature = "native-session",
            feature = "diagnostic-combined-witness"
        ))]
        let witness_iteration = crate::shell_component_connections::combined_row::witness::iteration(owner_wake.statistics().passes);
        #[cfg(all(
            feature = "experimental-combined-frame-job",
            feature = "experimental-native-frame-transaction",
            feature = "native-session",
            feature = "diagnostic-combined-witness"
        ))]
        if !witness_capture_open {
            witness_capture_open = true;
            crate::shell_component_connections::combined_row::witness::capture_begin(witness_iteration);
        }
        // Runs before seat paths that can continue early, including while
        // ordinary frame service is quarantined. A removed native owner must
        // settle old clock bindings even if there are no more DRM events.
        present_clocks.service(
            &present_clock_router, native_scanout.as_mut(),
            |admissions| present_clock::select_outputs(
                runtime.as_ref(), &layout, wm_session.as_ref(), admissions,
            ),
            Instant::now(),
        )?;
        // Flush the preceding turn before any early-continue path.
        if let Some(wm) = wm_session.as_mut() {
            wm.service_inspection(logout_requested || session_quiescence.is_some());
            if wm.public.as_ref().is_some_and(|p| p.inspection.is_some()) {
                let native_available = runtime.as_ref().zip(native_scanout.as_ref())
                    .is_some_and(|(runtime, native)| runtime.shell_content_presentation_available(native));
                let active = seat_state == sophia_backend_live::LiveSeatState::Active;
                let stable = output_topology_owner.phase == LiveOutputTopologyPhase::Stable
                    && !output_topology_owner.presentation_pending;
                let availability = if !active || logout_requested || session_quiescence.is_some()
                    || (native_scanout.is_none() && stable) {
                    sophia_protocol::inspection::OutputAvailability::Unavailable
                } else if output_topology_waiting_for_output && native_scanout.is_none() {
                    sophia_protocol::inspection::OutputAvailability::Waiting
                } else if native_available && stable {
                    sophia_protocol::inspection::OutputAvailability::Available
                } else {
                    sophia_protocol::inspection::OutputAvailability::Recovering
                };
                let stage = match output_topology_owner.phase {
                    LiveOutputTopologyPhase::Stable => "stable",
                    LiveOutputTopologyPhase::Quarantined(_) => "quarantined",
                    LiveOutputTopologyPhase::Rebuilt => "rebuilt",
                    LiveOutputTopologyPhase::Published => "published",
                    LiveOutputTopologyPhase::AwaitingPresentation => "awaiting_presentation",
                };
                let (failure_stage, failure_code, failure_errno, _) =
                    output_topology_waiting_identity.unwrap_or(("none", "none", 0, "none"));
                wm.publish_output_status(sophia_protocol::inspection::OutputStatus {
                    availability,
                    topology_generation: output_topology_owner.publication_generation,
                    owner_generation: native_scanout.as_ref().map_or(0, |n| n.retirement_owner_identity()),
                    owner_retirements: native_scanout.as_ref().map_or(0, |n| n.retirements as u64),
                    recovery_stage: stage,
                    retry_at_session_msec: output_topology_retry_at.map(|at|
                        u64::try_from(at.saturating_duration_since(started).as_millis()).unwrap_or(u64::MAX)),
                    failure_stage, failure_code, failure_errno,
                });
            }
            if wm.public.as_ref().is_none_or(|public| public.inspection.is_none()) {
                config.inspection_socket = None;
            }
        }
        application_launches.refresh_inspection(wm_session.as_ref());
        developer_launches.service(config, &mut ApplicationLaunchTurn {
            applications: application_launches, authentication: authenticated_launches,
            wake: owner_wake.notifier(),
        }, secondary_children, logout_requested || session_quiescence.is_some());
        if let Some(prompts) = scripting.passphrase.as_mut() {
            let refused = logout_requested || session_quiescence.is_some() || session_lock.holds_input();
            prompts.turn(config, &mut ApplicationLaunchTurn {
                applications: application_launches, authentication: authenticated_launches,
                wake: owner_wake.notifier(),
            }, secondary_children, refused);
        }
        if let Some(agent) = scripting.agent.as_mut()
            && !logout_requested && session_quiescence.is_none() && !session_lock.holds_input()
        {
            agent.launch_turn(config, xauthority, &mut ApplicationLaunchTurn {
                applications: application_launches, authentication: authenticated_launches,
                wake: owner_wake.notifier(),
            }, secondary_children);
        }
        *failure_phase = crate::diagnostics::SessionFailurePhase::OwnerLoop;
        if let Some(refresh_millihz) = native_scanout
            .as_ref()
            .and_then(|native| {
                native.cadence_head(
                    wm_session
                        .as_ref()
                        .and_then(LiveWmSession::published_primary_output),
                )
            })
            .map(|head| head.refresh_millihz.max(1))
        {
            let interval = Duration::from_micros(
                (1_000_000_000_u64 / u64::from(refresh_millihz)).max(1),
            );
            if interval != primary_frame_interval {
                primary_frame_interval = interval;
                primary_frame_pacer.set_interval(Instant::now(), interval);
            }
        }
        // Before any phase runs, so a sample describes a settled loop rather
        // than a moment inside one. The gauge reads walk a map and read
        // /proc, which is why they happen on a cadence rather than per pass.
        let sample_now = Instant::now();
        // Opt-in startup diagnostics are bounded in both time and surface count.
        if config.verbose_diagnostics && surface_samples < 60 && sample_now >= next_surface_sample {
            surface_samples += 1;
            next_surface_sample = sample_now + Duration::from_secs(1);
            if let Some(runtime) = runtime.as_ref() {
                log_cpu_surface_sample(scene, runtime.committed_surfaces(), surface_samples);
            }
        }
        if resource_sampler.is_due(sample_now) {
            let (observations, observation_runtime_locks) = present_clock_router.observation_counts();
            let (completion_runtime_locks, completion_historical_samples) = present_clock_router.completion_observation_counts();
            let timing = present_clock_router.wire_timing_statistics()?;
            let owner_work = owner_wake.statistics();
            let observed = rustix::time::clock_gettime(rustix::time::ClockId::Monotonic);
            let observed_monotonic_usec = observed.tv_sec as u64 * 1_000_000
                + observed.tv_nsec as u64 / 1_000;
            crate::session_println!("sophia_present_clock_service schema=1 queries={} completions={} observations={} observation_runtime_locks={} completion_runtime_locks={} completion_historical_samples={} admission_errors={} admission_fake_retries={} admission_settled={} idle_signal_failures={} scrap_sample_fallbacks={} service_runtime_locks={} deadline_runtime_locks={} wire_prepared={} wire_published={} wire_owner_notifications={} wire_bound={} wire_hardware_bound={} unclocked_bound={} unclocked_notify_settled={} wire_executions={} wire_execution_wait_usec={} wire_execution_wait_max_usec={} owner_passes={} owner_waits={} owner_ring_ready={} owner_fd_ready={} owner_wait_deadlines={} owner_immediate_items={} native_ready={} native_ready_consumed={} native_ready_idle={} native_errors={} native_event_waits={} native_short_waits={} native_service_waits={} observed_monotonic_usec={} owner_tid={}",
                present_clocks.queries(), present_clock_router.completed_count(), observations, observation_runtime_locks, completion_runtime_locks, completion_historical_samples, timing.admission_errors, timing.admission_fake_retries, timing.admission_settled, timing.idle_signal_failures, timing.scrap_sample_fallbacks,
                timing.service_runtime_locks, timing.deadline_runtime_locks, timing.wire_prepared, timing.wire_published, timing.wire_owner_notifications, timing.wire_bound, timing.wire_hardware_bound, timing.unclocked_bound, timing.unclocked_notify_settled, timing.wire_executions, timing.wire_execution_wait_usec, timing.wire_execution_wait_max_usec, owner_work.passes, owner_work.waits, owner_work.ring_ready, owner_work.fd_ready, owner_work.wait_deadlines, owner_work.immediate_items, owner_work.native_ready, owner_work.native_ready_consumed, owner_work.native_ready_idle, owner_work.native_errors, owner_work.native_event_waits, owner_work.native_short_waits, owner_work.service_waits, observed_monotonic_usec, rustix::thread::gettid().as_raw_nonzero());
            let component_ready = shell_components.as_ref()
                .map(|components| components.fd_readiness()).unwrap_or_default();
            crate::session_println!(
                "sophia_owner_wait schema=1 owner_tid={} observed_monotonic_usec={}{}{}{} component_waits={} component_ready_any={} component_ready_wire={} component_ready_wire_wake={} component_ready_image_listener={} component_ready_image_socket={} component_ready_authentication={} component_ready_negotiation={} component_ready_image_worker={} component_ready_capture_completion={} component_turns_observed={} component_turns_blind={}",
                rustix::thread::gettid().as_raw_nonzero(), observed_monotonic_usec,
                owner_wake.wait_attribution(), owner_wake.wait_causes(), owner_wake.service_reasons(),
                component_ready.waits, component_ready.any, component_ready.wire, component_ready.wire_wake,
                component_ready.image_listener, component_ready.image_socket,
                component_ready.authentication, component_ready.negotiation,
                component_ready.image_worker, component_ready.capture_completion,
                component_ready.turns_observed, component_ready.turns_blind,
            );
            present_evidence.flush();
            x_frontend::presentation::flush_evidence();
            // Scheduling counters on the same cadence as the resource gauges.
            //
            // These also reach the completion record, but only there, and a
            // session that has not ended yet cannot say whether it is meeting
            // its own pacing. That made a live halving measurable from outside
            // the session and not attributable from within it. Running totals
            // rather than per-interval deltas, because two consecutive samples
            // give the rate and a delta would lose the history.
            // The pointer counts are routed events by kind, totals only: motion
            // is routed minus buttons minus axes. They are here and not on a
            // per-batch record so a fast wheel adds no record of its own.
            crate::session_println!(
                "sophia_live_cadence_sample schema=2 uptime_msec={} frame_interval_usec={} cadence_repaints={} cadence_deferred_batches={} merged_batches={} max_input_phase_msec={} pointer_routed_count={} pointer_button_count={} pointer_axis_count={}",
                u64::try_from(sample_now.duration_since(started).as_millis()).unwrap_or(u64::MAX),
                primary_frame_interval.as_micros(),
                metrics.cadence_repaints,
                metrics.cadence_deferred_batches,
                metrics.merged_batches,
                metrics.max_input_phase.as_millis(),
                metrics.physical_pointer_routed,
                metrics.physical_pointer_buttons_routed,
                metrics.physical_pointer_axes_routed,
            );
            if let Some(shell) = metadata_shell.as_ref() {
                shell.record_content_accounting();
            }
            if let Some(native) = native_scanout.as_ref() {
                for record in native.display_path_records() {
                    crate::session_println!("{record}");
                }
            }
            let native_resources = native_scanout.as_ref().map_or_else(
                sophia_backend_live::LivePersistentRenderMetrics::default,
                LiveProductionNativeScanout::persistent_render_metrics,
            );
            crate::session_println!(
                "sophia_live_render_work schema=1 timing_enabled={} cpu_scene_elapsed_nsec={} cpu_scene_cpu_nsec={} transfer_captures_count={} transfer_attempts_count={} transfer_failures_count={} uptime_msec={} cpu_raster_count={} cpu_raster_reuse_count={} capture_context_creations_count={} capture_context_reuses_count={} capture_surface_creations_count={} capture_failures_count={} composition_full_frames_count={} composition_partial_frames_count={} composition_repaint_pixels_count={} composition_target_pixels_count={} pipeline_creations_count={} snapshot_captures_count={} import_cache_imports_count={} import_cache_hits_count={} capture_setup_elapsed_nsec={} capture_copy_elapsed_nsec={} capture_cleanup_elapsed_nsec={} composition_elapsed_nsec={} capture_setup_cpu_nsec={} capture_copy_cpu_nsec={} capture_import_cpu_nsec={} capture_import_elapsed_nsec={} capture_pool_live_count={} capture_pool_live_bytes={} capture_pool_peak_bytes={} capture_pool_idle_count={} capture_pool_idle_bytes={} capture_managed_images={} capture_pending_fences={} capture_prepared_destinations={} snapshot_budget_count={} snapshot_budget_bytes={} snapshot_budget_peak_count={} snapshot_budget_peak_bytes={} capture_destination_allocations_count={} capture_destination_allocation_cpu_nsec={} capture_destination_allocation_elapsed_nsec={} composition_import_calls_count={} composition_import_cpu_nsec={} composition_import_elapsed_nsec={} capture_source_evictions_count={} capture_source_transient_imports_count={} capture_cleanup_cpu_nsec={} composition_cpu_nsec={} damage_full_no_table_count={} damage_full_disabled_count={} damage_full_unknown_age_count={} damage_full_no_history_count={} damage_full_beyond_history_count={} damage_full_damage_unavailable_count={} damage_full_plan_count={} damage_full_plan_unspecified_count={} damage_full_plan_capacity_count={} damage_full_plan_rect_limit_count={} damage_full_plan_coverage_count={} damage_stable_geometry_frames_count={} damage_stable_geometry_full_count={} damage_stable_geometry_partial_count={} damage_stable_geometry_repaint_pixels_count={} damage_stable_geometry_target_pixels_count={} observed_monotonic_usec={}",
                u8::from(scene.render_timing_enabled()),
                scene.cpu_scene_timing().0.as_nanos(),
                scene.cpu_scene_timing().1.as_nanos(),
                native_resources.transfer_captures,
                native_resources.transfer_attempts,
                native_resources.transfer_failures,
                sample_now.duration_since(started).as_millis(),
                scene.cpu_raster_count(),
                scene.cpu_raster_reuse_count(),
                native_resources.capture_context_creations,
                native_resources.capture_context_reuses,
                native_resources.capture_surface_creations,
                native_resources.capture_failures,
                native_resources.composition_full_frames,
                native_resources.composition_partial_frames,
                native_resources.composition_repaint_pixels,
                native_resources.composition_target_pixels,
                native_resources.pipeline_creations,
                native_resources.snapshot_captures,
                native_resources.import_cache_imports,
                native_resources.import_cache_hits,
                native_resources.capture_setup_elapsed.as_nanos(),
                native_resources.capture_copy_elapsed.as_nanos(),
                native_resources.capture_cleanup_elapsed.as_nanos(),
                native_resources.composition_elapsed.as_nanos(),
                native_resources.capture_setup_cpu.as_nanos(),
                native_resources.capture_copy_cpu.as_nanos(),
                native_resources.capture_import_cpu.as_nanos(),
                native_resources.capture_import_elapsed.as_nanos(),
                native_resources.capture_pool_live_count,
                native_resources.capture_pool_live_bytes,
                native_resources.capture_pool_peak_bytes,
                native_resources.capture_pool_idle_count,
                native_resources.capture_pool_idle_bytes,
                native_resources.capture_managed_images,
                native_resources.capture_pending_fences,
                native_resources.capture_prepared_destinations,
                native_resources.snapshot_budget_count,
                native_resources.snapshot_budget_bytes,
                native_resources.snapshot_budget_peak_count,
                native_resources.snapshot_budget_peak_bytes,
                native_resources.capture_destination_allocations,
                native_resources.capture_destination_allocation_cpu.as_nanos(),
                native_resources.capture_destination_allocation_elapsed.as_nanos(),
                native_resources.composition_import_calls,
                native_resources.composition_import_cpu.as_nanos(),
                native_resources.composition_import_elapsed.as_nanos(),
                native_resources.capture_source_evictions,
                native_resources.capture_source_transient_imports,
                native_resources.capture_cleanup_cpu.as_nanos(),
                native_resources.composition_cpu.as_nanos(),
                native_resources.composition_damage.full_no_table,
                native_resources.composition_damage.full_disabled,
                native_resources.composition_damage.full_unknown_age,
                native_resources.composition_damage.full_no_history,
                native_resources.composition_damage.full_beyond_history,
                native_resources.composition_damage.full_damage_unavailable,
                native_resources.composition_damage.full_plan,
                native_resources.composition_damage.full_plan_unspecified,
                native_resources.composition_damage.full_plan_capacity,
                native_resources.composition_damage.full_plan_rect_limit,
                native_resources.composition_damage.full_plan_coverage,
                native_resources.composition_damage.stable_geometry_frames,
                native_resources.composition_damage.stable_geometry_full,
                native_resources.composition_damage.stable_geometry_partial,
                native_resources.composition_damage.stable_geometry_repaint_pixels,
                native_resources.composition_damage.stable_geometry_target_pixels,
                observed_monotonic_usec,


            );
            // Once per existing sample, never per frame. Each cause is a
            // successful-render count and may overlap with the other causes.
            {
                use std::fmt::Write as _;
                let mut record = format!("sophia_live_damage_causes schema=1 observed_monotonic_usec={observed_monotonic_usec}");
                for cause in sophia_renderer_live::NativeDamageCause::ALL {
                    let _ = write!(record, " {}={} full_{}={}", cause.code(), native_resources.composition_damage.causes[cause as usize], cause.code(), native_resources.composition_damage.full_causes[cause as usize]);
                }
                crate::session_println!("{record}");
            }
            crate::session_println!(
                "sophia_present_damage schema=1 observed_monotonic_usec={} absent={} explicit_full_rect={} explicit_regions={} effective_empty={} source_pixels={} rect_pixels={} rects={}",
                observed_monotonic_usec, timing.damage.absent, timing.damage.explicit_full_rect,
                timing.damage.explicit_regions, timing.damage.effective_empty,
                timing.damage.source_pixels, timing.damage.rect_pixels, timing.damage.rects,
            );
            resource_sampler.record(
                sample_now,
                LiveResourceSample {
                    cpu_registry_buffers: scene.resident_buffer_count(),
                    cpu_registry_bytes: scene.resident_buffer_bytes(),
                    cpu_cow_splits: scene.cpu_cow_splits(),
                    frame_slots_leased: u32::try_from(native_resources.frame_slots_leased)
                        .unwrap_or(u32::MAX),
                    snapshot_live_entries: native_resources.snapshot_live_entries,
                    import_cache_live_entries: native_resources.import_cache_live_entries,
                },
            );
        }
        if let Some(broker) = metadata_broker.as_mut() {
            broker.poll()?;
            broker.drain_candidates(metadata_candidate_receiver)?;
        }
        let native_shell_available = runtime.as_ref().zip(native_scanout.as_ref()).is_some_and(
            |(runtime, native)| runtime.shell_content_presentation_available(native),
        );
        let shell_presentation_available = owner_loop_shell_presentation_available(
            seat_state == sophia_backend_live::LiveSeatState::Active,
            native_shell_available,
            active_output_topology_preparation
                .as_ref()
                .map(|execution| execution.phase),
            wm_session.as_ref().is_some_and(LiveWmSession::startup_output_topology_pending),
        );
        let component_presentation = component_service::ComponentPresentation::for_turn(
            shell_presentation_available,
            output_topology_owner.phase,
            session_lock.cover_epoch().is_some(),
            session_quiescence.is_some() || runtime_deadline_key_drain.is_draining(),
        );
        if let Some(wm) = wm_session.as_mut()
            && let Some(runtime) = runtime.as_mut()
        {
            let application_capture_active = client_keys.pending_len() != 0
                || application_route_leases.leases().next().is_some()
                || pointer_focus_handoff.target().is_some()
                || keyboard_focus_handoff.target().is_some();
            wm.service_presented_policy(runtime, scene, native_scanout.as_mut(), shell_presentation_available, application_capture_active)?;
        }
        // Reconcile against current topology as well as the last committed policy.
        // A stale publication cannot reopen a removed/replaced output.
        let contexts = wm_session.as_ref().and_then(|w| w.public.as_ref()).and_then(|p| {
            p.launch_origins.lock().ok().map(|origins| origins.output_contexts().iter().copied()
                .filter(|c| p.outputs.iter().any(|o| o.id == c.output)
                    && p.output_generations.get(&c.output) == Some(&c.output_generation)).collect::<smallvec::SmallVec<[_; 32]>>())
        }).unwrap_or_default();
        session_launches.set_output_launch_contexts(&contexts);
        if shell_components.is_some() && shell_presentation_available {
            component_catalog.visit_scan(config, session_launches, xauthority)?;
        }
        if shell_presentation_available {
            if let Some((runtime, native)) = runtime.as_ref().zip(native_scanout.as_ref()) {
                content_mapping_evidence.observe(native, runtime.input_projections());
            }
            if let Some(shell) = metadata_shell.as_mut() {
                let _ = shell.set_presentation_available(true, "native_available")?;
            }
        } else {
            pause_metadata_shell_presentation!("native_unavailable");
        }
        if let Some(shell) = metadata_shell.as_mut() {
            shell.observe_outputs(&outputs)?;
            let reference_was_active=shell.reference_busy();
            let mut revoke_shell_input = false;
            let shell_operational = match shell.poll_authenticated(authenticated_launches, owner_wake.notifier()) {
                Ok(LiveMetadataShellPoll::Healthy) => true,
                Ok(LiveMetadataShellPoll::Connected { .. } | LiveMetadataShellPoll::Reconnected { .. }) => {
                    revoke_shell_input = true;
                    true
                }
                Ok(LiveMetadataShellPoll::Unavailable) => {
                    revoke_shell_input = true;
                    false
                }
                Err(error) => {
                    crate::session_eprintln!(
                        "sophia_live_metadata_shell schema=1 status=transport_failed stage=poll reason={error}"
                    );
                    shell.recover_transport("poll_failure")?;
                    revoke_shell_input = true;
                    false
                }
            };
            settle_revoked_shell_content_claims!(shell, "transport_disconnect");
            if shell_operational {
            if let (Some(runtime),Some(broker))=(runtime.as_mut(),metadata_broker.as_ref()) {
                let service=(||->Result<(),Box<dyn std::error::Error>> {
                    if let Some((surface, shell_output, activation)) = shell.poll_activation(broker)?
                        && let Some(output) = outputs.iter().find(|o| o.id == shell_output).copied()
                    {
                        let activation_surfaces = live_shell_activation_surfaces(&layout.layers, &layout.presentation_roles);
                        if let Some(surface) = surface.filter(|s| activation_surfaces.contains(s))
                            && let Some(wm) = wm_session.as_mut()
                        {
                            let admitted = wm.enqueue_focus(surface, &layout, output)?;
                            crate::session_println!("sophia_live_metadata_shell schema=1 status=activation_admitted activation={activation} outcome={admitted:?} target=redacted");
                        }
                        let bounds = output_bounds.iter().find(|(id, _)| *id == shell_output)
                            .map(|(_, bounds)| *bounds).ok_or("shell output bounds missing")?;
                        let root = wm_root_bounds(&output_bounds).ok_or("shell root bounds missing")?;
                        shell.request_candidate(broker, output, bounds, root, &output_bounds, &activation_surfaces)?;
                    }
                    if let Some(overlay)=shell.poll_candidate(broker)?
                        && let Err(error)=runtime.set_descriptor_overlay(overlay,scene,native_scanout.as_mut()) {
                            shell.reject_pending()?;return Err(error);
                        }
                    Ok(())
                })();
                if let Err(error)=service {
                    crate::session_eprintln!("sophia_live_metadata_shell schema=1 status=transport_failed stage=candidate reason={error}");
                    shell.recover_transport("candidate_failure")?;revoke_shell_input=true;
                }
            }
            if let (Some(runtime), Some(broker)) = (runtime.as_mut(), metadata_broker.as_ref()) {
                let publication=wm_session.as_ref().and_then(LiveWmSession::indicator_publication);
                let active_output=wm_session.as_ref().and_then(LiveWmSession::active_output);
                if let Err(error)=shell.service_indicators(publication.as_ref(),active_output,&session_lock) {
                    crate::session_eprintln!("sophia_shell_indicators status=unavailable error={error}");
                    shell.recover_transport("indicator_failure")?;revoke_shell_input=true;
                }
                let presented_content = runtime
                    .input_projections()
                    .iter()
                    .flat_map(|projection| projection.content.iter().cloned())
                    .collect::<Vec<_>>();
                if let Err(error) = shell.service_content_actions(&presented_content) {
                    crate::session_eprintln!(
                        "sophia_live_shell_content schema=1 status=action_service_failed reason={error}"
                    );
                    shell.recover_transport("content_action_failure")?;
                    revoke_shell_input = true;
                }
                match shell.service_indicator_activation(&session_lock, |action, output| {
                    wm_session.as_mut().map_or(
                        Ok(LiveIndicatorAdmissionResult::unavailable()),
                        |wm| wm.enqueue_indicator_action(action, output),
                    )
                }) {
                    Ok(_) => {},
                    Err(metadata_shell::indicators::IndicatorServiceError::Completion(error)) => return Err(error),
                    Err(metadata_shell::indicators::IndicatorServiceError::Poll(error)) => {
                        crate::session_eprintln!("sophia_shell_indicators status=activation_failed error={error}");
                        shell.recover_transport("indicator_activation_failure")?;revoke_shell_input=true;
                    }
                }
                match shell.service_tabs(publication,broker,runtime,scene,native_scanout.as_mut()) {
                    Ok(focus)=>for(surface,output) in focus {
                        if let (Some(wm),Some(output))=(wm_session.as_mut(),outputs.iter().find(|o|o.id==output).copied()) {
                            wm.enqueue_tab_focus(surface,output.id)?;
                        }
                    },
                    Err(error)=>{crate::session_eprintln!("sophia_tabs status=unavailable error={error}");shell.recover_transport("tab_failure")?;revoke_shell_input=true;}
                }
            }
            if let Some(runtime)=runtime.as_mut() {
                if let Err(error)=shell.service_launcher(config,xauthority,session_launches,secondary_children,&mut launch_admission_started_at,
                    &mut ApplicationLaunchTurn { applications: application_launches, authentication: authenticated_launches, wake: owner_wake.notifier() },runtime,scene,native_scanout.as_mut()){
                    crate::session_eprintln!("sophia_launcher status=unavailable error={error}");
                    shell.cancel_launcher()?;
                    shell.recover_transport("launcher_failure")?;
                    runtime.set_descriptor_overlay(None,scene,native_scanout.as_mut())?;
                    revoke_shell_input=true;
                }
                shell.update_launcher_capture(&mut launcher_capture);
                if launcher_capture.active(){key_repeat.cancel_all();}
                let shortcuts=wm_session.as_ref().and_then(LiveWmSession::reference_shortcuts);
                let reference_output=wm_session.as_ref().and_then(LiveWmSession::reference_output).unwrap_or(output.id);
                if let Err(error)=shell.service_reference(shortcuts,reference_output,runtime,scene,native_scanout.as_mut()) {
                    crate::session_eprintln!("sophia_reference status=unavailable error={error}");
                    shell.recover_transport("reference_failure")?;
                    runtime.set_descriptor_overlay(None,scene,native_scanout.as_mut())?;
                    revoke_shell_input=true;
                }
                let reference_input=shell.reference_input();
                if reference_input.is_some() {
                    key_repeat.cancel_all();
                }
                reference_capture.present(reference_input);
            }
            if component_presentation != component_service::ComponentPresentation::Draining
                && let Some(runtime) = runtime.as_mut()
            {
                let root = wm_root_bounds(&output_bounds)
                    .ok_or("shell content output topology has no root bounds")?;
                if let Err(error) = shell.service_content(
                    runtime,
                    scene,
                    native_scanout.as_mut(),
                    &outputs,
                    &output_bounds,
                    root,
                ) {
                    crate::session_eprintln!(
                        "sophia_live_shell_content schema=2 status=transport_failed stage={} reason={error}",
                        shell.content_service_stage(),
                    );
                    shell.recover_transport("content_failure")?;
                    revoke_shell_input = true;
                }
            }
            if let Some(runtime) = runtime.as_ref() {
                match shell.observe_presentation(runtime) {
                    Ok(true) if shell.interaction_presented() => {
                        shell_proof_visible_presentations =
                            shell_proof_visible_presentations.saturating_add(1);
                        if !shell_proof_restart_triggered
                            && config.shell_proof_restart_after_visible
                                == Some(shell_proof_visible_presentations)
                        {
                            shell_proof_restart_triggered = true;
                            shell_proof_waiting_for_inert_click = true;
                            crate::session_println!(
                                "sophia_live_metadata_shell schema=1 status=proof_restart_triggered visible_presentation={} retained_pixels=true",
                                shell_proof_visible_presentations,
                            );
                            shell.recover_transport("proof_visible_restart")?;
                            revoke_shell_input = true;
                        }
                    }
                    Ok(_) => {}
                    Err(error) => {
                        crate::session_eprintln!(
                            "sophia_live_metadata_shell schema=1 status=transport_failed stage=presentation reason={error}"
                        );
                        shell.recover_transport("presentation_failure")?;
                        revoke_shell_input = true;
                    }
                }
                if let Err(error) = shell.observe_content_presentation(runtime) {
                    crate::session_eprintln!(
                        "sophia_live_shell_content schema=1 status=presentation_failed reason={error}"
                    );
                    shell.recover_transport("content_presentation_failure")?;
                    revoke_shell_input = true;
                }
            }
            }
            if revoke_shell_input {
                launcher_capture.present(None,0,&[],true);
                reference_capture.present(None);
                shell.revoke_interaction();
                descriptor_captures.cancel_all();
                content_captures.revoke_targets();
                if let Some(runtime) = runtime.as_mut() {
                    runtime.revoke_descriptor_overlay_interaction();
                    if reference_was_active {runtime.set_descriptor_overlay(None,scene,native_scanout.as_mut())?;}
                }
            }
            shell_work_area_bands = Some(shell.work_area_bands());
        }
        if let (Some(components), Some(runtime)) = (shell_components.as_mut(), runtime.as_mut()) {
            #[cfg(not(all(
                feature = "experimental-combined-frame-job",
                feature = "experimental-native-frame-transaction",
                feature = "native-session",
                feature = "diagnostic-combined-witness"
            )))]
            component_service::service_components(components, component_catalog, runtime, scene, native_scanout.as_mut(),
                &outputs, &output_bounds, wm_session, component_presentation, &session_lock, session_launches, secondary_children, config, xauthority, &mut launch_admission_started_at,
                authenticated_launches, owner_wake, application_launches,
                #[cfg(all(feature = "experimental-combined-frame-job", feature = "experimental-native-frame-transaction", feature = "native-session"))]
                pointer.position())?;
            // Gate 4 C3b: the same pass inside its witness records.
            #[cfg(all(
                feature = "experimental-combined-frame-job",
                feature = "experimental-native-frame-transaction",
                feature = "native-session",
                feature = "diagnostic-combined-witness"
            ))]
            component_service::service_components_witnessed(witness_iteration, components, component_catalog, runtime, scene, native_scanout.as_mut(),
                &outputs, &output_bounds, wm_session, component_presentation, &session_lock, session_launches, secondary_children, config, xauthority, &mut launch_admission_started_at,
                authenticated_launches, owner_wake, application_launches, pointer.position())?;
            if let Some(provider) = application_launches.portal_provider() {
                components.sync_portal_provider(provider, runtime);
            }
            components.write_work_area_bands(&mut shell_band_scratch);
            shell_work_area_bands = Some(std::mem::take(&mut shell_band_scratch));
        }
        // Native service below can consume the last readable flip after the
        // shell has checked for presentation and before the next owner wait.
        let shell_retirement_at_visit = runtime.as_ref().map(|r| r.shell_retirement_serial());
        // A skipped component pass must not carry a wait into a later pass.
        if let Some(components) = shell_components.as_ref() {
            components.discard_readiness();
        }
        if let Some(wm) = wm_session.as_mut() {
            let changed = if let Some(bands) = shell_work_area_bands.take() {
                let changed = wm.set_shell_reservation_bands(&bands);
                shell_band_scratch = bands;
                changed
            } else { false };
            if changed {
                crate::session_println!(
                    "sophia_live_metadata_shell schema=1 status=reservation_reduced bands={}",
                    wm.shell_reservation_band_count(),
                );
            }
            let owed = wm.work_area_refresh_refused;
            wm.refresh_shell_work_areas(changed, &layout, &outputs, &output_bounds, output)?;
            if owed {
                // Answers so far were for the outputs before the owed update.
                output_topology_policy_commit_baseline = wm.topology_policy_commit_serial();
            }
        }
        service_core_config_reload!();
        if let Some(files) = content_files.as_mut() { files.poll(); }
        service_session_controls!();
        // Deadlines and acknowledgments belong to the session, not to DRM.
        // Service them before any seat wait or renderer replacement can continue.
        InputDeliveryPhase {
                    sender: Some(input_sender),
            receiver: input_delivery_receiver,
            state: &mut input_delivery,
            client_key_release_barrier: &mut client_key_release_barrier,
            proof_started_at: &mut input_proof_started_at,
            post_input_deadline: &mut post_input_deadline,
        }.drain()?;
        if (post_input_deadline.is_none() || input_presented_latency.is_some())
            && deadline.is_some_and(|deadline| Instant::now() >= deadline)
        {
            if config.input_proof_requested() && injection_checksum.is_none() {
                return Err(
                    "persistent live session startup budget elapsed before a focused terminal frame was ready for input proof"
                        .into(),
                );
            }
            // The global runtime budget bounds startup. Once input has been
            // injected, its delivery and pixel/semantic stages own narrower
            // explicit deadlines. Ending here can strand already-routed keys
            // without giving the frontend a chance to acknowledge them.
            if global_runtime_deadline_ends_session(config.input_proof_requested()) {
                if output_peer_loss_proof.interrupt() {
                    tracing::error!("sophia_output_peer_loss_proof schema=1 status=failed reason=session_runtime_deadline restoration=unproven");
                }
                service_runtime_deadline_key_drain!();
            }
        }
        let native_shutdown_started = session_quiescence.is_some()
            || runtime_deadline_key_drain.is_draining();
        if !native_shutdown_started {
            *failure_phase = crate::diagnostics::SessionFailurePhase::Topology;
            include!("topology_phase.rs");
        }
        *failure_phase = crate::diagnostics::SessionFailurePhase::Lifecycle;
        include!("lifecycle.rs");
        // A pending VT switch must not park the owner which still holds the
        // final seat-device lease. This visit never performs KMS operations.
        let _ = native_retirement.poll()?;
        *failure_phase = crate::diagnostics::SessionFailurePhase::WindowManagement;
        include!("wm_phase.rs");
        // A provisional output set can still be rolled back. Only the
        // committed owner may choose new background pixels.
        if config.normal_session && !native_shutdown_started && !logout_requested
            && render_owners.seat_active
            && output_topology_owner.phase == LiveOutputTopologyPhase::Stable
            && pending_hardware_output_publication.is_none()
            && active_output_topology_preparation.is_none()
            && wm_session.as_ref().is_none_or(|wm| !wm.output_candidate_active())
            && let (Some(native), Some(visual)) = (native_scanout.as_ref(), runtime.as_mut())
        {
            backgrounds.service(config, &output_topology_owner, native, visual, owner_wake);
        }
        #[cfg(feature = "operator-trial")]
        if let (Some(host), Some(seat)) = (&mut scripting.operator_host, &mut scripting.operator) {
            host.launch_turn(seat, config, &mut ApplicationLaunchTurn {
                applications: application_launches, authentication: authenticated_launches,
                wake: owner_wake.notifier(),
            }, secondary_children, logout_requested || session_quiescence.is_some());
        }
        // Topology/seat changes in this pass invalidate sources before we
        // can sleep. The per-source deadline prevents a second query here.
        present_clocks.service(
            &present_clock_router, native_scanout.as_mut(),
            |admissions| present_clock::select_outputs(
                runtime.as_ref(), &layout, wm_session.as_ref(), admissions,
            ),
            Instant::now(),
        )?;
        *failure_phase = crate::diagnostics::SessionFailurePhase::Authority;
        if session_quiescence.is_some() {
            application_launches.close_windows();
        }
        // After every phase that decides about windows or ends a frame, and
        // before the wait, which this may give work.
        application_launches.service_windows(
            Rect { x: 0, y: 0, width: output.size.width, height: output.size.height },
            runtime.as_mut(),
            &mut layout,
            |layout, surface| {
                !session_lock.holds_input()
                    && native_scanout.as_ref()
                        .is_some_and(|native| native.output_topology_allows_frame_service())
                    // Admission itself waits for the first image.
                    && (!layout.layers.contains_key(&surface)
                        || wm_session.as_ref().is_none_or(|wm| {
                            wm.surface_visible_on_any_output(surface, &outputs).unwrap_or(false)
                        }))
            },
            &mut pending_authority_batches,
        );
        include!("authority.rs");
        *failure_phase = crate::diagnostics::SessionFailurePhase::InputProof;
        include!("input_proof.rs");
        *failure_phase = crate::diagnostics::SessionFailurePhase::Control;
        service_session_controls!();
        *failure_phase = crate::diagnostics::SessionFailurePhase::Quiescence;
        // Reduce primary retirement once after every independently scheduled
        // service phase. Branch-local latency sampling stays at the event
        // source, while CPU settlement observes one coherent owner-loop state.
        if let Some(native_scanout) = native_scanout.as_ref() {
            cpu_visual_progress.observe_native_scanout(native_scanout, Instant::now());
        }
        if let Some(quiescence) = session_quiescence.as_ref() {
            let now = Instant::now();
            let native_work_pending = match (runtime.as_ref(), native_scanout.as_ref()) {
                (Some(runtime), Some(native_scanout)) => native_frame_service_requires_owner_progress(
                    &runtime.native_output_service_request(native_scanout)?,
                ),
                _ => false,
            };
            let mut snapshot = SessionQuiescenceSnapshot {
                pending_authority_batches: pending_authority_batches
                    .len()
                    .saturating_add(usize::from(initial_authority_batch.is_some())),
                pending_coordinator_work: usize::from(pending_wm_update.is_some())
                    .saturating_add(usize::from(layout.pending.is_some()))
                    .saturating_add(wm_session.as_ref().map_or(
                        0,
                        LiveWmSession::draining_request_count,
                    ))
                    .saturating_add(usize::from(runtime.as_ref().is_some_and(
                        LiveProductionVisualRuntime::has_released_surface_content,
                    ))),
                // Control servicing can dispatch a final command or produce
                // more layout work; take the snapshot after both have run.
                pending_controls: session_controls.pending_len(),
                cpu_update_pending: !cpu_visual_progress.is_settled(),
                native_work_pending,
            };
            let outcome_ack_pending = account_shell_feedback(
                &mut snapshot, shell_retirement_at_visit, runtime.as_ref(),
                metadata_shell.as_ref(), shell_components.as_ref(), now < quiescence.deadline,
            );
            match quiescence.decision(now, snapshot) {
                SessionQuiescenceDecision::Pending => {}
                SessionQuiescenceDecision::Complete => {
                    crate::session_println!(
                        "sophia_live_session_quiescence schema=3 status=complete reason={} elapsed_msec={} authority_pending=0 coordinator_pending=0 pending_control_count=0 cpu_pending=0 native_pending=false pending_transaction=none pending_surface=none pending_handle=none pending_generation=none pending_target_checksum=none outcome_ack_pending={outcome_ack_pending}",
                        quiescence.reason,
                        quiescence.elapsed(now).as_millis(),
                    );
                    break 'session;
                }
                SessionQuiescenceDecision::TimedOut => {
                    // Quiescence normally remains pending for many owner turns.
                    // Materialize diagnostic strings only on its terminal
                    // failure path, not in the steady drain loop.
                    let pending_identity = cpu_visual_progress.pending_identity();
                    let oldest_authority_transaction = initial_authority_batch
                        .as_ref()
                        .or_else(|| pending_authority_batches.front())
                        .map_or_else(
                            || "none".to_owned(),
                            |batch| batch.transaction.raw().to_string(),
                        );
                    let pending_transaction = pending_identity.map_or_else(
                        || "none".to_owned(),
                        |identity| identity.transaction.raw().to_string(),
                    );
                    let pending_surface = pending_identity.map_or_else(
                        || "none".to_owned(),
                        |identity| identity.surface.index().to_string(),
                    );
                    let pending_handle = pending_identity.map_or_else(
                        || "none".to_owned(),
                        |identity| identity.handle.to_string(),
                    );
                    let pending_generation = pending_identity.map_or_else(
                        || "none".to_owned(),
                        |identity| identity.generation.to_string(),
                    );
                    let pending_target_checksum = cpu_visual_progress
                        .pending_target_checksum()
                        .map_or_else(
                            || "none".to_owned(),
                            |checksum| checksum.to_string(),
                        );
                    let cancellation = match frontend_service_sender
                        .send(AuthorityServiceCommand::StopAndDisconnect)
                    {
                        Ok(()) => "requested",
                        Err(_) => "frontend_already_stopped",
                    };
                    crate::session_println!(
                        "sophia_live_session_quiescence schema=3 status=timed_out reason={} elapsed_msec={} authority_pending={} cpu_pending={} native_pending={} cancellation={} pending_transaction={} pending_surface={} pending_handle={} pending_generation={} pending_target_checksum={} coordinator_pending={} authority_initial={} authority_queued={} oldest_authority_transaction={} pending_control_count={}",
                        quiescence.reason,
                        quiescence.elapsed(now).as_millis(),
                        snapshot.pending_authority_batches,
                        cpu_visual_progress.pending_updates(),
                        snapshot.native_work_pending,
                        cancellation,
                        pending_transaction,
                        pending_surface,
                        pending_handle,
                        pending_generation,
                        pending_target_checksum,
                        snapshot.pending_coordinator_work,
                        usize::from(initial_authority_batch.is_some()),
                        pending_authority_batches.len(),
                        oldest_authority_transaction,
                        snapshot.pending_controls,
                    );
                    return Err(format!(
                        "session quiescence timed out: reason={} frontend_drained={} authority_pending={} cpu_pending={} native_pending={} pending_transaction={} pending_surface={} pending_handle={} pending_generation={} pending_target_checksum={} coordinator_pending={} oldest_authority_transaction={} pending_control_count={}",
                        quiescence.reason,
                        quiescence.frontend_authority_drained,
                        snapshot.pending_authority_batches,
                        cpu_visual_progress.pending_updates(),
                        snapshot.native_work_pending,
                        pending_transaction,
                        pending_surface,
                        pending_handle,
                        pending_generation,
                        pending_target_checksum,
                        snapshot.pending_coordinator_work,
                        oldest_authority_transaction,
                        snapshot.pending_controls,
                    )
                    .into());
                }
            }
        }
    }
    Ok(())
})();
// Gate 4 C3b: the closing inventory and the capture's terminal record, after
// the loop's result is known and before the metadata shell's stopped record
// (spec 04 R2). Read-only over the rows.
#[cfg(all(
    feature = "experimental-combined-frame-job",
    feature = "experimental-native-frame-transaction",
    feature = "native-session",
    feature = "diagnostic-combined-witness"
))]
{
    let slots = match shell_components.as_ref() {
        Some(components) => Some(components.witness_inventory()),
        None => {
            crate::shell_component_connections::combined_row::witness::inventory_absent();
            None
        }
    };
    crate::shell_component_connections::combined_row::witness::capture_end(
        crate::shell_component_connections::combined_row::witness::iteration(owner_wake.statistics().passes),
        shell_components.as_ref().map(|components| components.witness_cpass()),
        session_loop_result.is_err(),
        slots,
    );
}
if let Err(error) = session_loop_result {
    present_evidence.flush();
    x_frontend::presentation::flush_evidence();
    let failure_code = crate::diagnostics::failure_code(error.as_ref());
    let original = error.to_string();
    terminal_runtime_error = Some((original.clone(), failure_code));
    if let Err(error) = stop_frontend_intake(
        frontend_service_sender,
        &mut terminal_client_intake_stopped,
    ) {
        terminal_client_cleanup_failures.push(format!("frontend intake stop failed: {error}"));
    }
    crate::session_println!(
        "sophia_live_session_runtime_fatal schema=1 status=detected source=owner_loop action=bounded_cleanup failure_code={failure_code} error={original:?}"
    );
}

if let Some(wm) = wm_session.as_mut() {
    wm.service_inspection(true);
}
include!("completion.rs")
}
