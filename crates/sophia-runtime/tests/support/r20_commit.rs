//! The bar's commit at draft revision 20, from its bytes to the store's check.
use super::*;
use sophia_protocol::shell_r20::{Limits, commit::encode_commit};
use sophia_protocol::*;

const GRANT: ContentGrant = ContentGrant {
    connection_epoch: 1,
    content_grant_epoch: 1,
};

fn raised() -> ContentLimits {
    let mut limits = ContentLimits::prototype(GRANT);
    limits.max_candidate_targets = 128;
    limits.max_popout_extent_px = 2048;
    limits
}

fn commit(granted: &Limits, count: u64, flags: u32) -> Vec<u8> {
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

fn files(limits: ContentLimits, revision: u16) -> Result<ShellFiles, Errno> {
    let bounds = JournalBounds {
        bytes: 65536,
        reserve_bytes: 512,
    };
    let mut files = ShellFiles::awaiting_negotiation(1, "bar", false, bounds, 100, Instant::now());
    files.complete_negotiation_with_image_revision(
        Some((vec![], limits)),
        0x3004_0783,
        revision,
    )?;
    Ok(files)
}

#[test]
fn a_whole_commit_of_128_targets_reaches_the_store_at_20_alone() {
    let mut granted = Limits::decode(
        &crate::panel_r20::encode_limits(1, &raised(), 0, Default::default()).unwrap(),
        0,
    )
    .unwrap();
    let store = |limits| crate::ContentCandidateStore::new(limits).unwrap();
    let mut files20 = files(raised(), 20).unwrap();
    for count in [0, 64, 65, 128] {
        let bytes = commit(&granted, count, 0);
        let (Some(inbound), _) = files20.decode(&bytes, ShellFileKind::FrameCommit).unwrap() else {
            panic!("no commit");
        };
        files20.inbound.push_back(inbound);
        let mut seen = None;
        files20
            .with_frame_commit(|input| {
                let input = input.take().unwrap();
                assert_eq!(input.target_flags, vec![0; count as usize]);
                seen = Some((
                    input
                        .scene
                        .targets
                        .iter()
                        .map(|t| t.target_id)
                        .collect::<Vec<_>>(),
                    store(raised()).validate_frame_scene(&input),
                    store(ContentLimits::prototype(GRANT)).validate_frame_scene(&input),
                ));
                Ok(crate::ContentFrameAdmission::Accepted { copy_job: None })
            })
            .unwrap();
        let (ids, large, small) = seen.unwrap();
        assert_eq!(ids, (1..=count).collect::<Vec<_>>());
        assert_eq!(large, Ok(()));
        // The connection's own limit decides, not the revision's ceiling.
        assert_eq!(small.is_ok(), count <= 64);
    }
    // Flags wait with their rows when the commit is deferred.
    let bytes = commit(&granted, 2, 0);
    let (Some(Inbound::FlaggedCommit(record, _)), _) =
        files20.decode(&bytes, ShellFileKind::FrameCommit).unwrap()
    else {
        panic!("no flagged commit");
    };
    files20
        .inbound
        .push_back(Inbound::FlaggedCommit(record, vec![1, 2]));
    for turn in 0..2 {
        files20
            .with_frame_commit(|input| {
                let waiting = input.as_ref().unwrap();
                assert_eq!(waiting.scene.targets.len(), 2, "turn {turn}");
                assert_eq!(waiting.target_flags, [1, 2], "turn {turn}");
                Ok(crate::ContentFrameAdmission::Deferred)
            })
            .unwrap();
    }
    // No permission is granted, so no flag may pass, even among plain rows.
    granted.hover_granted = true;
    let flagged = commit(&granted, 2, 1);
    assert!(
        files20
            .decode(&flagged, ShellFileKind::FrameCommit)
            .is_err()
    );

    let files19 = files(ContentLimits::prototype(GRANT), 19).unwrap();
    assert!(
        files19
            .decode(&commit(&granted, 64, 0), ShellFileKind::FrameCommit)
            .is_ok()
    );
    assert!(
        files19
            .decode(&commit(&granted, 65, 0), ShellFileKind::FrameCommit)
            .is_err()
    );
    assert!(matches!(files(raised(), 19), Err(Errno::EACCES)));
}

#[test]
fn a_flag_needs_its_own_permission() {
    use crate::content_target_flags::{DRAG_X, HOVER, PRESS, STEPS_VERTICAL};
    let all = crate::ContentPointerPermissions {
        hover: true,
        press: true,
        drag: true,
    };
    let bytes = crate::panel_r20::encode_limits(
        1,
        &raised(),
        sophia_protocol::shell_r20::TARGET_POINTER,
        all,
    )
    .unwrap();
    let granted = Limits::decode(&bytes, sophia_protocol::shell_r20::TARGET_POINTER).unwrap();
    let mut files = files(raised(), 20).unwrap();
    for bits in 0..8 {
        let (hover, press, drag) = (bits & 1 != 0, bits & 2 != 0, bits & 4 != 0);
        files.pointer_permissions = crate::ContentPointerPermissions { hover, press, drag };
        for (flags, allowed) in [
            (0, true),
            (HOVER, hover),
            (PRESS, press),
            (STEPS_VERTICAL, press),
            (PRESS | DRAG_X, press && drag),
        ] {
            let decoded = files.decode(&commit(&granted, 2, flags), ShellFileKind::FrameCommit);
            assert_eq!(decoded.is_ok(), allowed, "{bits} {flags}");
        }
    }
}
