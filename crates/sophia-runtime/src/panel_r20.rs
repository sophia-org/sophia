//! The paired bar at draft shell revision 20 (`docs/sophia-shell-r20.md`), as
//! far as Runtime serves it: the larger limits and commits, and the pointer
//! permissions. The SDK owns the encoding and its checks.
use sophia_protocol::ContentLimits;

/// The words of `ContentRenderBundle::target_flags`. They exist in every
/// build. The negotiated path checks them against the SDK below.
pub mod content_target_flags {
    pub const HOVER: u32 = 1;
    pub const PRESS: u32 = 2;
    pub const STEPS_VERTICAL: u32 = 4;
    pub const STEPS_HORIZONTAL: u32 = 8;
    pub const DRAG_X: u32 = 16;
    pub const DRAG_Y: u32 = 32;

    #[cfg(feature = "experimental-target-pointer")]
    const _: () = {
        use sophia_protocol::shell_r20::pointer as sdk;
        assert!(
            HOVER == sdk::HOVER
                && PRESS == sdk::PRESS
                && STEPS_VERTICAL == sdk::STEPS_VERTICAL
                && STEPS_HORIZONTAL == sdk::STEPS_HORIZONTAL
                && DRAG_X == sdk::DRAG_X
                && DRAG_Y == sdk::DRAG_Y
        );
    };
}

/// Revision 19's ceilings, or revision 20's where it is compiled in. Stores do
/// not know the revision. Negotiation refuses the larger limits at 19.
pub(crate) fn limits_valid(limits: &ContentLimits) -> bool {
    #[cfg(feature = "experimental-target-pointer")]
    if encode_limits(limits.grant.connection_epoch, limits, 0, Default::default()).is_ok() {
        return true;
    }
    limits.validate().is_ok()
}

/// The pointer permissions of one connection. None implies another. This is
/// the only source of the pointer fields in Limits, of the flags a commit may
/// carry and of the steps and rate of a drag.
#[cfg(feature = "experimental-target-pointer")]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ContentPointerPermissions {
    pub hover: bool,
    pub press: bool,
    pub drag: bool,
}

#[cfg(feature = "experimental-target-pointer")]
impl ContentPointerPermissions {
    /// The last step on each axis of a drag.
    pub const fn drag_axis_steps(self) -> u16 {
        if self.drag { 256 } else { 0 }
    }

    /// How often the position of a drag may be sent, in thousandths of a hertz.
    pub const fn drag_max_rate_millihz(self) -> u32 {
        if self.drag { 60_000 } else { 0 }
    }
}

#[cfg(feature = "experimental-target-pointer")]
pub(crate) fn r20_limits(
    limits: &ContentLimits,
    pointer: ContentPointerPermissions,
) -> sophia_protocol::shell_r20::Limits {
    sophia_protocol::shell_r20::Limits {
        base: limits.clone(),
        hover_granted: pointer.hover,
        press_granted: pointer.press,
        drag_granted: pointer.drag,
        drag_axis_steps: pointer.drag_axis_steps().into(),
        drag_max_rate_millihz: pointer.drag_max_rate_millihz(),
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
    capabilities: u64,
    pointer: ContentPointerPermissions,
) -> Result<Vec<u8>, sophia_protocol::shell_files::ShellFilePayloadError> {
    use sophia_protocol::shell_files::{ShellFileHeader, ShellFileKind};
    r20_limits(limits, pointer).encode(
        ShellFileHeader {
            kind: ShellFileKind::Limits,
            connection_epoch: epoch,
            submission_id: 0,
            sequence: 0,
        },
        capabilities & sophia_protocol::shell_r20::TARGET_POINTER,
    )
}

/// A count over this connection's own limit is the store's to refuse, as at
/// revision 19. The flags are those of the same rows. The SDK refuses one
/// whose permission is denied.
#[cfg(feature = "experimental-target-pointer")]
pub(crate) fn decode_commit(
    limits: &ContentLimits,
    pointer: ContentPointerPermissions,
    bytes: &[u8],
) -> Option<(sophia_protocol::shell_files::ShellFrameCommit, Vec<u32>)> {
    use sophia_protocol::shell_r20::commit;
    let mut limits = r20_limits(limits, pointer);
    limits.base.max_candidate_targets = commit::MAX_TARGETS as u32;
    let (mut frame, targets) = commit::decode_commit(&limits, bytes).ok()?;
    let flags;
    (frame.candidate.targets, flags) = targets.into_iter().unzip();
    Some((frame, flags))
}

/// The body of an `Action` of kind 4, which the revision 19 codec refuses.
#[cfg(feature = "experimental-target-pointer")]
pub(crate) fn encode_secondary_action(
    transaction: sophia_protocol::TransactionId,
    action: &sophia_protocol::ContentAction,
) -> Option<Vec<u8>> {
    use sophia_protocol::shell_files::{SHELL_FILE_HEADER_BYTES, ShellFileHeader, ShellFileKind};
    // The sender has already checked the permission.
    let press = ContentPointerPermissions {
        press: true,
        ..Default::default()
    };
    let limits = r20_limits(&ContentLimits::prototype(action.grant), press);
    let header = ShellFileHeader {
        kind: ShellFileKind::Action,
        connection_epoch: action.grant.connection_epoch,
        submission_id: 0,
        // The journal puts its own number on the body.
        sequence: 1,
    };
    let bytes =
        sophia_protocol::shell_r20::pointer::encode_action(header, &limits, transaction, action)
            .ok()?;
    Some(bytes[SHELL_FILE_HEADER_BYTES..].to_vec())
}
