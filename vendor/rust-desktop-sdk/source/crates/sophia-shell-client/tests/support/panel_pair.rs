use super::*;
use sophia_shell_protocol::{shell_files::*, *};

const BAR: Binding = Binding {
    prefix: *b"SP1",
    grant: ContentGrant {
        connection_epoch: 41,
        content_grant_epoch: 42,
    },
    channel: 43,
    allocation: ContentAllocationId {
        id: 1,
        generation: 1,
    },
    output: ContentOutputId {
        id: 8,
        generation: 3,
    },
    width: 1920,
    height: 24,
};
const CHILD: Binding = Binding {
    allocation: ContentAllocationId {
        id: 2,
        generation: 1,
    },
    width: 340,
    height: 280,
    ..BAR
};
const A: ContentResourceId = ContentResourceId {
    id: 1,
    generation: 1,
};
const B: ContentResourceId = ContentResourceId {
    id: 3,
    generation: 1,
};

fn allocation(b: Binding) -> ContentAllocationResult {
    let child = b.allocation != BAR.allocation;
    ContentAllocationResult {
        grant: b.grant,
        allocation_request_id: b.allocation.id,
        status: 1,
        reason: 0,
        output: b.output,
        allocation: b.allocation,
        parent: if child {
            BAR.allocation
        } else {
            ContentAllocationId::default()
        },
        scale_generation: 1,
        logical: ContentLogicalRect {
            x: 0,
            y: 0,
            width: b.width,
            height: b.height,
        },
        pixel: ContentPixelRect {
            x: 0,
            y: 0,
            width: b.width,
            height: b.height,
        },
        scale_numerator: 1,
        scale_denominator: 1,
        allowed_reservation_extent: if child { 0 } else { 24 },
        margins: ContentMargins::default(),
        acknowledged_anchor: if child {
            ContentPixelRect {
                x: 12,
                y: 0,
                width: 20,
                height: 24,
            }
        } else {
            ContentPixelRect::default()
        },
    }
}
fn pair() -> Pair {
    Pair::new(
        &allocation(BAR),
        Box::new(ContentLimits::prototype(BAR.grant)),
    )
    .unwrap()
}

#[test]
fn shared_vectors_and_exact_discovery() {
    let f = CHILD.frame(2, B);
    let mut rows = include_str!("../../../../spec/golden/sophia-shell-pull-popout-v1.tsv").lines();
    for bytes in [
        discovery(BAR, CHILD, 5),
        f.offer(5),
        f.request(12),
        f.release(14),
    ] {
        let (name, hex) = rows.next().unwrap().split_once('\t').unwrap();
        assert_eq!(&bytes[..4], name.as_bytes());
        let expected: Vec<_> = hex
            .as_bytes()
            .chunks_exact(2)
            .map(|b| u8::from_str_radix(std::str::from_utf8(b).unwrap(), 16).unwrap())
            .collect();
        assert_eq!(bytes, expected);
    }
    assert!(rows.next().is_none());
    let mut p = pair();
    let a = allocation(CHILD);
    p.validate(&a).unwrap();
    for mut bad in [a.clone(), a.clone(), a.clone(), a.clone()]
        .into_iter()
        .enumerate()
    {
        match bad.0 {
            0 => bad.1.output.generation += 1,
            1 => bad.1.parent.id += 1,
            2 => bad.1.pixel.width = 1025,
            _ => bad.1.scale_generation += 1,
        }
        assert!(p.validate(&bad.1).is_err());
    }
    p.limits.max_popout_extent_px = 339;
    assert!(p.validate(&a).is_err());
    p.limits.max_popout_extent_px = 340;
    p.validate(&a).unwrap();
    p.child = Some(a);
    p.read = Some(Tag(1));
    let live = Binding { channel: 42, ..BAR };
    let bytes = discovery(live, CHILD, 5);
    for i in 0..bytes.len() {
        let mut bad = bytes.clone();
        bad[i] ^= 1;
        assert!(p.discovered(live, 5, &Reply::Read(bad)).is_err());
        assert!(p.ready().is_none());
    }
    assert!(
        p.discovered(live, 5, &Reply::Read(live.discovery(5)))
            .is_err()
    );
    p.discovered(live, 5, &Reply::Read(bytes)).unwrap();
    assert_eq!(p.ready().unwrap().allocation, CHILD.allocation);
}

fn scene(two: bool) -> ShellFrameCommit {
    let mut candidate = ContentCandidate {
        grant: BAR.grant,
        candidate_generation: 1,
        output: BAR.output,
        facts_generation: 5,
        pacing_permit: 1,
        interaction_generation: 1,
        surfaces: vec![],
        placements: vec![],
        targets: vec![],
    };
    for (i, (b, resource)) in
        [(BAR, A), (CHILD, B)]
            .into_iter()
            .enumerate()
            .take(if two { 2 } else { 1 })
    {
        let a = allocation(b);
        candidate.surfaces.push(ContentSurface {
            allocation: b.allocation,
            role: i as u16 + 1,
            edge: 1,
            scale_generation: 1,
            margins: a.margins,
            reservation_extent: a.allowed_reservation_extent,
            parent_surface_index: if i == 0 { u16::MAX } else { 0 },
            anchor_parent_rect: a.acknowledged_anchor,
        });
        candidate.placements.push(ContentPlacement {
            resource,
            surface_index: i as u16,
            destination_x_px: 0,
            destination_y_px: 0,
        });
    }
    ShellFrameCommit {
        transaction: TransactionId::from_raw(10),
        candidate,
        image: None,
        retire: None,
    }
}

