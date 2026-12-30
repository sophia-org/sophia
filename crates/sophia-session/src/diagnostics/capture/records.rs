/// The source is Sophia's own evidence callback, never a mixed child-output
/// pipe. Keep numeric measurements and a small vocabulary; reject payload fields.
pub fn reduced_record(line: &str) -> Option<String> {
    let mut fields = line.split_whitespace();
    let name = fields.next()?;
    if !name.starts_with("sophia_") || !name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
    {
        return None;
    }
    // Judged whole, ahead of the shared key filter, which would drop `detail`.
    if name == "sophia_native_stall" {
        return super::native_stall::reduce(fields);
    }
    if super::agent_access::record(name) {
        return Some(super::agent_access::reduce(name, fields));
    }
    if super::renderer_worker::record(name) {
        return super::renderer_worker::reduce(name, fields);
    }
    if super::output_resolution::record(name) {
        return super::output_resolution::reduce(name, fields);
    }
    if super::session_lock::record(name) {
        return super::session_lock::reduce(name, fields);
    }
    if super::renderer_handoff::record(name) {
        return super::renderer_handoff::reduce(name, fields);
    }
    #[cfg(feature = "experimental-panel-transfer")]
    if panel::family(name) {
        return panel::reduce(name, fields);
    }
    #[cfg(feature = "experimental-panel-loan")]
    if name == "sophia_panel_sheet" {
        return sheet::reduce(fields);
    }
    let mut result = name.to_owned();
    for field in fields {
        let Some((key, value)) = field.split_once('=') else {
            continue;
        };
        if !key.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_') {
            continue;
        }
        // The generic filter excludes free-form detail. Only the startup
        // producer's boolean and bounded counters belong to this proof.
        let startup = match (name, key) {
            ("sophia_live_desktop_profile", "sources") => Some(positive_count(value).is_some()),
            ("sophia_live_session_startup", "visual_detail") => Some(matches!(value, "true" | "false")),
            ("sophia_live_session_startup", "recovery_attempts") => Some(matches!(value, "0" | "1")),
            ("sophia_live_session_startup", "outputs_ready") => {
                Some(value.split_once('/').is_some_and(|(ready, total)| {
                    matches!((positive_count(ready), positive_count(total)),
                        (Some(ready), Some(total)) if ready <= total)
                }))
            }
            _ => None,
        };
        if let Some(valid) = startup {
            if valid {
                result.push(' ');
                result.push_str(field);
            }
            continue;
        }
        if name == "sophia_x_present_execution" {
            if matches!(
                key,
                "schema" | "request_transaction" | "execution_transaction" | "client" | "accepted"
            ) && !value.is_empty()
                && value.bytes().all(|b| b.is_ascii_digit())
                && value.parse::<u64>().is_ok()
            {
                result.push(' ');
                result.push_str(field);
            }
            continue;
        }
        if name == "sophia_present_unclocked" {
            if (matches!(
                key,
                "schema" | "head" | "owner" | "incarnation" | "errno" | "minimum_period_usec"
            ) && !value.is_empty()
                && value.bytes().all(|b| b.is_ascii_digit())
                && value.parse::<u64>().is_ok())
                || (key == "reason" && value == "sequence_unsupported")
            {
                result.push(' ');
                result.push_str(field);
            }
            continue;
        }
        if name == "sophia_live_wm_shortcuts" {
            if (matches!(key, "schema" | "count") && value.parse::<u64>().is_ok())
                || (key == "status" && value == "left_out")
            {
                result.push(' ');
                result.push_str(field);
            }
            continue;
        }
        if name == "sophia_live_damage_causes" {
            if !matches!(key, "full_schema" | "full_observed_monotonic_usec")
                && matches!(
                key.strip_prefix("full_").unwrap_or(key),
                "schema"
                    | "observed_monotonic_usec"
                    | "new_output"
                    | "output_changed"
                    | "compositor"
                    | "order"
                    | "geometry"
                    | "sampling"
                    | "generation"
                    | "missing_identity"
                    | "no_matching_transition"
                    | "invalid_transition"
                    | "origin"
                    | "rect_limit"
                    | "precision_restricted"
                    | "coordinate_overflow"
                    | "terminal_identity"
                    | "history_limit"
                    | "rebased"
                    | "precise_surface"
                    | "preview_identity"
                    | "cursor"
            ) && !value.is_empty()
                && value.bytes().all(|b| b.is_ascii_digit())
                && value.parse::<u64>().is_ok()
            {
                result.push(' ');
                result.push_str(field);
            }
            continue;
        }
        if name == "sophia_present_damage" {
            if matches!(
                key,
                "schema"
                    | "observed_monotonic_usec"
                    | "absent"
                    | "explicit_full_rect"
                    | "explicit_regions"
                    | "effective_empty"
                    | "source_pixels"
                    | "rect_pixels"
                    | "rects"
            ) && !value.is_empty()
                && value.bytes().all(|b| b.is_ascii_digit())
                && value.parse::<u64>().is_ok()
            {
                result.push(' ');
                result.push_str(field);
            }
            continue;
        }
        if name == "sophia_owner_wait" {
            let counter = ["selected_", "expired_", "pending_"]
                .iter().find_map(|prefix| key.strip_prefix(prefix));
            let known = matches!(key, "schema" | "owner_tid" | "observed_monotonic_usec")
                || key.starts_with("cause_")
                || key.starts_with("service_reason_")
                || matches!(key, "component_waits" | "component_ready_any" | "component_ready_wire" | "component_ready_wire_wake"
                    | "component_ready_image_listener" | "component_ready_image_socket"
                    | "component_ready_authentication" | "component_ready_negotiation"
                    | "component_ready_image_worker" | "component_ready_capture_completion"
                    | "component_turns_observed" | "component_turns_blind")
                || counter.is_some_and(|reason| matches!(reason,
                    "maintenance" | "input" | "input_receipts" | "frames" | "topology"
                    | "seat" | "shell_interaction" | "lifecycle" | "cursor" | "controls"
                    | "proof" | "frame_deadline" | "present" | "native_deadline"
                    | "shortcut" | "shell_output" | "pacer" | "service" | "shell_authentication"));
            if known && !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit())
                && value.parse::<u64>().is_ok()
            {
                result.push(' ');
                result.push_str(field);
            }
            continue;
        }
        if name == "sophia_present_clock_service" {
            if matches!(
                key,
                "schema"
                    | "observed_monotonic_usec"
                    | "owner_tid"
                    | "queries"
                    | "completions"
                    | "observations"
                    | "observation_runtime_locks"
                    | "completion_runtime_locks"
                    | "completion_historical_samples"
                    | "admission_errors"
                    | "admission_fake_retries"
                    | "admission_settled"
                    | "idle_signal_failures"
                    | "scrap_sample_fallbacks"
                    | "service_runtime_locks"
                    | "deadline_runtime_locks"
                    | "wire_prepared"
                    | "wire_published"
                    | "wire_owner_notifications"
                    | "wire_bound"
                    | "wire_hardware_bound"
                    | "unclocked_bound"
                    | "unclocked_notify_settled"
                    | "wire_executions"
                    | "wire_execution_wait_usec"
                    | "wire_execution_wait_max_usec"
                    | "owner_passes"
                    | "owner_waits"
                    | "owner_ring_ready"
                    | "owner_fd_ready"
                    | "owner_wait_deadlines"
                    | "owner_immediate_items"
                    | "native_ready"
                    | "native_ready_consumed"
                    | "native_ready_idle"
                    | "native_errors"
                    | "native_event_waits"
                    | "native_short_waits"
                    | "native_service_waits"
            ) && !value.is_empty()
                && value.bytes().all(|b| b.is_ascii_digit())
                && value.parse::<u64>().is_ok()
            {
                result.push(' ');
                result.push_str(field);
            }
            continue;
        }
        if name == "sophia_present_evidence" {
            if (key == "schema" && value == "1")
                || (key == "mode" && matches!(value, "full" | "aggregate"))
            {
                result.push(' ');
                result.push_str(field);
            }
            continue;
        }
        // Context counters contain "text" but carry no client text. Admit only
        // the exact numeric vocabulary of the renderer measurement record.
        if name == "sophia_live_render_work" {
            if matches!(
                key,
                "schema"
                    | "observed_monotonic_usec"
                    | "uptime_msec"
                    | "timing_enabled"
                    | "cpu_scene_elapsed_nsec"
                    | "cpu_scene_cpu_nsec"
                    | "transfer_captures_count"
                    | "transfer_attempts_count"
                    | "transfer_failures_count"
                    | "cpu_raster_count"
                    | "cpu_raster_reuse_count"
                    | "capture_context_creations_count"
                    | "capture_context_reuses_count"
                    | "capture_surface_creations_count"
                    | "capture_failures_count"
                    | "composition_full_frames_count"
                    | "composition_partial_frames_count"
                    | "composition_repaint_pixels_count"
                    | "composition_target_pixels_count"
                    | "pipeline_creations_count"
                    | "snapshot_captures_count"
                    | "import_cache_imports_count"
                    | "import_cache_hits_count"
                    | "capture_setup_elapsed_nsec"
                    | "capture_copy_elapsed_nsec"
                    | "capture_cleanup_elapsed_nsec"
                    | "composition_elapsed_nsec"
                    | "capture_setup_cpu_nsec"
                    | "capture_copy_cpu_nsec"
                    | "capture_import_cpu_nsec"
                    | "capture_pool_live_count"
                    | "capture_pool_live_bytes"
                    | "capture_pool_peak_bytes"
                    | "capture_pool_idle_count"
                    | "capture_pool_idle_bytes"
                    | "capture_managed_images"
                    | "capture_pending_fences"
                    | "capture_prepared_destinations"
                    | "snapshot_budget_count"
                    | "snapshot_budget_bytes"
                    | "snapshot_budget_peak_count"
                    | "snapshot_budget_peak_bytes"
                    | "capture_destination_allocations_count"
                    | "capture_destination_allocation_cpu_nsec"
                    | "capture_destination_allocation_elapsed_nsec"
                    | "composition_import_calls_count"
                    | "composition_import_cpu_nsec"
                    | "composition_import_elapsed_nsec"
                    | "capture_import_elapsed_nsec"
                    | "capture_source_evictions_count"
                    | "capture_source_transient_imports_count"
                    | "capture_cleanup_cpu_nsec"
                    | "composition_cpu_nsec"
                    | "damage_full_no_table_count"
                    | "damage_full_disabled_count"
                    | "damage_full_unknown_age_count"
                    | "damage_full_no_history_count"
                    | "damage_full_beyond_history_count"
                    | "damage_full_damage_unavailable_count"
                    | "damage_full_plan_count"
                    | "damage_full_plan_unspecified_count"
                    | "damage_full_plan_capacity_count"
                    | "damage_full_plan_rect_limit_count"
                    | "damage_full_plan_coverage_count"
                    | "damage_stable_geometry_frames_count"
                    | "damage_stable_geometry_full_count"
                    | "damage_stable_geometry_partial_count"
                    | "damage_stable_geometry_repaint_pixels_count"
                    | "damage_stable_geometry_target_pixels_count"
            ) && !value.is_empty()
                && value.bytes().all(|byte| byte.is_ascii_digit())
                && value.parse::<u128>().is_ok()
            {
                result.push(' ');
                result.push_str(field);
            }
            continue;
        }
        if [
            "xid",
            "namespace",
            "pid",
            "title",
            "class",
            "path",
            "payload",
            "handle",
            "text",
            "cookie",
            "display",
            "detail",
            "error",
            "name",
            "uri",
            "clipboard",
            "notification",
            "icon",
        ]
        .iter()
        .any(|part| key.contains(part))
        {
            continue;
        }
        if super::x_lifecycle::record(name) {
            if super::x_lifecycle::field(name, key, value) {
                result.push(' ');
                result.push_str(field);
            }
            continue;
        }
        if super::input_device::record(name) {
            if super::input_device::field(name, key, value) {
                result.push(' ');
                result.push_str(field);
            }
            continue;
        }
        if super::xtest::record(name) {
            if super::xtest::field(name, key, value) {
                result.push(' ');
                result.push_str(field);
            }
            continue;
        }
        if super::selection::record(name) {
            if super::selection::field(name, key, value) {
                result.push(' ');
                result.push_str(field);
            }
            continue;
        }
        if name == "sophia_wm_geometry_failure" {
            if super::wm_geometry::field(key, value) {
                result.push(' ');
                result.push_str(field);
            }
            continue;
        }
        if super::wm_pointer::record(name) {
            if super::wm_pointer::field(name, key, value) {
                result.push(' ');
                result.push_str(field);
            }
            continue;
        }
        if matches!(
            name,
            "sophia_live_session_input_recovery"
                | "sophia_live_session_input_delivery"
                | "sophia_live_session_completion"
        ) {
            if super::recovery::field(key, value) {
                result.push(' ');
                result.push_str(field);
            }
            continue;
        }
        if super::shell_component::record(name) {
            if super::shell_component::field(name, key, value) {
                result.push(' ');
                result.push_str(field);
            }
            continue;
        }
        if super::shell_action::record(name) {
            if super::shell_action::field(name, key, value) {
                result.push(' ');
                result.push_str(field);
            }
            continue;
        }
        if name == "sophia_live_desktop_profile" && key == "mode" {
            // These classify the profile's source, not the client that uses it.
            if matches!(
                value,
                "user" | "system" | "explicit" | "packaged-fallback" | "packaged-promotion"
            ) {
                result.push(' ');
                result.push_str(field);
            }
            continue;
        }
        if let Some(limit) = match key {
            "major" | "code" => Some(u64::from(u8::MAX)),
            "minor" => Some(u64::from(u16::MAX)),
            "distinct" => Some(64),
            "discarded" | "total" => Some(u64::MAX),
            _ => None,
        } {
            // These are protocol classifications, not application identifiers.
            // Keep their ranges and record scope explicit rather than allowing
            // arbitrary numeric fields through the general measurement filter.
            if name == "sophia_live_session_protocol_error_tally"
                && !value.is_empty()
                && value.bytes().all(|c| c.is_ascii_digit())
                && value.parse::<u64>().is_ok_and(|number| number <= limit)
            {
                result.push(' ');
                result.push_str(field);
            }
            continue;
        }
        if name == "sophia_live_layout_probe"
            && matches!(
                key,
                "status"
                    | "source_image"
                    | "native_generation"
                    | "preference_generation"
                    | "original_stage"
                    | "original_status"
                    | "alternative_status"
                    | "original_errno"
                    | "alternative_errno"
                    | "format"
                    | "original_modifier"
                    | "alternative_modifier"
            )
        {
            if layout_probe_field(key, value) {
                result.push(' ');
                result.push_str(field);
            }
            continue;
        }
        if name == "sophia_live_atomic_test" && matches!(key, "status" | "request_scope" | "errno")
        {
            if atomic_test_field(name, key, value) {
                result.push(' ');
                result.push_str(field);
            }
            continue;
        }
        let measurement = [
            "_msec",
            "_usec",
            "_nsec",
            "_bytes",
            "_kib",
            "_count",
            "_total",
            "_peak",
            "_depth",
            "_capacity",
            "_generation",
            "_epoch",
            "_samples",
        ]
        .iter()
        .any(|suffix| key.ends_with(suffix))
            || matches!(
                key,
                "schema"
                    | "seq"
                    | "generation"
                    | "epoch"
                    | "count"
                    | "samples"
                    | "surface"
                    | "transaction"
                    | "output"
                    | "width"
                    | "height"
                    | "exit_status"
                    | "cpu_registry_buffers"
                    | "cpu_cow_splits"
                    | "frame_slots_leased"
                    | "snapshot_live_entries"
                    | "import_cache_live_entries"
                    | "connection_epoch"
                    | "requests"
                    | "committed"
                    | "restarts"
                    | "devices"
                    | "keyboards"
                    // Owner-loop scheduling counters. Tallies of the loop's own
                    // turns -- how often composition was deferred, how often it
                    // repainted, how many authority batches merged -- with no
                    // client, surface or application content in them.
                    //
                    // They were dropped for ending in no recognised suffix,
                    // which left the scheduler record carrying only its frame
                    // interval. A session could then say it paced at 8.3ms and
                    // not whether it ever hit that cadence, so a halving under
                    // input load could be measured from outside and not
                    // attributed from within.
                    | "authority_batches"
                    | "cpu_compositions"
                    | "coalesced_batches"
                    | "cadence_deferred_batches"
                    | "cadence_repaints"
                    | "merged_batches"
                    | "max_merge_run"
                    // Present-scheduler tallies, admitted for the same reason
                    // and dropped for the same one: they end in no recognised
                    // suffix. Without them a desktop session can say it paced
                    // an invisible client without saying how often, so the
                    // mechanism can be measured on the rig and only asserted
                    // on the machine people actually use.
                    | "paced_skips"
                    | "max_frame_tick_parked"
                    | "frame_tick_overflows"
                    | "max_pending_queued"
                    | "max_total_queued"
                    | "present_rejections"
            )
            || super::layout_epoch::count_key(key);
        let numeric = measurement && !value.is_empty() && value.bytes().all(|c| c.is_ascii_digit());
        let digest = (key == "digest" || key.ends_with("sha256"))
            && value.len() == 64
            && value.bytes().all(|c| c.is_ascii_hexdigit());
        let fixed = matches!(
            value,
            "true"
                | "false"
                | "none"
                | "unknown"
                | "unavailable"
                | "applied"
                | "core"
                | "desktop"
                | "wm"
                | "shell"
                | "loaded"
                | "ready"
                | "starting"
                | "started"
                | "stopped"
                | "failed"
                | "rejected"
                | "accepted"
                | "committed"
                | "complete"
                | "returned"
                | "entering"
                | "preflight"
                | "input_guard"
                | "graphics_takeover"
                | "session"
                | "handoff"
                | "degraded"
                | "silent"
                | "restarted"
                | "restart_requested"
                | "reload_requested"
                | "reload_staged"
                | "reload_unchanged"
                | "reload_declined"
                | "activated"
                | "user"
                | "system"
                | "explicit"
                | "packaged-fallback"
                | "normal"
                | "physical"
                | "native"
                | "queued"
                | "preparing"
                | "quiesced"
                | "requested"
                | "detected"
                | "bounded_cleanup"
                | "owner_loop"
                | "virtual_terminal"
                | "modifier_release_timeout"
                | "quiesce"
                | "request"
                | "disable_timeout"
                | "release_pending"
                | "suspended"
                | "active"
                | "captured"
                | "restored"
                | "discarded"
                | "export_images"
                | "drained"
                | "forced_detach_timeout"
                | "forced_detach_drain_error"
                | "forced_detach_revoked"
        );
        let protocol_status = name == "sophia_live_session_protocol_error_tally"
            && key == "status"
            && matches!(value, "clean" | "compatibility_refusals");
        let quiescence_status = name == "sophia_live_session_quiescence"
            && matches!(
                (key, value),
                ("status", "frontend_drained" | "timed_out")
                    | ("outcome_ack_pending", "true" | "false")
            );
        let quiescence_reason = name == "sophia_live_session_quiescence"
            && key == "reason"
            && matches!(
                value,
                "logout_complete"
                    | "runtime_deadline"
                    | "startup_application_exit"
                    | "successful_primary_exit"
                    | "input_proof_complete"
                    | "tick_limit"
            );
        let epoch_status = super::layout_epoch::status(name, key, value);
        let allocation_stop = name == "sophia_window_allocation_publisher"
            && ((key == "status" && value == "stopped")
                || (key == "pending_cancelled" && matches!(value, "true" | "false")));
        let failure = key == "failure_code" && super::failure::approved_failure_code(value);
        let failure_phase = name == "sophia_session_failure"
            && key == "phase"
            && super::session_failure::approved_phase(value);
        let panic_site = name == "sophia_session_panic"
            && key == "source_file"
            && value.len() <= 128
            && value
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'.' | b'-'));
        let panic_line = name == "sophia_session_panic"
            && key == "source_line"
            && value.bytes().all(|c| c.is_ascii_digit());
        let application_capture = name == "sophia_application_capture"
            && ((key == "launch_id" && value.parse::<u64>().is_ok())
                || (key == "status" && value == "incomplete")
                || (key == "reason"
                    && matches!(
                        value,
                        "shutdown_timeout"
                            | "storage_failure"
                            | "setup_failure"
                            | "capture_unavailable"
                    )));
        let reload_reason = name == "sophia_config_reload"
            && key == "reason"
            && matches!(value, "prepare" | "read");
        let application_launch = name == "sophia_application_launch"
            && ((matches!(key, "launch_id" | "exit_code" | "exit_signal")
                && value.parse::<u64>().is_ok())
                || (key == "status" && matches!(value, "spawned" | "exited"))
                || (key == "reason"
                    && matches!(
                        value,
                        "not_found" | "permission_denied" | "resource_limit" | "spawn_failure"
                    )));
        if session_control_field(name, key, value)
            || interaction_field(name, key, value)
            || numeric
            || digest
            || fixed
            || epoch_status
            || protocol_status
            || quiescence_status
            || quiescence_reason
            || allocation_stop
            || failure
            || failure_phase
            || panic_site
            || panic_line
            || application_capture
            || reload_reason
            || application_launch
        {
            result.push(' ');
            result.push_str(field);
        }
    }
    Some(result)
}

