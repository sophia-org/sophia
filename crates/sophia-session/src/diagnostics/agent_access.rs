//! What an agent did while the person let it in, and whether this login offers a
//! passphrase prompt, reduced before any other rule.
//!
//! These lines outlive the login, unlike its `agent-log` file. Words from a fixed
//! list and numbers are kept, up to the first field that is neither: the names of
//! programs and applications, and errors, are never copied.

/// The name of a line in the session's stored log, where each name has a budget
/// of its own. An agent can cause any number of inputs and connections. They must
/// not crowd out when access began and ended.
#[cfg(any(test, feature = "native-session"))]
pub(crate) fn stored_as(what: &str) -> &'static str {
    match what.split(' ').next() {
        Some("on" | "off" | "barred") => "sophia_agent",
        Some("input") => "sophia_agent_input",
        _ => "sophia_agent_client",
    }
}

pub(super) fn record(name: &str) -> bool {
    matches!(
        name,
        "sophia_agent" | "sophia_agent_client" | "sophia_agent_input" | "sophia_passphrase"
    )
}

pub(super) fn reduce<'a>(name: &str, fields: impl Iterator<Item = &'a str>) -> String {
    let mut result = name.to_owned();
    for field in fields.take_while(|field| allowed(field)) {
        result.push(' ');
        result.push_str(field);
    }
    result
}

fn allowed(field: &str) -> bool {
    let number = |value: &str| value.parse::<u64>().is_ok();
    match field.split_once('=') {
        None => matches!(
            field,
            "on" | "off"
                | "enabled"
                | "unavailable"
                | "barred"
                | "config"
                | "changed"
                | "connected"
                | "disconnected"
                | "refused"
                | "launch"
                | "started"
                | "failed"
                | "opened"
                | "closed"
                | "input"
                | "paused"
                | "resumed"
                | "action"
                | "close"
                | "picture"
                | "ready"
                | "taken"
                | "dropped"
                | "done"
                | "applied"
                | "nottargetable"
                | "protected"
                | "epochchanged"
                | "grantended"
                | "targetretired"
                | "expired"
        ),
        Some(("client", "unknown")) => true,
        Some((
            "schema" | "minutes" | "client" | "more" | "unrecorded" | "errno" | "width" | "height",
            value,
        )) => number(value),
        Some(("window", value)) => {
            value.len() == 16 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
        }
        Some(("kind", value)) => matches!(value, "key" | "button" | "motion" | "unknown"),
        Some(("effective" | "until", value)) => value == "next-login",
        Some(("reason", value)) => matches!(
            value,
            // Why access ended or did not begin.
            "chord" | "pause" | "time" | "lock" | "logout" | "seat" | "changed" | "failed"
                // Why a program or a launch was refused.
                | "not-allowed" | "not-listed" | "off-or-taken" | "busy" | "ended"
                | "no-picture" | "late"
                // Why this login has no access at all.
                | "no-host-control" | "modifier-bound" | "chord-bound" | "not-registered"
                | "no-native-recipe" | "recipe-not-listed" | "recipe-never" | "unknown-key" | "wrong-entry"
                | "no-x-group"
                // Why this login offers no passphrase prompt.
                | "no-recipe" | "recipe-not-kept" | "no-runtime-directory" | "no-socket"
        ),
        Some(_) => false,
    }
}
