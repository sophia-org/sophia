//! A bar's commit at draft revision 20, and which flags a permission allows.
use crate::ContentPointerPermissions;
use sophia_protocol::shell_files::*;
use sophia_protocol::shell_r20::{Limits, TARGET_POINTER, commit::encode_commit};
use sophia_protocol::*;

pub const GRANT: ContentGrant = ContentGrant {
    connection_epoch: 1,
    content_grant_epoch: 1,
};

pub fn raised() -> ContentLimits {
    let mut limits = ContentLimits::prototype(GRANT);
    limits.max_candidate_targets = 128;
    limits.max_popout_extent_px = 2048;
    limits
}

pub fn commit(granted: &Limits, count: u64, flags: u32) -> Vec<u8> {
    let rect = |x, width, height| ContentPixelRect {
        x,
        y: 0,
        width,
        height,
    };
    let frame = ShellFrameCommit {
        transaction: TransactionId::from_raw(10),
        candidate: ContentCandidate {
            grant: GRANT,
            candidate_generation: 1,
            output: ContentOutputId {
                id: 8,
                generation: 3,
            },
            facts_generation: 5,
            pacing_permit: 1,
            interaction_generation: 1,
            surfaces: vec![ContentSurface {
                allocation: ContentAllocationId {
                    id: 1,
                    generation: 4,
                },
                scale_generation: 1,
                role: 1,
                edge: 1,
                margins: ContentMargins::default(),
                reservation_extent: 0,
                parent_surface_index: u16::MAX,
                anchor_parent_rect: rect(0, 0, 0),
            }],
            placements: vec![ContentPlacement {
                resource: ContentResourceId {
                    id: 6,
                    generation: 1,
                },
                surface_index: 0,
                destination_x_px: 0,
                destination_y_px: 0,
            }],
            targets: vec![],
        },
        image: None,
        retire: None,
    };
    let target = |i: u64| ContentTarget {
        surface_index: 0,
        action_kind: 1,
        target_id: i + 1,
        target_generation: 2,
        action_id: i + 100,
        bounds_px: rect(i as i32 * 4, 4, 5),
    };
    let targets: Vec<_> = (0..count).map(|i| (target(i), flags)).collect();
    let header = ShellFileHeader {
        kind: ShellFileKind::FrameCommit,
        connection_epoch: 1,
        submission_id: 9,
        sequence: 0,
    };
    encode_commit(header, granted, &frame, &targets).unwrap()
}

/// The eight combinations of hover, press and drag.
pub fn permissions(bits: u8) -> ContentPointerPermissions {
    ContentPointerPermissions {
        hover: bits & 1 != 0,
        press: bits & 2 != 0,
        drag: bits & 4 != 0,
    }
}

/// The contract's table of flags, written out again and not taken from the SDK.
pub fn allows(granted: ContentPointerPermissions, flags: u32) -> bool {
    let (hover, press, steps, drag) = (flags & 1, flags & 2, flags & 12, flags & 48);
    flags < 64
        && (hover == 0 || granted.hover)
        && (press == 0 && steps == 0 || granted.press)
        && (drag == 0 || granted.drag && press != 0)
}

/// A commit whose one target has these flags, also when no client may send it.
pub fn flagged(flags: u32) -> Vec<u8> {
    let all = permissions(7);
    let bytes = crate::panel_r20::encode_limits(1, &raised(), TARGET_POINTER, all).unwrap();
    let granted = Limits::decode(&bytes, TARGET_POINTER).unwrap();
    let mut bytes = commit(&granted, 1, 0);
    let hover = commit(&granted, 1, 1);
    let at = (0..bytes.len()).find(|&i| bytes[i] != hover[i]).unwrap();
    bytes[at..at + 4].copy_from_slice(&flags.to_le_bytes());
    bytes
}