fn atomic_test_field(record: &str, key: &str, value: &str) -> bool {
    if record != "sophia_live_atomic_test" {
        return false;
    }
    match key {
        "status" => matches!(value, "Submitted" | "WouldBlock" | "Rejected"),
        "request_scope" => matches!(value, "PageFlip" | "Modeset"),
        "errno" => {
            value == "none"
                || (!value.is_empty()
                    && value.bytes().all(|byte| byte.is_ascii_digit())
                    && value.parse::<i32>().is_ok_and(|errno| errno > 0))
        }
        _ => false,
    }
}

fn positive_count(value: &str) -> Option<u32> {
    if value.starts_with('0') || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    value.parse().ok()
}

fn layout_probe_field(key: &str, value: &str) -> bool {
    match key {
        "original_stage" => matches!(value, "Atomic" | "Framebuffer"),
        "status" => matches!(
            value,
            "Tested"
                | "RetiredCopy"
                | "PreferenceMatched"
                | "FramebufferRejected"
                | "FramebufferRejectionIneligible"
                | "LayoutMismatch"
                | "MissingRequestEvidence"
                | "SelectionMismatch"
                | "GeometryMismatch"
                | "RequestMismatch"
        ),
        "original_status" | "alternative_status" => {
            value == "none" || atomic_test_field("sophia_live_atomic_test", "status", value)
        }
        "original_errno" | "alternative_errno" => {
            atomic_test_field("sophia_live_atomic_test", "errno", value)
        }
        "format" => value.bytes().all(|byte| byte.is_ascii_digit()) && value.parse::<u32>().is_ok(),
        "source_image"
        | "native_generation"
        | "preference_generation"
        | "original_modifier"
        | "alternative_modifier" => {
            value.bytes().all(|byte| byte.is_ascii_digit()) && value.parse::<u64>().is_ok()
        }
        _ => false,
    }
}

