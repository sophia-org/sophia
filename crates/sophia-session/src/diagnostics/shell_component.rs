//! Bounded host-owned component evidence; no catalog/query/client payloads.
pub(super) fn record(name: &str) -> bool {
    matches!(
        name,
        "sophia_shell_component"
            | "sophia_shell_component_gpu_domain"
            | "sophia_shell_component_catalog"
            | "sophia_native_launcher"
            | "sophia_catalog_launch"
            | "sophia_catalog_placement"
            | "sophia_shell_components_shutdown"
    )
}
pub(super) fn content_stage(value: &str) -> bool {
    matches!(
        value,
        "idle"
            | "resources"
            | "outputs"
            | "allocations"
            | "demands"
            | "candidates"
            | "submission"
            | "projection"
            | "runtime"
            | "prepared"
            | "presentation"
    )
}
/// Steps of one launcher service visit, named when `catalog_failed` is recorded.
fn catalog_stage(value: &str) -> bool {
    matches!(
        value,
        "publish" | "poll" | "actions" | "close" | "open_request" | "input" | "content" | "focus"
    )
}
pub(super) fn field(record: &str, key: &str, value: &str) -> bool {
    let number = |maximum: u64| {
        !value.is_empty()
            && value.bytes().all(|c| c.is_ascii_digit())
            && value.parse::<u64>().is_ok_and(|v| v <= maximum)
    };
    if key == "schema" {
        return value == "1";
    }
    match (record, key) {
        ("sophia_shell_component_gpu_domain", "status") => value == "bound",
        ("sophia_shell_component_gpu_domain", "protected") => value == "true",
        ("sophia_shell_component_gpu_domain", "observation_id") => {
            value.len() == 32
                && value
                    .bytes()
                    .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
        }
        (
            "sophia_shell_component_gpu_domain",
            "grant_epoch" | "connection_epoch" | "content_grant_epoch",
        ) => number(u64::MAX),
        ("sophia_catalog_placement", "status") => {
            matches!(value, "attributed" | "origin_unavailable" | "committed")
        }
        (
            "sophia_catalog_placement",
            "transaction" | "surface" | "surface_generation" | "output" | "output_generation"
            | "actual_output" | "wm_epoch" | "token",
        ) => number(u64::MAX),
        ("sophia_shell_components_shutdown", "status") => value == "quiescent",
        ("sophia_shell_component", "status") => matches!(
            value,
            "negotiated"
                | "admission_refused"
                | "admitted_reduced"
                | "negotiation_failed"
                | "process_retired"
                | "process_failed"
                | "stop_failed"
                | "poll_failed"
                | "start_failed"
                | "gpu_grant_revoked"
                | "start_refused"
                | "start_backoff"
                | "catalog_failed"
                | "dock_failed"
                | "service_failed"
                | "process_exited"
                | "memory_limit_hits"
                | "launch_requested"
                | "negotiating"
                | "candidate_stale"
                | "panel_feedback"
                | "retired_presentation"
                | "input_failed"
                | "input_rejected"
                | "image_drain_failed"
        ),
        ("sophia_shell_component", "source") => {
            matches!(value, "wire" | "bar" | "edge" | "combined" | "gpu_binding")
        }
        ("sophia_shell_component", "stage") => {
            value == "unavailable" || content_stage(value) || catalog_stage(value)
        }
        ("sophia_shell_component", "exit") => {
            matches!(value, "success" | "failure" | "signal" | "unknown")
        }
        (
            "sophia_shell_component",
            "output" | "output_generation" | "pending_generation" | "presented_generation",
        ) => number(u64::MAX),
        ("sophia_shell_component", "cause") => {
            crate::component_start_cause::StartCause::ALL.contains(&value)
                || crate::component_start_cause::SERVICE_CAUSES.contains(&value)
        }
        ("sophia_shell_component", "role") => {
            matches!(value, "bar" | "application_launcher" | "dock" | "edge")
        }
        ("sophia_shell_component", "gpu_mode") => matches!(value, "direct" | "denied"),
        ("sophia_shell_component", "budget_constraint") => {
            matches!(value, "bytes" | "epochs" | "reservation")
        }
        ("sophia_shell_component", "active_capacity") => {
            number(sophia_config::MAX_SHELL_COMPONENTS as u64)
        }
        ("sophia_shell_component", "memory_max_events") => number(u64::MAX),
        ("sophia_shell_component", "epoch_capacity") => number(16),
        ("sophia_shell_component", "endpoint_released") => matches!(value, "true" | "false"),
        (
            "sophia_shell_component"
            | "sophia_shell_component_gpu_domain"
            | "sophia_native_launcher",
            "slot",
        ) => number((sophia_config::MAX_SHELL_COMPONENTS - 1) as u64),
        (
            "sophia_shell_component",
            "source_capacity_bytes"
            | "backing_capacity_bytes"
            | "nominal_bytes"
            | "own_retired_bytes"
            | "reserved_bytes"
            | "reserved_backing_bytes"
            | "available_bytes"
            | "available_backing_bytes"
            | "required_bytes"
            | "required_backing_bytes"
            | "staging_bytes"
            | "resident_bytes"
            | "retiring_bytes",
        ) => number(64 * 1024 * 1024),
        ("sophia_shell_component", "own_retired_epochs" | "active_epochs" | "retired_epochs") => {
            number(16)
        }
        ("sophia_shell_component", "revision") => number(u16::MAX.into()),
        (
            "sophia_shell_component" | "sophia_shell_component_gpu_domain",
            "device_major" | "device_minor",
        ) => number(u32::MAX.into()),
        (
            "sophia_shell_component",
            "connection_epoch" | "content_grant_epoch" | "gpu_grant_epoch",
        ) => number(u64::MAX),
        ("sophia_shell_component_catalog", "status") => {
            matches!(value, "built" | "late" | "failed" | "incomplete")
        }
        ("sophia_shell_component_catalog", "cause") => {
            matches!(value, "start" | "scan" | "worker")
        }
        ("sophia_shell_component_catalog", "generation" | "entries" | "unreadable_directories") => {
            number(u64::MAX)
        }
        ("sophia_native_launcher", "status") => matches!(
            value,
            "open_requested"
                | "open_refused"
                | "open_sent"
                | "open_retried"
                | "open_presented"
                | "open_dropped"
                | "open_expired"
                | "process_started"
                | "execution_rejected"
                | "spawn_failed"
                | "input_failed"
        ),
        ("sophia_native_launcher", "cause") => {
            matches!(
                value,
                "not_found"
                    | "denied"
                    | "pending"
                    | "stopped"
                    | "invalid"
                    | "already_open"
                    | "unavailable"
                    | "failed"
                    | "closed"
                    | "deadline"
                    | "grant"
                    | "verify"
                    | "stale"
            ) || crate::component_start_cause::StartCause::ALL.contains(&value)
                || crate::component_start_cause::SERVICE_CAUSES.contains(&value)
        }
        ("sophia_native_launcher", "transaction" | "output" | "opening") => number(u64::MAX),
        ("sophia_catalog_launch", "status") => {
            matches!(value, "process_started" | "process_exited")
        }
        ("sophia_catalog_launch", "success") => matches!(value, "true" | "false"),
        ("sophia_catalog_launch", "cause") => matches!(value, "persistent" | "transient"),
        (
            "sophia_catalog_launch",
            "transaction" | "connection_epoch" | "content_grant_epoch" | "output" | "event_id",
        ) => number(u64::MAX),
        _ => false,
    }
}
