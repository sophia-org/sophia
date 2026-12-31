//! `FrameCommit` at draft shell revision 20: the rows of the pinned scene table
//! that have no overlay, then refusals the table does not list. The C SDK runs
//! the same cases in `src/tests/shell_r20_commit_test.c`.
#![cfg(feature = "experimental-shell-r20")]
use sophia_shell_protocol::shell_files::*;
use sophia_shell_protocol::shell_r20::Limits;
use sophia_shell_protocol::shell_r20::commit::*;
use sophia_shell_protocol::*;

const H: usize = SHELL_FILE_HEADER_BYTES;
const ROW: usize = 48;
const GRANT: ContentGrant = ContentGrant {
    connection_epoch: 41,
    content_grant_epoch: 42,
};
const HEADER: ShellFileHeader = ShellFileHeader {
    kind: ShellFileKind::FrameCommit,
    connection_epoch: 41,
    submission_id: 9,
    sequence: 0,
};

fn limits(targets: u32, pointer: bool) -> Limits {
    let mut base = ContentLimits::prototype(GRANT);
    base.max_candidate_targets = targets;
    Limits {
        base,
        hover_granted: pointer,
        press_granted: pointer,
        drag_granted: pointer,
        drag_axis_steps: 0,
        drag_max_rate_millihz: 0,
        max_overlays: 0,
        max_overlay_extent_px: 0,
        max_overlay_bytes: 0,
        overlay_lifetime_ms: 0,
    }
}

fn scene(surfaces: u16, retire: bool) -> ShellFrameCommit {
    let row = |i: u16| ContentSurface {
        allocation: ContentAllocationId {
            id: u64::from(i) + 1,
            generation: u64::from(i) + 4,
        },
        scale_generation: 1,
        role: i + 1,
        edge: 1,
        margins: ContentMargins::default(),
        reservation_extent: 0,
        parent_surface_index: if i == 0 { u16::MAX } else { 0 },
        anchor_parent_rect: ContentPixelRect {
            x: 0,
            y: 0,
            width: 24 * u32::from(i),
            height: 24 * u32::from(i),
        },
    };
    let placement = |i: u16| ContentPlacement {
        resource: ContentResourceId {
            id: u64::from(i) + 6,
            generation: 1,
        },
        surface_index: i,
        destination_x_px: 0,
        destination_y_px: 0,
    };
    ShellFrameCommit {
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
            surfaces: (0..surfaces).map(row).collect(),
            placements: (0..surfaces).map(placement).collect(),
            targets: vec![],
        },
        image: None,
        retire: retire.then_some(ShellFrameRetire {
            transaction: TransactionId::from_raw(2),
            resource: ContentResourceId {
                id: 5,
                generation: 3,
            },
        }),
    }
}

/// Spread over the surfaces. With `pointer`, every allowed flag set in turn.
fn targets(count: u32, surfaces: u32, pointer: bool) -> Vec<(ContentTarget, u32)> {
    let sets = [0, 1, 2, 3, 6, 15, 19, 50];
    (0..count)
        .map(|i| {
            let target = ContentTarget {
                surface_index: (i % surfaces) as u16,
                action_kind: 1,
                target_id: u64::from(i) + 1,
                target_generation: 2,
                action_id: u64::from(i) + 100,
                bounds_px: ContentPixelRect {
                    x: i as i32,
                    y: 3,
                    width: 4,
                    height: 5,
                },
            };
            (target, if pointer { sets[i as usize % 8] } else { 0 })
        })
        .collect()
}

fn put(bytes: &mut [u8], at: usize, value: usize, size: usize) {
    bytes[at..at + size].copy_from_slice(&value.to_le_bytes()[..size]);
}

fn old_decode(bytes: &[u8]) -> Result<ShellFrameRecord, ShellFilePayloadError> {
    decode_panel_frame_record(bytes, ShellFileClass::Candidate, SHELL_FRAME_REVISION, 8192)
}

fn verdict<T>(result: Result<T, CommitError>) -> &'static str {
    match result {
        Ok(_) => "accept",
        Err(CommitError::OverLimits) => "over-limits",
        Err(CommitError::Record(_)) => "malformed",
    }
}