#[test]
fn exact_codec_keeps_ordinary_single_surface() {
    let h = ShellFileHeader {
        kind: ShellFileKind::FrameCommit,
        connection_epoch: 41,
        submission_id: 1,
        sequence: 0,
    };
    let record = ShellFrameRecord::Commit(scene(true));
    let bytes = encode_panel_frame_record(h, &record, 13).unwrap();
    let decode = |b: &[u8]| decode_panel_frame_record(b, ShellFileClass::Candidate, 13, 8192);
    assert_eq!(decode(&bytes).unwrap(), record);
    assert!(encode_shell_frame_record(h, &record, 13).is_err());
    assert!(decode_shell_frame_record(&bytes, ShellFileClass::Candidate, 13, 8192).is_err());
    for n in 0..bytes.len() {
        assert!(decode(&bytes[..n]).is_err());
    }
    for i in 0..6 {
        let mut c = scene(true);
        match i {
            0 => c.candidate.placements.swap(0, 1),
            1 => c.candidate.surfaces[1].parent_surface_index = 1,
            2 => c.candidate.surfaces[1].edge = 2,
            3 => c.candidate.placements[1].destination_y_px = 1,
            4 => c.candidate.placements[1].resource = A,
            _ => c.candidate.surfaces[1].allocation = BAR.allocation,
        }
        assert!(encode_panel_frame_record(h, &ShellFrameRecord::Commit(c), 13).is_err());
    }
}
fn outcome(n: u64, kind: u16) -> Inbound {
    Inbound::Frame(ShellFrameRecord::Outcome {
        transaction: TransactionId::from_raw(10),
        outcome: ContentCandidateOutcome {
            grant: BAR.grant,
            candidate_generation: n,
            output: BAR.output,
            kind,
            reason: 0,
            presentation_epoch: n,
            work_area_generation: 1,
            wm_commit_generation: 1,
        },
        stream_id: 1,
        allocation: BAR.allocation,
        facts_generation: 5,
        credit_expires_msec: 50,
    })
}
#[test]
fn dismissal_preserves_retire_until_presented_then_reuse() {
    let mut p = pair();
    p.child = Some(allocation(CHILD));
    for (r, b) in [(A, BAR), (B, CHILD)] {
        p.offered(r, b.allocation, r == B);
        p.status(true).unwrap();
    }
    let mut show = scene(true);
    assert!(!p.allows(BAR, 5, &show));
    p.stage(&ShellFrameRecord::Commit(scene(false)));
    p.cancel();
    p.commit();
    assert!(p.pending.is_none());
    p.stage(&ShellFrameRecord::Commit(scene(false)));
    p.commit();
    p.observe(BAR, 5, &outcome(1, 2)).unwrap();
    show.candidate.candidate_generation = 2;
    assert!(p.allows(BAR, 5, &show));
    p.stage(&ShellFrameRecord::Commit(show.clone()));
    p.commit();
    p.observe(BAR, 5, &outcome(2, 2)).unwrap();
    p.dismiss(CHILD.allocation).unwrap();
    assert!(!p.allows(BAR, 5, &show));
    let mut hide = scene(false);
    hide.candidate.candidate_generation = 3;
    assert!(!p.allows(BAR, 5, &hide));
    hide.retire = Some(ShellFrameRetire {
        transaction: TransactionId::from_raw(11),
        resource: B,
    });
    assert!(p.allows(BAR, 5, &hide));
    p.stage(&ShellFrameRecord::Commit(hide.clone()));
    p.commit();
    p.observe(BAR, 5, &outcome(3, 3)).unwrap();
    assert_eq!(p.shown[1], Some(B));
    hide.candidate.candidate_generation = 4;
    p.stage(&ShellFrameRecord::Commit(hide));
    p.commit();
    p.observe(BAR, 5, &outcome(4, 2)).unwrap();
    assert_eq!(p.shown, [Some(A), None]);
    let next = ContentResourceId { generation: 2, ..B };
    assert!(!p.available(next, true));
    p.observe(
        BAR,
        5,
        &Inbound::Content(
            TransactionId::from_raw(11),
            ShellContentRecord::ResourceReleased(ContentResourceReleased {
                grant: BAR.grant,
                resource: B,
                reason: 0,
            }),
        ),
    )
    .unwrap();
    assert!(p.validate(&allocation(CHILD)).is_err());
    let mut new = allocation(CHILD);
    new.allocation.generation += 1;
    p.validate(&new).unwrap();
    assert!(!p.available(next, false));
    assert!(p.available(next, true));
    p.offered(next, new.allocation, true);
    p.status(false).unwrap();
    assert!(!p.available(next, true));
    assert!(p.available(ContentResourceId { generation: 3, ..B }, true));
}

#[test]
fn first_use_ids_rise_across_sites_even_after_cancellation() {
    let mut p = pair();
    for (resource, allocation, popout) in [(A, BAR.allocation, false), (B, CHILD.allocation, true)]
    {
        assert!(p.available(resource, popout));
        p.offered(resource, allocation, popout);
        p.status(false).unwrap();
    }
    assert!(!p.available(
        ContentResourceId {
            id: 2,
            generation: 1
        },
        false
    ));
    assert!(p.available(
        ContentResourceId {
            id: 4,
            generation: 1
        },
        false
    ));
    let next = ContentResourceId { generation: 2, ..A };
    assert!(p.available(next, false));
    assert!(!p.available(next, true));
    assert!(!p.available(ContentResourceId { generation: 3, ..A }, false));
}
