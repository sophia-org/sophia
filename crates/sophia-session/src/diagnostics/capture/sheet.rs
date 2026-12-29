//! Exact sparse lifecycle schemas for a private r17 panel. Numbers for the
//! worker and the outstanding loan overlap. Never sum them.
use std::str::SplitWhitespace;

fn number(words: &mut SplitWhitespace<'_>, prefix: &str) -> Option<u64> {
    let value = words.next()?.strip_prefix(prefix)?;
    value.bytes().all(|c| c.is_ascii_digit()).then_some(())?;
    value.parse().ok()
}

pub(super) fn reduce(mut words: SplitWhitespace<'_>) -> Option<String> {
    (words.next()? == "schema=1").then_some(())?;
    let status = words.next()?.strip_prefix("status=")?;
    // Reservation can fail before either epoch exists. Do not invent one.
    if status == "launch" {
        let slot = number(&mut words, "slot=")?;
        let cause = words.next()?.strip_prefix("cause=")?;
        if slot >= sophia_config::MAX_SHELL_COMPONENTS as u64
            || !matches!(
                cause,
                "selected"
                    | "outputs"
                    | "program"
                    | "spent"
                    | "launch"
                    | "profile"
                    | "recovery"
                    | "owner"
            )
            || words.next().is_some()
        {
            return None;
        }
        return Some(format!(
            "sophia_panel_sheet schema=1 status=launch slot={slot} cause={cause}"
        ));
    }
    let epoch = number(&mut words, "connection_epoch=")?;
    let grant = number(&mut words, "content_grant_epoch=")?;
    if epoch == 0 || grant == 0 {
        return None;
    }
    let detail = match status {
        "start" if words.next()? == "restart_scope=UNPROVEN" => "restart_scope=UNPROVEN".to_owned(),
        "shown" | "recovery" => {
            let candidate = number(&mut words, "candidate=")?;
            let shown = number(&mut words, "presentation_epoch=")?;
            if candidate == 0 || shown == 0 {
                return None;
            }
            format!("candidate={candidate} presentation_epoch={shown}")
        }
        "custody" => {
            let held = number(&mut words, "held=")?;
            let retained = number(&mut words, "retained=")?;
            if held > 12 * 1024 * 1024 || retained > 4 * 1024 * 1024 {
                return None;
            }
            format!("held={held} retained={retained}")
        }
        "cadence" => {
            let phase = words.next()?.strip_prefix("phase=")?;
            let measured = number(&mut words, "measured=")?;
            let over = number(&mut words, "over_period=")?;
            let maximum = number(&mut words, "maximum_us=")?;
            let missing = number(&mut words, "unmeasured=")?;
            let partial = number(&mut words, "partial=")?;
            if !matches!(phase, "setup" | "ready" | "copy" | "retirement")
                || over > measured
                || (measured == 0 && maximum != 0)
                || partial > 1
            {
                return None;
            }
            format!(
                "phase={phase} measured={measured} over_period={over} maximum_us={maximum} unmeasured={missing} partial={partial}"
            )
        }
        "summary" => {
            let copied = number(&mut words, "copied=")?;
            let late = number(&mut words, "late=")?;
            let withdrawn = number(&mut words, "withdrawn=")?;
            let busy = number(&mut words, "busy=")?;
            let streak = number(&mut words, "streak=")?;
            let peak = number(&mut words, "peak=")?;
            if busy > withdrawn || streak > peak || peak > 3 || peak > late {
                return None;
            }
            format!(
                "copied={copied} late={late} withdrawn={withdrawn} busy={busy} streak={streak} peak={peak}"
            )
        }
        "stop" => {
            let code = words.next()?.strip_prefix("cause=")?;
            let cause = match code {
                "allocation_lost" | "outputs_changed" | "peer_closed" | "custody_ended"
                | "transfer_failed" | "registration" | "attempt_ended" | "device_changed"
                | "sheet_refused" | "sheet_layout" | "copy_unknown" | "first_shown"
                | "verifier_missing" | "verifier_timeout" | "verifier_lost" | "late_copies"
                | "spent" | "limit" | "budget" | "worker_start" => code,
                _ => "other",
            };
            format!("cause={cause}")
        }
        _ => return None,
    };
    words.next().is_none().then(|| format!(
        "sophia_panel_sheet schema=1 status={status} connection_epoch={epoch} content_grant_epoch={grant} {detail}"
    ))
}

#[path = "../../../tests/support/panel_sheet_records.rs"]
mod tests;
