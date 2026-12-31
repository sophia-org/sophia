//! Project Engine's committed indicator publication onto the shell wire.
//!
//! Lives outside `live_session` because it is a pure mapping between an Engine
//! publication and a protocol snapshot: it opens no transport, holds no session
//! state, and reads nothing the native backend owns. Keeping it here is what
//! lets the default build, and a host that only wants the mapping, use it
//! without compiling the live session in.

use sophia_protocol::{OutputId, ShellIndicator, ShellIndicatorSnapshot, ShellOutputStatus};

/// Compare the statuses and indicators without cloning labels or building a
/// snapshot. The generation is left out: a direct bar's is its connection's own
/// count, so the caller compares the policy generation it last published from.
/// `only` is the output of a shell that is served on one.
#[cfg_attr(not(feature = "native-session"), allow(dead_code))]
pub fn indicator_contents_match(
    snapshot: &ShellIndicatorSnapshot,
    publication: &sophia_engine::PolicyIndicatorPublication,
    only: Option<OutputId>,
) -> bool {
    let shown = |output| only.is_none_or(|only| only == output);
    let statuses = publication
        .output_statuses
        .iter()
        .filter(|p| shown(p.output));
    let indicators = publication.indicators.iter().filter(|p| shown(p.output));
    snapshot.statuses.len() == statuses.clone().count()
        && snapshot.statuses.iter().zip(statuses).all(|(s, p)| {
            s.output == p.output && s.focus_bits == p.focus_bits && s.layout == p.layout
        })
        && snapshot.indicators.len() == indicators.clone().count()
        && snapshot.indicators.iter().zip(indicators).all(|(s, p)| {
            s.output == p.output
                && s.indicator == p.indicator
                && s.action == p.action.map_or(0, sophia_protocol::WmActionId::raw)
                && s.slot == p.slot
                && s.state_bits == p.state_bits
                && s.label == p.label
        })
}

pub fn indicator_snapshot(
    publication: &sophia_engine::PolicyIndicatorPublication,
    active_output: Option<OutputId>,
    connection_epoch: u64,
) -> ShellIndicatorSnapshot {
    indicator_snapshot_on(publication, active_output, connection_epoch, None)
}

/// The rows of `only`, when a shell is served on one output. Another output
/// being active is then no active output: the shell was never told of it.
pub fn indicator_snapshot_on(
    publication: &sophia_engine::PolicyIndicatorPublication,
    active_output: Option<OutputId>,
    connection_epoch: u64,
    only: Option<OutputId>,
) -> ShellIndicatorSnapshot {
    let shown = |output| only.is_none_or(|only| only == output);
    ShellIndicatorSnapshot {
        connection_epoch,
        generation: publication.generation,
        active_output: active_output.filter(|&output| shown(output)),
        statuses: publication
            .output_statuses
            .iter()
            .filter(|status| shown(status.output))
            .map(|status| ShellOutputStatus {
                output: status.output,
                focus_bits: status.focus_bits,
                layout: status.layout.clone(),
            })
            .collect(),
        indicators: publication
            .indicators
            .iter()
            .filter(|indicator| shown(indicator.output))
            .map(|indicator| ShellIndicator {
                output: indicator.output,
                indicator: indicator.indicator,
                // Identities are allocated from one, so zero is free to mean
                // "not activatable" and can never collide with a real action.
                action: indicator.action.map_or(0, sophia_protocol::WmActionId::raw),
                slot: indicator.slot,
                state_bits: indicator.state_bits,
                label: indicator.label.clone(),
            })
            .collect(),
    }
}
