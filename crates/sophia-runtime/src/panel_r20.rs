//! The paired bar at draft shell revision 20 (`docs/sophia-shell-r20.md`), as
//! far as Runtime serves it: the larger limits and commits, with every added
//! permission denied. The SDK owns the encoding and its checks.
use sophia_protocol::ContentLimits;

/// Revision 19's ceilings, or revision 20's where it is compiled in. Stores do
/// not know the revision. Negotiation refuses the larger limits at 19.
pub(crate) fn limits_valid(limits: &ContentLimits) -> bool {
    #[cfg(feature = "experimental-target-pointer")]
    if encode_limits(limits.grant.connection_epoch, limits).is_ok() {
        return true;
    }
    limits.validate().is_ok()
}

#[cfg(feature = "experimental-target-pointer")]
fn denied(limits: &ContentLimits) -> sophia_protocol::shell_r20::Limits {
    sophia_protocol::shell_r20::Limits {
        base: limits.clone(),
        hover_granted: false,
        press_granted: false,
        drag_granted: false,
        drag_axis_steps: 0,
        drag_max_rate_millihz: 0,
        max_overlays: 0,
        max_overlay_extent_px: 0,
        max_overlay_bytes: 0,
        overlay_lifetime_ms: 0,
    }
}

#[cfg(feature = "experimental-target-pointer")]
pub(crate) fn encode_limits(
    epoch: u64,
    limits: &ContentLimits,
) -> Result<Vec<u8>, sophia_protocol::shell_files::ShellFilePayloadError> {
    use sophia_protocol::shell_files::{ShellFileHeader, ShellFileKind};
    denied(limits).encode(
        ShellFileHeader {
            kind: ShellFileKind::Limits,
            connection_epoch: epoch,
            submission_id: 0,
            sequence: 0,
        },
        0,
    )
}

/// A count over this connection's own limit is the store's to refuse, as at
/// revision 19. Flags are all zero: no permission is granted, so the SDK
/// refuses any other row.
#[cfg(feature = "experimental-target-pointer")]
pub(crate) fn decode_commit(
    limits: &ContentLimits,
    bytes: &[u8],
) -> Option<sophia_protocol::shell_files::ShellFrameCommit> {
    use sophia_protocol::shell_r20::commit;
    let mut limits = denied(limits);
    limits.base.max_candidate_targets = commit::MAX_TARGETS as u32;
    let (mut frame, targets) = commit::decode_commit(&limits, bytes).ok()?;
    if targets.iter().any(|(_, flags)| *flags != 0) {
        return None;
    }
    frame.candidate.targets = targets.into_iter().map(|(target, _)| target).collect();
    Some(frame)
}