// These records describe delivery and composition, never input contents.
// Scope the vocabulary to its producer so arbitrary child text cannot become
// an approved status or an identifier disguised as a numeric measurement.
fn interaction_field(record: &str, key: &str, value: &str) -> bool {
    if record == "sophia_shell_pointer_binding" {
        match key {
            "reason" => return matches!(value, "none" | "target_continuity_lost"),
            "status" => {
                return matches!(value, "captured" | "activated" | "cancelled" | "consumed");
            }
            "observed_output" | "candidate" | "presentation" => {
                return !value.is_empty()
                    && value.bytes().all(|b| b.is_ascii_digit())
                    && value.parse::<u64>().is_ok();
            }
            _ => {}
        }
    }
    if record == "sophia_live_wm_configuration" {
        return match key {
            "reason" => value == "unavailable_session_slot",
            "missing_slots" => {
                !value.is_empty()
                    && value.split(',').count() <= sophia_protocol::POLICY_MAX_BINDINGS
                    && value.split(',').all(|slot| {
                        !slot.is_empty()
                            && slot.bytes().all(|byte| byte.is_ascii_digit())
                            && slot.parse::<u16>().is_ok_and(|slot| slot != 0)
                    })
            }
            _ => false,
        };
    }
    if record == "sophia_live_visual_admission"
        && key == "status"
        && matches!(value, "armed" | "committed" | "presented" | "retry_pixels")
    {
        return true;
    }
    if record == "sophia_live_visual_progress" && visual_progress_field(key, value) {
        return true;
    }
    if shell_content_gate_field(record, key, value) {
        return true;
    }
    let measurement = match record {
        "sophia_live_input_lease" => {
            matches!(key, "confirmed" | "rejected" | "released" | "stale")
        }
        "sophia_live_explicit_pointer_grab" => matches!(
            key,
            "prepared"
                | "activated"
                | "released"
                | "aborted"
                | "rejected"
                | "deferred"
                | "cancelled"
        ),
        "sophia_live_compositor_chrome_set" => matches!(
            key,
            "eligible_surfaces"
                | "frames"
                | "focused_frames"
                | "unfocused_frames"
                | "focus_rings"
                | "primitives"
                | "clearance"
        ),
        "sophia_live_session_present_feedback" | "sophia_live_session_present" => {
            matches!(key, "ust" | "msc")
        }
        _ => false,
    };
    if measurement {
        return !value.is_empty()
            && value.bytes().all(|byte| byte.is_ascii_digit())
            && value.parse::<u64>().is_ok();
    }
    match (record, key) {
        ("sophia_live_session_pointer", "status") => matches!(
            value,
            "motion_observed"
                | "motion_routed"
                | "button_observed"
                | "button_routed"
                | "button_suppressed"
                | "axis_observed"
                | "axis_routed"
                | "axis_batch"
                | "target_routed"
        ),
        ("sophia_live_session_logout", "status") => value == "waited",
        ("sophia_live_session_logout", "reason") => {
            matches!(value, "ended" | "time" | "again" | "seat")
        }
        ("sophia_live_session_pointer", "reason") => matches!(value, "no_target" | "policy"),
        ("sophia_live_session_input_routing", "keys") => {
            matches!(value, "window" | "no_focus" | "stale_focus" | "dropped")
        }
        ("sophia_live_session_input_pipeline", "status") => matches!(
            value,
            "key_observed" | "key_routed" | "key_suppressed" | "focus_applied" | "focus_ready"
        ),
        ("sophia_live_session_input_pipeline", "reason") => value == "no_focus",
        ("sophia_live_session_focus", "status") => value == "cleared",
        ("sophia_live_session_focus", "reason") => value == "active_output_empty",
        ("sophia_live_input_lease", "status") => {
            matches!(value, "quarantined" | "refused" | "release_deferred")
        }
        ("sophia_live_input_lease", "reason") => matches!(
            value,
            "release_timeout"
                | "capacity"
                | "binding_timeout"
                | "held_evidence"
                | "outside_scope"
                | "target_evidence"
                | "device"
                | "output"
                | "control_epoch"
                | "authority_session"
                | "readiness"
                | "identity"
        ),
        ("sophia_live_explicit_pointer_grab", "status") => value == "rejected",
        ("sophia_live_explicit_pointer_grab", "reason") => matches!(
            value,
            "anchor_admission" | "anchor_unmapped" | "anchor_owner" | "no_anchor"
        ),
        ("sophia_live_compositor_chrome_set", "status") => value == "composed",
        ("sophia_live_compositor_chrome_frame", "source") => {
            matches!(value, "present" | "production" | "repaint")
        }
        // Compositor-owned frame placement, the same coordinates the WM chrome
        // record already carries; never a pointer position or client payload.
        ("sophia_live_compositor_chrome_frame", "x" | "y") => bounded_signed_pixel(value),
        ("sophia_live_session_present_feedback", "kind") => matches!(value, "idle" | "complete"),
        ("sophia_live_session_present_feedback", "mode") => {
            matches!(value, "Copy" | "Flip" | "Skip" | "SuboptimalCopy")
        }
        ("sophia_live_session_present", "status") => matches!(value, "retired" | "discarded"),
        ("sophia_live_session_present", "outcome") => {
            matches!(value, "stale_surface" | "invalid_surface" | "timed_out")
        }
        _ => false,
    }
}

