//! Only sparse, host-authored lifecycle records enter the installed journal.
//! Do not keep per-frame activity, process IDs, client text or paths.
pub(super) fn family(name: &str) -> bool {
    matches!(
        name,
        "sophia_panel_trial" | "sophia_panel_storage" | "sophia_panel_disposal"
    )
}

pub(super) fn reduce(name: &str, mut words: std::str::SplitWhitespace<'_>) -> Option<String> {
    if words.next()? != "schema=1" {
        return None;
    }
    let status = words.next()?.strip_prefix("status=")?;
    let allowed = match name {
        "sophia_panel_trial" => {
            matches!(
                status,
                "start" | "rollback" | "cause" | "shown" | "all_shown" | "refused"
            )
        }
        "sophia_panel_storage" => matches!(
            status,
            "locked" | "budget" | "registration" | "unbacked" | "refused"
        ),
        "sophia_panel_disposal" => status == "disabled",
        _ => false,
    };
    if !allowed {
        return None;
    }
    let mut record = format!("{name} schema=1 status={status}");
    for field in words {
        let (key, value) = field.split_once('=')?;
        let valid = match key {
            "outputs" => matches!(value, "1" | "2"),
            "topology" => {
                value.bytes().all(|b| b.is_ascii_digit())
                    && value.parse::<u64>().is_ok_and(|n| n != 0)
            }
            "slot"
            | "connection_epoch"
            | "content_grant_epoch"
            | "output"
            | "output_generation"
            | "candidate"
            | "presentation_epoch"
            | "epoch"
            | "images"
            | "extent"
            | "queue"
            | "required"
            | "charged" => {
                !value.is_empty()
                    && value.bytes().all(|b| b.is_ascii_digit())
                    && value.parse::<u64>().is_ok()
            }
            "transport" => matches!(value, "session_owned" | "ordinary"),
            "stage" | "next" => matches!(value, "Trial" | "Rollback" | "Ordinary" | "Disabled"),
            "cause" => matches!(
                value,
                "no_digest"
                    | "bad_digest"
                    | "program"
                    | "role"
                    | "host"
                    | "gpu"
                    | "policy"
                    | "frame_transactions"
                    | "no_fresh_authentication"
                    | "not_bar"
                    | "unknown_component"
                    | "descriptor_policy"
                    | "launch"
                    | "before_service"
                    | "after_change"
                    | "attempt_ended"
                    | "first_picture_timeout"
                    | "outputs_changed"
                    | "allocation_lost"
                    | "custody_ended"
                    | "peer_closed"
                    | "transfer_failed"
                    | "invalid"
                    | "budget"
                    | "registration"
                    | "unbacked"
                    | "busy"
                    | "stale"
                    | "closed"
                    | "deadline"
                    | "interrupted"
                    | "incomplete"
                    | "wrong_transfer"
                    | "format"
                    | "link"
                    | "unsupported"
                    | "listener"
                    | "refused"
                    | "worker_start"
                    | "queue_full"
                    | "worker_gone"
                    | "unmap"
            ),
            "pin_stage" => matches!(
                value,
                "policy_read"
                    | "policy_disabled"
                    | "setup"
                    | "fd_flags"
                    | "verify_flags"
                    | "input"
                    | "register_buffers"
            ),
            "pin_errno" => value == "none" || value.parse::<i32>().is_ok_and(|n| n > 0),
            _ => false,
        };
        if !valid {
            // Keep the failure when a new owner code precedes this list.
            // Never copy an unrecognised value into the journal.
            if key == "cause"
                && (1..=64).contains(&value.len())
                && value
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b == b'_' || b.is_ascii_digit())
            {
                record.push_str(" cause=other");
                continue;
            }
            return None;
        }
        record.push(' ');
        record.push_str(field);
    }
    Some(record)
}

#[path = "../../../tests/support/panel_records.rs"]
mod tests;
