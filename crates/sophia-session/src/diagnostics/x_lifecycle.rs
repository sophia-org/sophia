//! Record-scoped fields for frontend lifecycle evidence. No wire payloads,
//! application strings or raw X resource IDs enter the daily recorder.
pub(super) fn record(name: &str) -> bool {
    matches!(
        name,
        "sophia_x_window_lifecycle"
            | "sophia_x_present_submission"
            | "sophia_x_present_copy"
            | "sophia_x_present_delivery"
            | "sophia_x_present_work"
            | "sophia_x_present_timing"
            | "sophia_x11_client_output"
            | "sophia_x11_dri3_fence"
            | "sophia_x11_shm_attach_fd"
    )
}

pub(super) fn field(record: &str, key: &str, value: &str) -> bool {
    if record == "sophia_x_present_timing" {
        return match key {
            "schema" => value == "1",
            "clock" => matches!(value, "hardware" | "fake" | "unclocked"),
            "request_transaction"
            | "execution_transaction"
            | "accepted_monotonic_usec"
            | "ready_monotonic_usec" => {
                value.bytes().all(|b| b.is_ascii_digit()) && value.parse::<u64>().is_ok()
            }
            _ => false,
        };
    }
    if record == "sophia_x_present_work" {
        return matches!(
            key,
            "schema"
                | "attempted_count"
                | "emitted_count"
                | "coalesced_count"
                | "accepted_count"
                | "ready_count"
                | "queued_count"
                | "write_started_count"
                | "written_count"
        ) && !value.is_empty()
            && value.bytes().all(|byte| byte.is_ascii_digit())
            && value.parse::<u64>().is_ok();
    }
    let limit = match key {
        "schema" => Some(1),
        "client"
        | "transaction"
        | "window_token"
        | "pixmap_token"
        | "subscription_token"
        | "pending_count"
        | "outstanding_bytes"
        | "limit_bytes"
        | "silence_msec"
        | "allowance_msec"
        | "size"
        | "unreported"
        | "observed_monotonic_usec" => Some(u64::MAX),
        "surface" | "generation" | "serial" => Some(u64::from(u32::MAX)),
        "sequence" | "width" | "height" => Some(u64::from(u16::MAX)),
        "major" => Some(u64::from(u8::MAX)),
        _ => None,
    };
    if let Some(limit) = limit {
        return !value.is_empty()
            && value.bytes().all(|byte| byte.is_ascii_digit())
            && value.parse::<u64>().is_ok_and(|number| number <= limit);
    }
    match (record, key) {
        ("sophia_x_window_lifecycle", "requested_kind") => matches!(
            value,
            "inherit" | "input_output" | "input_only" | "invalid" | "unspecified"
        ),
        ("sophia_x_window_lifecycle", "role") => {
            matches!(value, "PolicyManaged" | "ClientPositioned")
        }
        ("sophia_x_window_lifecycle", "mapped") => matches!(value, "true" | "false"),
        ("sophia_x_window_lifecycle", "status") => value == "removed",
        // A connection ended by its own output: the two bounds of t165.
        ("sophia_x11_client_output", "status") => value == "ended",
        ("sophia_x11_client_output", "cause") => matches!(value, "saturated" | "silent"),
        ("sophia_x11_shm_attach_fd", "status") => value == "attached",
        ("sophia_x11_shm_attach_fd", "sealable") => matches!(value, "true" | "false"),
        ("sophia_x11_dri3_fence", "status") => value == "refused",
        ("sophia_x11_dri3_fence", "cause") => matches!(
            value,
            "too_small"
                | "cannot_seal"
                | "cannot_map"
                | "cannot_unmap"
                | "cannot_duplicate"
                | "library_unavailable"
                | "no_descriptor"
        ),
        ("sophia_x_present_submission", "status") => value == "accepted",
        ("sophia_x_present_copy", "status") => value == "skipped",
        ("sophia_x_present_copy", "cause") => {
            matches!(value, "changed_meanwhile" | "not_copied" | "no_thread")
        }
        ("sophia_x_present_delivery", "kind") => matches!(value, "complete" | "idle" | "msc"),
        ("sophia_x_present_delivery", "status") => matches!(
            value,
            "ready" | "queued" | "queue_failed" | "peer_gone" | "write_started" | "written"
        ),
        _ => false,
    }
}
