// The generic filter excludes free-form detail. Only the startup
// producer's boolean and bounded counters belong to this proof.
pub(super) fn startup_field(name: &str, key: &str, value: &str) -> Option<bool> {
    match (name, key) {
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
    }
}

fn positive_count(value: &str) -> Option<u32> {
    if value.starts_with('0') || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    value.parse().ok()
}

pub(super) fn control_field(record: &str, key: &str, value: &str) -> bool {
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