fn bounded_signed_pixel(value: &str) -> bool {
    let digits = value.strip_prefix('-').unwrap_or(value);
    !digits.is_empty()
        && digits.bytes().all(|byte| byte.is_ascii_digit())
        && value.parse::<i32>().is_ok()
}

// Native shell acceptance reads the bounded lifecycle vocabulary from the
// structured recorder. These values describe compositor-owned outcomes; no
// client text, coordinates or resource identifiers enter through this seam.
fn shell_content_gate_field(record: &str, key: &str, value: &str) -> bool {
    match (record, key) {
        ("sophia_live_shell_gpu", "status") => {
            matches!(value, "granted" | "denied" | "revoked")
        }
        ("sophia_live_shell_content", "status") => matches!(
            value,
            "outputs" | "prepared" | "presented" | "transport_failed" | "presentation_failed"
        ),
        ("sophia_live_shell_content", "outputs") => {
            !value.is_empty()
                && value.bytes().all(|byte| byte.is_ascii_digit())
                && value.parse::<u64>().is_ok()
        }
        ("sophia_live_shell_content", "stage") => super::shell_component::content_stage(value),
        ("sophia_live_output_topology", "status") => {
            matches!(value, "ended_unreported" | "given_up" | "inputs_dropped")
        }
        ("sophia_live_output_topology", "count") => value.parse::<u64>().is_ok(),
        ("sophia_live_output_topology", "typing") => matches!(value, "true" | "false"),
        ("sophia_live_output_topology", "monitors") => value.parse::<u8>().is_ok(),
        _ => false,
    }
}