#[test]
fn every_scene_row_without_an_overlay() {
    let mut rows = 0;
    for line in include_str!("../../../spec/golden/sophia-shell-r20-scene.tsv").lines() {
        let f: Vec<_> = line.split('\t').collect();
        if line.starts_with('#') || f[4] == "3" {
            continue;
        }
        rows += 1;
        let n = |i: usize| f[i].parse::<u32>().unwrap();
        let (most, surfaces, count, scene_bytes) = (n(3), n(4), n(6), n(7) as usize);
        assert_eq!(f[4], f[5]);
        let pointer = f[2] == "0x40000000";
        let (limits, room) = (limits(most, pointer), limits(128, pointer));
        let commit = scene(surfaces as u16, false);
        let sent = targets(count, surfaces, pointer);
        if f[1] == "19" {
            // The revision 19 codec stops at 64.
            let bytes = encode_commit(HEADER, &room, &commit, &sent).unwrap();
            assert_eq!(old_decode(&bytes).is_ok(), f[8] == "accept", "{line}");
            continue;
        }
        assert_eq!(
            verdict(encode_commit(HEADER, &limits, &commit, &sent)),
            f[8],
            "{line}"
        );
        let fits = &sent[..sent.len().min(MAX_TARGETS)];
        let mut bytes = encode_commit(HEADER, &room, &commit, fits).unwrap();
        if count > 128 {
            // One row more than the most, put in by hand.
            bytes.extend_from_within(bytes.len() - ROW..);
            let size = bytes.len();
            put(&mut bytes, 0, size, 4);
            put(&mut bytes, H + 8, scene_bytes, 4);
            put(&mut bytes, H + 16 + 68, count as usize, 2);
        }
        assert_eq!(bytes[H + 8..H + 12], (scene_bytes as u32).to_le_bytes());
        assert_eq!(bytes.len(), H + 16 + scene_bytes, "{line}");
        let decoded = decode_commit(&limits, &bytes);
        if f[8] == "accept" {
            assert_eq!(decoded, Ok((commit, sent)), "{line}");
        } else {
            assert_eq!(verdict(decoded), f[8], "{line}");
        }
    }
    assert_eq!(rows, 8);
}

/// The C SDK's test expects the same number for the same scene.
fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(*b)).wrapping_mul(0x100_0000_01b3)
    })
}

#[test]
fn malformed_commits_are_refused() {
    let (granted, denied) = (limits(128, true), limits(128, false));
    let commit = scene(2, true);
    let mut sent = targets(128, 2, true);
    let bytes = encode_commit(HEADER, &granted, &commit, &sent).unwrap();
    assert_eq!(bytes.len(), 6480);
    assert_eq!(fnv(&bytes), 0xc38d_27f9_f4e4_9865);
    // The predecessor stays behind the targets.
    assert_eq!(
        decode_commit(&granted, &bytes),
        Ok((commit.clone(), sent.clone()))
    );
    let refused = |bytes: &[u8]| verdict(decode_commit(&granted, bytes)) == "malformed";
    // A flag whose permission is denied, one that no revision knows, and a
    // target on a surface that the scene does not have.
    assert_eq!(
        verdict(encode_commit(HEADER, &denied, &commit, &sent)),
        "malformed"
    );
    assert_eq!(verdict(decode_commit(&denied, &bytes)), "malformed");
    let rows = H + 16 + 72 + 2 * 96;
    for (at, value) in [(rows + 127 * ROW + 44, 64), (rows, 2)] {
        let mut changed = bytes.clone();
        changed[at] = value;
        assert!(refused(&changed));
    }
    sent[0].0.surface_index = 2;
    assert!(encode_commit(HEADER, &granted, &commit, &sent).is_err());
    sent[0].0.surface_index = 0;
    // Counts and sizes that do not agree.
    for (at, value) in [
        (0, 6479),
        (H + 8, 6407),
        (H + 80, 1),
        (H + 80, 3),
        (H + 82, 1),
        (H + 84, 127),
        (H + 84, 129),
        (H + 12, 0),
        (H + 12, 3),
    ] {
        let mut changed = bytes.clone();
        put(&mut changed, at, value, 2);
        assert!(refused(&changed), "{at} = {value}");
    }
    for length in 0..bytes.len() {
        let mut changed = bytes[..length].to_vec();
        if length >= 4 {
            put(&mut changed, 0, length, 4);
        }
        assert!(refused(&changed), "{length}");
    }
    // The commit holds no targets of its own, and the old rules still apply.
    let mut wrong = scene(1, false);
    wrong.candidate.targets.push(sent[0].0.clone());
    assert!(encode_commit(HEADER, &granted, &wrong, &sent[..1]).is_err());
    let mut wrong = commit;
    wrong.candidate.surfaces[1].edge = 2;
    assert!(encode_commit(HEADER, &granted, &wrong, &sent[..1]).is_err());
}

#[test]
fn without_flags_the_bytes_are_those_of_revision_19() {
    let limits = limits(128, false);
    let sent = targets(64, 2, false);
    let commit = scene(2, true);
    let bytes = encode_commit(HEADER, &limits, &commit, &sent).unwrap();
    let mut old = commit;
    old.candidate.targets = sent.into_iter().map(|(target, _)| target).collect();
    let record = ShellFrameRecord::Commit(old);
    assert_eq!(
        encode_panel_frame_record(HEADER, &record, SHELL_FRAME_REVISION).unwrap(),
        bytes
    );
    let bare = scene(1, false);
    let bytes = encode_commit(HEADER, &limits, &bare, &[]).unwrap();
    assert_eq!(decode_commit(&limits, &bytes), Ok((bare, vec![])));
}
