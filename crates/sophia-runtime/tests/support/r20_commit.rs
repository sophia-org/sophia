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

/// The encoder refuses more targets than its own limit, so add the row here.
fn with_one_more(bytes: &[u8], next: u64) -> Vec<u8> {
    let granted = Limits::decode(
        &crate::panel_r20::encode_limits(1, &raised(), 0, Default::default()).unwrap(),
        0,
    )
    .unwrap();
    let rows = [1, 2, 3].map(|count| commit(&granted, count, 0));
    let row = rows[1].len() - rows[0].len();
    assert_eq!(rows[2].len() - rows[1].len(), row);
    let mut longer = bytes.to_vec();
    longer.extend_from_slice(&bytes[bytes.len() - row..]);
    // The counts and lengths before the rows are little endian 32-bit words.
    let first = rows[0].len() - row;
    for at in (0..first).step_by(4) {
        let word = |from: &[u8]| u32::from_le_bytes(from[at..at + 4].try_into().unwrap());
        let step = word(&rows[1]).wrapping_sub(word(&rows[0]));
        assert_eq!(word(&rows[2]).wrapping_sub(word(&rows[1])), step);
        longer[at..at + 4].copy_from_slice(&word(bytes).wrapping_add(step).to_le_bytes());
    }
    // The last row takes the identity and place that `commit` gives it.
    let model = commit(&granted, 2, 0);
    let (one, two) = (model[first..first + row].to_vec(), &model[first + row..]);
    let end = longer.len() - row;
    for at in (0..row).step_by(4) {
        let word = |from: &[u8]| u32::from_le_bytes(from[at..at + 4].try_into().unwrap());
        let step = word(two).wrapping_sub(word(&one));
        let value = word(&one).wrapping_add(step.wrapping_mul(next as u32));
        longer[end + at..end + at + 4].copy_from_slice(&value.to_le_bytes());
    }
    longer
}

#[test]
fn a_commit_with_129_targets_is_refused_on_the_wire_and_in_the_store() {
    let granted = Limits::decode(
        &crate::panel_r20::encode_limits(1, &raised(), 0, Default::default()).unwrap(),
        0,
    )
    .unwrap();
    let full = commit(&granted, 128, 0);
    // The builder must make what the encoder makes, or a refusal proves nothing.
    assert_eq!(with_one_more(&commit(&granted, 127, 0), 127), full);
    let mut files20 = files(raised(), 20).unwrap();
    let over = with_one_more(&full, 128);
    assert!(over.len() <= 8192, "the record limit must not be the cause");
    assert!(files20.decode(&over, ShellFileKind::FrameCommit).is_err());

    let (Some(inbound), _) = files20.decode(&full, ShellFileKind::FrameCommit).unwrap() else {
        panic!("no commit");
    };
    files20.inbound.push_back(inbound);
    files20
        .with_frame_commit(|input| {
            let mut input = input.take().unwrap();
            let store = crate::ContentCandidateStore::new(raised()).unwrap();
            assert_eq!(store.validate_frame_scene(&input), Ok(()));
            let mut extra = input.scene.targets[127].clone();
            extra.target_id += 1;
            extra.action_id += 1;
            extra.bounds_px.x += 4;
            input.scene.targets.push(extra);
            input.target_flags.push(0);
            assert_eq!(
                store.validate_frame_scene(&input),
                Err(crate::ContentCandidateError::Malformed)
            );
            Ok(crate::ContentFrameAdmission::Accepted { copy_job: None })
        })
        .unwrap();
}

/// A popout as large as its connection allows, then one pixel more on either
/// axis, on an output large enough that coverage is never the reason.
#[test]
fn a_popout_request_fits_at_its_extent_limit_and_not_one_pixel_past_it() {
    use crate::{ContentAllocationError, ContentAllocationSnapshot, ContentAllocationStore};
    use sophia_protocol::*;
    let output = ContentOutputId {
        id: 8,
        generation: 3,
    };
    let id = |id| ContentAllocationId { id, generation: 1 };
    let parent = id(1);
    for (limits, most) in [(ContentLimits::prototype(GRANT), 1024), (raised(), 2048)] {
        let mut store = ContentAllocationStore::new(limits).unwrap();
        let facts = ContentOutputFactsEntry {
            output,
            local_width: 8192,
            local_height: 4096,
            scale_numerator: 1,
            scale_denominator: 1,
            scale_generation: 1,
        };
        let tx = TransactionId::from_raw;
        store.publish_outputs(tx(1), 1, vec![facts]).unwrap();
        let bar = ContentAllocationRequest {
            grant: GRANT,
            output,
            allocation_request_id: 1,
            operation: 1,
            role: 1,
            edge: 1,
            prior: ContentAllocationId::default(),
            parent: ContentAllocationId::default(),
            parent_presentation_epoch: 0,
            anchor_parent_rect: ContentPixelRect::default(),
            desired_width: 8192,
            desired_height: 20,
            margins: ContentMargins::default(),
        };
        let granted =
            |r: &ContentAllocationRequest, allocation, y: u32| ContentAllocationSnapshot {
                native_opening: None,
                output,
                allocation,
                scale_generation: 1,
                scale_numerator: 1,
                scale_denominator: 1,
                role: r.role,
                edge: r.edge,
                margins: r.margins,
                logical: ContentLogicalRect {
                    x: 0,
                    y: y as i32,
                    width: r.desired_width,
                    height: r.desired_height,
                },
                pixel: ContentPixelRect {
                    x: 0,
                    y: y as i32,
                    width: r.desired_width,
                    height: r.desired_height,
                },
                parent: r.parent,
                anchor_parent_rect: r.anchor_parent_rect,
                allowed_reservation_extent: 0,
            };
        store.request(tx(2), bar.clone(), &[], 0).unwrap();
        let panel = granted(&bar, parent, 0);
        store.grant(1, panel.clone(), &[]).unwrap();
        let shown = [(parent, 7)];
        for (n, (width, height, fits)) in [
            (most + 1, 100, false),
            (100, most + 1, false),
            (most, 100, true),
            (100, most, true),
        ]
        .into_iter()
        .enumerate()
        {
            let n = n as u64 + 2;
            let request = ContentAllocationRequest {
                allocation_request_id: n,
                role: 2,
                parent,
                parent_presentation_epoch: 7,
                anchor_parent_rect: ContentPixelRect {
                    width: 20,
                    height: 20,
                    ..Default::default()
                },
                desired_width: width,
                desired_height: height,
                ..bar.clone()
            };
            store
                .request(tx(n + 1), request.clone(), &shown, n)
                .unwrap();
            let popout = granted(&request, id(n), 20);
            let result = store.grant(n, popout.clone(), &shown);
            if fits {
                assert_eq!(result, Ok(()), "{width}x{height}");
                assert_eq!(store.snapshots(), [panel.clone(), popout.clone()]);
                store
                    .invalidate(tx(n + 1), id(n), ContentReason::AllocationLost)
                    .unwrap();
            } else {
                assert_eq!(
                    result,
                    Err(ContentAllocationError::Budget),
                    "{width}x{height}"
                );
                assert_eq!(
                    store.snapshots(),
                    std::slice::from_ref(&panel),
                    "the bar keeps its place"
                );
                store.reject(n, ContentAllocationError::Budget).unwrap();
            }
        }
    }
}