fn visual_progress_field(key: &str, value: &str) -> bool {
    let number = |text: &str| {
        !text.is_empty() && text.bytes().all(|c| c.is_ascii_digit()) && text.parse::<u64>().is_ok()
    };
    match key {
        "status" => matches!(
            value,
            "enabled" | "content" | "committed_snapshot" | "head_snapshot" | "feedback_ready"
        ),
        "stage" => value == "offered",
        "source" => matches!(
            value,
            "none" | "x_pixmap" | "cpu" | "dma_buf" | "dma_present" | "software_present"
        ),
        "kind" => matches!(value, "complete" | "idle"),
        "head" | "submissions" | "retirements" | "submissions_delta" | "retirements_delta" => {
            number(value)
        }
        "surface_token" => value.len() == 16 && value.bytes().all(|c| c.is_ascii_hexdigit()),
        "pending" | "rendering" | "submitted" | "presented" => {
            if value == "none" {
                return true;
            }
            let mut fields = value.split(':');
            matches!(
                fields.next(),
                Some("cpu" | "mixed_present" | "retained_mixed" | "head_composition")
            ) && fields.next().is_some_and(number)
                && fields.next().is_some_and(|v| v == "none" || number(v))
                && fields.next().is_none()
        }
        _ => false,
    }
}

fn session_control_field(record: &str, key: &str, value: &str) -> bool {
    if record != "sophia_live_session_control" {
        return false;
    }
    match key {
        "status" => matches!(
            value,
            "control_quiesced" | "stale_target_retired" | "control_refused"
        ),
        "kind" => matches!(
            value,
            "PublishMetadataRule"
                | "AdmitSurface"
                | "ConfigureSurface"
                | "SetPresentationState"
                | "RestorePresentationState"
                | "FocusSurface"
                | "ClearFocus"
                | "CloseSurface"
                | "AskToClose"
                | "WithdrawSurface"
        ),
        "outcome" => matches!(
            value,
            "none"
                | "delivered"
                | "client_gone"
                | "unknown_surface"
                | "target_not_viewable"
                | "admission_withdrawn"
                | "superseded"
                | "invalid_size"
                | "authority_rejected"
                | "unsupported_protocol"
        ),
        _ => false,
    }
}
