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
    // Revision 20 allows 2048, and its Limits codec checks that.
    p.limits.max_popout_extent_px = 2048;
    let mut wide = a.clone();
    wide.pixel.width = 1500;
    p.validate(&wide).unwrap();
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

const NEXT: ContentResourceId = ContentResourceId {
    id: 4,
    generation: 1,
};
/// Bar A and popout B on screen, with NEXT accepted for the bar.
fn both_shown() -> Pair {
    let mut p = pair();
    p.child = Some(allocation(CHILD));
    for (r, b) in [(A, BAR), (B, CHILD), (NEXT, BAR)] {
        p.offered(r, b.allocation, r == B);
        p.status(true).unwrap();
    }
    p.shown = [Some(A), Some(B)];
    p
}
fn retire(resource: ContentResourceId) -> ContentResourceRetire {
    ContentResourceRetire {
        grant: BAR.grant,
        resource,
    }
}
fn intent(resource: ContentResourceId) -> Option<ShellFrameRetire> {
    Some(ShellFrameRetire {
        transaction: TransactionId::from_raw(11),
        resource,
    })
}
fn released(transaction: u64, resource: ContentResourceId, reason: u16) -> Inbound {
    Inbound::Content(
        TransactionId::from_raw(transaction),
        ShellContentRecord::ResourceReleased(ContentResourceReleased {
            grant: BAR.grant,
            resource,
            reason,
        }),
    )
}
fn next_bar() -> ShellFrameCommit {
    let mut c = scene(true);
    c.candidate.placements[0].resource = NEXT;
    c
}

#[test]
fn a_picture_in_use_is_not_retired() {
    let tx = TransactionId::from_raw(20);
    let mut p = both_shown();
    assert!(p.stage_retire(tx, &retire(A)).is_err());
    assert!(p.stage_retire(tx, &retire(B)).is_err());
    // A scene that is staged or pending holds its pictures and its predecessor.
    let mut c = next_bar();
    c.retire = intent(A);
    p.stage(&ShellFrameRecord::Commit(c));
    assert!(p.stage_retire(tx, &retire(NEXT)).is_err());
    p.commit();
    for r in [A, B, NEXT] {
        assert!(p.stage_retire(tx, &retire(r)).is_err());
    }
    // A rejected scene gives its new picture back.
    p.observe(BAR, 5, &outcome(1, 3)).unwrap();
    p.stage_retire(tx, &retire(NEXT)).unwrap();
}

#[test]
fn a_retiring_picture_is_spent_until_its_exact_release() {
    let tx = TransactionId::from_raw(20);
    let mut p = both_shown();
    let mut wrong = retire(NEXT);
    wrong.grant.content_grant_epoch += 1;
    assert!(p.stage_retire(tx, &wrong).is_err());
    assert!(p.allows(BAR, 5, &next_bar()));
    p.stage_retire(tx, &retire(NEXT)).unwrap();
    assert!(!p.allows(BAR, 5, &next_bar()));
    // A record that never reached the queue changes nothing.
    p.cancel();
    assert!(p.allows(BAR, 5, &next_bar()));
    p.stage_retire(tx, &retire(NEXT)).unwrap();
    p.commit();
    assert!(!p.allows(BAR, 5, &next_bar()));
    assert!(p.stage_retire(tx, &retire(NEXT)).is_err());
    let second = ContentResourceId {
        generation: 2,
        ..NEXT
    };
    for bad in [
        released(21, NEXT, 0),
        released(20, NEXT, 1),
        released(20, A, 0),
        released(20, second, 0),
    ] {
        assert!(p.observe(BAR, 5, &bad).is_err());
        assert!(!p.available(second, false));
    }
    p.observe(BAR, 5, &released(20, NEXT, 0)).unwrap();
    assert!(p.available(second, false));
    p.offered(second, BAR.allocation, false);
    p.status(true).unwrap();
    let mut c = next_bar();
    c.candidate.placements[0].resource = second;
    assert!(p.allows(BAR, 5, &c));
}

