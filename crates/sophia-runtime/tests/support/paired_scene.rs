//! The scene validator gets its predecessor from the last presentation.
//! These tests supply that receipt and exercise the admission step alone.
use super::*;

fn rid(id: u64) -> ContentResourceId {
    ContentResourceId { id, generation: 1 }
}
const GRANT: ContentGrant = ContentGrant {
    connection_epoch: 17,
    content_grant_epoch: 11,
};

fn scene(pictures: &[u64], retire: Option<u64>) -> ContentFrameCommit {
    let mut surfaces = Vec::new();
    let mut placements = Vec::new();
    for (i, &id) in pictures.iter().enumerate() {
        surfaces.push(ContentSurface {
            allocation: ContentAllocationId {
                id: i as u64 + 1,
                generation: 1,
            },
            scale_generation: 2,
            role: i as u16 + 1,
            edge: 1,
            margins: ContentMargins::default(),
            reservation_extent: if i == 0 { 24 } else { 0 },
            parent_surface_index: if i == 0 { u16::MAX } else { 0 },
            anchor_parent_rect: ContentPixelRect::default(),
        });
        placements.push(ContentPlacement {
            resource: rid(id),
            surface_index: i as u16,
            destination_x_px: 0,
            destination_y_px: 0,
        });
    }
    ContentFrameCommit {
        transaction: TransactionId::from_raw(20),
        target_flags: Vec::new(),
        scene: ContentCandidate {
            grant: GRANT,
            candidate_generation: 14,
            output: ContentOutputId {
                id: 9,
                generation: 3,
            },
            facts_generation: 4,
            pacing_permit: 1,
            interaction_generation: 5,
            surfaces,
            placements,
            targets: Vec::new(),
        },
        image: None,
        retire: retire.map(|id| ContentRetireOnPresent {
            retire_transaction: TransactionId::from_raw(21),
            resource: rid(id),
        }),
    }
}

fn store() -> ContentCandidateStore {
    ContentCandidateStore::new(ContentLimits::prototype(GRANT)).unwrap()
}

#[test]
fn one_picture_changes_only_on_the_negotiated_stream() {
    use ContentCandidateError::{Malformed, Stale};
    let mut owner = store();
    let open = scene(&[1, 2], None);
    assert_eq!(owner.validate_frame_scene(&open), Err(Malformed));
    owner.enable_retained_popout();
    assert_eq!(owner.validate_frame_scene(&open), Err(Stale));
    owner.validate_frame_scene(&scene(&[1], None)).unwrap();
    owner.streams.shown = Some([Some(rid(1)), None]);
    owner.validate_frame_scene(&open).unwrap();
    let mut extra_flag = scene(&[1, 2], None);
    extra_flag.target_flags.push(0);
    assert_eq!(owner.validate_frame_scene(&extra_flag), Err(Malformed));
    owner.streams.shown = Some([Some(rid(1)), Some(rid(2))]);
    for (ids, retire) in [([1, 3], 2), ([3, 2], 1)] {
        owner
            .validate_frame_scene(&scene(&ids, Some(retire)))
            .unwrap();
        assert_eq!(
            owner.validate_frame_scene(&scene(&ids, Some(3 - retire))),
            Err(Stale)
        );
    }
    assert_eq!(
        owner.validate_frame_scene(&scene(&[3, 4], Some(1))),
        Err(Stale)
    );
    let mut reversed = scene(&[1, 3], Some(2));
    reversed.scene.placements.reverse();
    assert_eq!(owner.validate_frame_scene(&reversed), Err(Malformed));
    assert_eq!(owner.streams.shown, Some([Some(rid(1)), Some(rid(2))]));
}

#[test]
fn hide_retires_only_the_previously_shown_child() {
    let mut owner = store();
    owner.enable_retained_popout();
    owner.streams.shown = Some([Some(rid(1)), Some(rid(2))]);
    for invalid in [
        scene(&[1], None),
        scene(&[1], Some(1)),
        scene(&[1], Some(3)),
        scene(&[3], Some(2)),
    ] {
        assert_eq!(
            owner.validate_frame_scene(&invalid),
            Err(ContentCandidateError::Stale)
        );
    }
    let hide = scene(&[1], Some(2));
    owner.validate_frame_scene(&hide).unwrap();
    // A rejected hide changes no predecessor. Only presentation clears it.
    owner.validate_frame_scene(&hide).unwrap();
    owner.streams.shown = Some([Some(rid(1)), None]);
    assert_eq!(
        owner.validate_frame_scene(&hide),
        Err(ContentCandidateError::Stale)
    );
    owner.validate_frame_scene(&scene(&[1, 4], None)).unwrap();
}
