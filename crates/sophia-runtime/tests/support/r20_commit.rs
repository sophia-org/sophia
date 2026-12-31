//! The bar's commit at draft revision 20, from its bytes to the store's check.
use super::*;
use crate::r20_test_frame::{GRANT, allows, commit, flagged, raised};
use sophia_protocol::shell_r20::Limits;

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
    let mut files = files(raised(), 20).unwrap();
    for bits in 0..8 {
        files.pointer_permissions = crate::r20_test_frame::permissions(bits);
        // The last word is a flag that does not exist.
        for flags in 0..=64 {
            let decoded = files.decode(&flagged(flags), ShellFileKind::FrameCommit);
            let allowed = allows(files.pointer_permissions, flags);
            assert_eq!(decoded.is_ok(), allowed, "{bits} {flags}");
        }
    }
}