#[test]
fn a_scene_retires_only_the_picture_it_replaces() {
    let mut p = both_shown();
    for (resource, allowed) in [(A, true), (B, false), (NEXT, false)] {
        let mut c = next_bar();
        c.retire = intent(resource);
        assert_eq!(p.allows(BAR, 5, &c), allowed);
    }
    // Nothing changes here, so nothing can be retired.
    let mut same = scene(true);
    assert!(p.allows(BAR, 5, &same));
    same.retire = intent(A);
    assert!(!p.allows(BAR, 5, &same));
    // Retirement starts when the replacement is on screen, not before.
    let mut c = next_bar();
    c.retire = intent(A);
    p.stage(&ShellFrameRecord::Commit(c));
    p.commit();
    p.observe(BAR, 5, &outcome(1, 1)).unwrap();
    assert!(p.observe(BAR, 5, &released(11, A, 0)).is_err());
    p.observe(BAR, 5, &outcome(1, 2)).unwrap();
    assert!(!p.allows(BAR, 5, &scene(true)));
    p.observe(BAR, 5, &released(11, A, 0)).unwrap();
}

#[allow(dead_code)]
#[path = "file_wire_peer.rs"]
mod file_wire_peer;

/// A paired connection that shows A and B, with NEXT accepted for the bar.
fn connected() -> crate::ShellConnection {
    use super::super::{PAIR, Panel, Phase};
    use file_wire_peer::{Peer, Profile, WAIT};
    use sophia_9p_client::pipeline::{Pipeline, PipelineLimits};
    use sophia_image_producer::PanelLoans;

    let path = std::env::temp_dir().join(format!("shell-pair-queue-{}", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
    let profile = Profile {
        role: "bar",
        revision: 19,
        capabilities: PAIR | 2,
        limits_published: true,
    };
    let limits = ContentLimits::prototype(BAR.grant);
    let peer = std::thread::spawn(move || Peer::handshake_with_limits(listener, profile, limits));
    let mut pipeline = Pipeline::connect(&path, PipelineLimits::default(), WAIT).unwrap();
    let (tag, root) = pipeline.attach(b"supplied", b"bar").unwrap();
    pipeline.wait(tag, Instant::now() + WAIT).unwrap();
    let options = crate::ShellClientOptions::panel_pull(WAIT);
    let mut connection = crate::ShellConnection::from_attached(pipeline, root, options).unwrap();
    drop(peer.join().unwrap());
    std::fs::remove_file(path).unwrap();

    // Nothing is painted here, so there is no picture memory to lend.
    connection.wire.pull = Some(Panel {
        launcher: None,
        pair: Some(both_shown()),
        fid: root,
        loans: PanelLoans::default(),
        binding: BAR,
        topology: 5,
        number: 3,
        write: None,
        phase: Phase::Free,
    });
    connection
}

/// C checks for room first, so a retirement that finds none leaves no trace.
#[test]
fn a_retirement_refused_by_a_full_queue_leaves_the_picture_usable() {
    let mut connection = connected();
    let all = connection.reserve_capacity(32, 4096).unwrap();
    let record = ShellContentRecord::ResourceRetire(retire(NEXT));
    assert_eq!(
        connection.enqueue_content_tracked(TransactionId::from_raw(20), &record),
        Err(Error::QueueSaturated)
    );
    let staged = |c: &crate::ShellConnection| {
        c.wire
            .pull
            .as_ref()
            .unwrap()
            .pair
            .as_ref()
            .unwrap()
            .staged_retires
            .len()
    };
    assert_eq!(staged(&connection), 0);
    connection.cancel_reservation(&all).unwrap();
    connection
        .enqueue_frame(&ShellFrameRecord::Commit(next_bar()))
        .unwrap();
    // The scene now holds NEXT, so a later retirement is still refused.
    assert_eq!(
        connection.enqueue_content_tracked(TransactionId::from_raw(20), &record),
        Err(INVALID)
    );
}
