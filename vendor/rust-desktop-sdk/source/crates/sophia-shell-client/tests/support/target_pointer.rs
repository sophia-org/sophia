//! `TARGET_POINTER` on the panel connection. The host is scripted here; none
//! offers revision 20 yet.
#[allow(dead_code)]
#[allow(clippy::duplicate_mod)]
#[path = "file_wire_peer.rs"]
mod file_wire_peer;

use super::*;
use crate::*;
use file_wire_peer::{CONTENT_GRANT_EPOCH, EPOCH, Peer, Profile, WAIT};
use sophia_9p_client::pipeline::{Pipeline, PipelineLimits};
use sophia_shell_protocol::{
    shell_files::*,
    shell_r20::{commit::*, pointer::*, *},
    *,
};
use std::os::unix::net::UnixListener;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

const CAPS: u64 = 0x7004_0783;
const GRANT: ContentGrant = ContentGrant {
    connection_epoch: EPOCH,
    content_grant_epoch: CONTENT_GRANT_EPOCH,
};
const BAR: Binding = Binding {
    prefix: *b"SP1",
    grant: GRANT,
    channel: CONTENT_GRANT_EPOCH,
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
const PICTURE: ContentResourceId = ContentResourceId {
    id: 1,
    generation: 1,
};
const TOPOLOGY: u64 = 5;
const HERE: Place = Place {
    output: BAR.output,
    candidate_generation: 1,
    presentation_epoch: 21,
    interaction_generation: 1,
    allocation: BAR.allocation,
    target_id: 1,
    target_generation: 2,
    action_id: 100,
};
const THERE: Place = Place {
    target_id: 2,
    action_id: 101,
    ..HERE
};

fn tx(raw: u64) -> TransactionId {
    TransactionId::from_raw(raw)
}

fn limits() -> Limits {
    let mut base = ContentLimits::prototype(GRANT);
    base.max_candidate_targets = 128;
    base.max_popout_extent_px = 2048;
    Limits {
        base,
        hover_granted: true,
        press_granted: true,
        drag_granted: true,
        drag_axis_steps: 256,
        drag_max_rate_millihz: 60_000,
        max_overlays: 0,
        max_overlay_extent_px: 0,
        max_overlay_bytes: 0,
        overlay_lifetime_ms: 0,
    }
}

fn publish(bytes: &mut Vec<u8>) {
    *bytes = limits()
        .encode(
            ShellFileHeader {
                kind: ShellFileKind::Limits,
                connection_epoch: EPOCH,
                submission_id: 0,
                sequence: 0,
            },
            TARGET_POINTER,
        )
        .unwrap();
}

fn attach(
    revision: u16,
    capabilities: u64,
    edit: fn(&mut Vec<u8>),
    options: ShellClientOptions,
) -> (Result<ShellConnection, ShellClientError>, Peer) {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!("target-pointer-{}-{n}", std::process::id()));
    let listener = UnixListener::bind(&path).unwrap();
    let profile = Profile {
        role: "bar",
        revision,
        capabilities,
        limits_published: true,
    };
    let base = ContentLimits::prototype(GRANT);
    let peer = std::thread::spawn(move || {
        Peer::handshake_with_edits(listener, profile, base, |_| {}, edit)
    });
    let mut pipeline = Pipeline::connect(&path, PipelineLimits::default(), WAIT).unwrap();
    let (tag, root) = pipeline.attach(b"supplied", b"bar").unwrap();
    pipeline.wait(tag, Instant::now() + WAIT).unwrap();
    let connection = ShellConnection::from_attached(pipeline, root, options);
    std::fs::remove_file(path).unwrap();
    (connection, peer.join().unwrap())
}

fn open() -> (ShellConnection, Peer) {
    let (connection, mut peer) = attach(20, CAPS, publish, ShellClientOptions::panel_pointer(WAIT));
    peer.reset_logs();
    (connection.unwrap(), peer)
}

fn bar() -> ContentAllocationResult {
    ContentAllocationResult {
        grant: GRANT,
        allocation_request_id: 1,
        status: 1,
        reason: 0,
        output: BAR.output,
        allocation: BAR.allocation,
        parent: ContentAllocationId::default(),
        scale_generation: 1,
        logical: ContentLogicalRect {
            x: 0,
            y: 0,
            width: BAR.width,
            height: BAR.height,
        },
        pixel: ContentPixelRect {
            x: 0,
            y: 0,
            width: BAR.width,
            height: BAR.height,
        },
        scale_numerator: 1,
        scale_denominator: 1,
        allowed_reservation_extent: 24,
        margins: ContentMargins::default(),
        acknowledged_anchor: ContentPixelRect::default(),
    }
}

fn run(c: &mut ShellConnection, p: &mut Peer) {
    for _ in 0..8 {
        p.pump();
        c.poll_io().unwrap();
    }
}

/// Carries the front record to its receipt, which names `kind`.
fn sent(c: &mut ShellConnection, p: &mut Peer, admission: Admission, kind: u16) -> Vec<u8> {
    run(c, p);
    let held = p.submits.pop_front().expect("a submit");
    let submit = decode_shell_file_submit(&held.data).unwrap();
    let record = p.transactions.last().unwrap().clone();
    assert_eq!(record[6..8], kind.to_le_bytes());
    p.answer_write(held.tag, SHELL_FILE_SUBMIT_BYTES as u32);
    let mut receipt = p.submitted(submit.submission_id, ShellFileKind::ActionAck);
    receipt[40..42].copy_from_slice(&kind.to_le_bytes());
    p.push(receipt);
    run(c, p);
    assert_eq!(c.custody(admission.first), Some(Custody::Submitted));
    record
}

fn frame_event(p: &mut Peer, value: &ShellFrameRecord) {
    let header = ShellFileHeader {
        kind: value.kind(),
        connection_epoch: EPOCH,
        submission_id: 0,
        sequence: p.take_sequence(),
    };
    let bytes = encode_shell_frame_record(header, value, 13).unwrap();
    p.push(bytes);
}

/// Session has accepted one picture for the bar. A real source needs unsafe
/// code to map, which this crate forbids, so the transfer itself is not run.
fn picture(c: &mut ShellConnection) {
    let mut pair = Pair::new(&bar(), c.wire.pair_limits.take().unwrap()).unwrap();
    pair.offered(PICTURE, BAR.allocation, false);
    pair.status(true).unwrap();
    c.wire.pull = Some(Panel {
        launcher: None,
        pair: Some(pair),
        fid: Fid(90),
        loans: PanelLoans::default(),
        binding: BAR,
        topology: TOPOLOGY,
        number: 1,
        write: None,
        phase: Phase::Free,
    });
}

fn scene() -> ShellFrameCommit {
    let a = bar();
    ShellFrameCommit {
        transaction: tx(10),
        candidate: ContentCandidate {
            grant: GRANT,
            candidate_generation: 1,
            output: BAR.output,
            facts_generation: TOPOLOGY,
            pacing_permit: 1,
            interaction_generation: 1,
            surfaces: vec![ContentSurface {
                allocation: BAR.allocation,
                role: 1,
                edge: 1,
                scale_generation: 1,
                margins: a.margins,
                reservation_extent: 24,
                parent_surface_index: u16::MAX,
                anchor_parent_rect: a.acknowledged_anchor,
            }],
            placements: vec![ContentPlacement {
                resource: PICTURE,
                surface_index: 0,
                destination_x_px: 0,
                destination_y_px: 0,
            }],
            targets: vec![],
        },
        image: None,
        retire: None,
    }
}

/// Target 1 is a button that scrolls and 2 a slider that does.
fn targets(count: u64) -> Vec<(ContentTarget, u32)> {
    (1..=count)
        .map(|id| {
            let target = ContentTarget {
                surface_index: 0,
                action_kind: 1,
                target_id: id,
                target_generation: 2,
                action_id: id + 99,
                bounds_px: ContentPixelRect {
                    x: (id as i32 - 1) * 15,
                    y: 0,
                    width: 15,
                    height: 24,
                },
            };
            let flags = match id % 4 {
                1 => HOVER | PRESS | STEPS_VERTICAL,
                2 => PRESS | DRAG_X | STEPS_VERTICAL,
                3 => 0,
                _ => HOVER,
            };
            (target, flags)
        })
        .collect()
}

fn say(p: &mut Peer, event_id: u64, value: PointerValue) -> PointerInput {
    let event = PointerEvent {
        journal_sequence: p.take_sequence(),
        transaction: tx(3),
        grant: GRANT,
        event_id,
        value,
    };
    p.push(event.encode().unwrap());
    PointerInput::Event(event)
}

fn act(p: &mut Peer, event_id: u64, kind: u16, at: Place) -> PointerInput {
    let action = ContentAction {
        grant: GRANT,
        output: at.output,
        candidate_generation: at.candidate_generation,
        presentation_epoch: at.presentation_epoch,
        interaction_generation: at.interaction_generation,
        allocation: at.allocation,
        target_id: at.target_id,
        target_generation: at.target_generation,
        action_id: at.action_id,
        event_id,
        kind,
        reason: if kind == 3 { 2 } else { 0 },
    };
    let header = ShellFileHeader {
        kind: ShellFileKind::Action,
        connection_epoch: EPOCH,
        submission_id: 0,
        sequence: p.take_sequence(),
    };
    p.push(encode_action(header, &limits(), tx(3), &action).unwrap());
    PointerInput::Action(tx(3), action)
}

fn hears(c: &mut ShellConnection, p: &mut Peer, input: PointerInput) {
    run(c, p);
    assert_eq!(c.take_pointer().unwrap(), Some(input));
}

fn over(place: Place, sequence: u64) -> PointerValue {
    PointerValue::Hover {
        over: Some(place),
        reason: 0,
        sequence,
    }
}

fn none(reason: u16, sequence: u64) -> PointerValue {
    PointerValue::Hover {
        over: None,
        reason,
        sequence,
    }
}

fn wheel(place: Place, sequence: u64) -> PointerValue {
    PointerValue::Steps {
        place,
        vertical: -2,
        horizontal: 0,
        sequence,
    }
}

fn end(press_id: u64, outcome: u16) -> PointerValue {
    PointerValue::PressEnd {
        press_id,
        outcome,
        reason: if outcome == 3 { 2 } else { 0 },
    }
}

fn drag(press_id: u64, last: bool, sequence: u64) -> PointerValue {
    PointerValue::Drag {
        press_id,
        x: 128,
        y: 0,
        last,
        sequence,
    }
}

fn acknowledges(c: &mut ShellConnection, p: &mut Peer, kind: AckKind, sequence: u64) {
    let admission = c.enqueue_pointer_ack(tx(70)).unwrap().expect("one is owed");
    let ack = PointerAck::decode(&sent(c, p, admission, 283)).unwrap();
    assert_eq!((ack.kind, ack.sequence), (kind, sequence));
    assert_eq!((ack.grant, ack.transaction), (GRANT, tx(70)));
}

fn answers(c: &mut ShellConnection, p: &mut Peer, event_id: u64) {
    let admission = c.enqueue_pointer_answer(tx(71), event_id, 1).unwrap();
    let bytes = sent(c, p, admission.expect("it is held"), 265);
    let record = decode_shell_file_transaction(&bytes, ShellFileKind::ActionAck).unwrap();
    let ShellContentRecord::ActionAck(ack) = record.record else {
        panic!("not an ActionAck");
    };
    assert_eq!((ack.event_id, ack.disposition), (event_id, 1));
    assert_eq!((ack.target_id, ack.presentation_epoch), (1, 21));
    assert_eq!(c.enqueue_pointer_answer(tx(71), event_id, 1), Ok(None));
}

#[test]
fn only_the_exact_offer_is_made_and_only_its_answer_is_taken() {
    let offer = ShellClientOptions::panel_pointer(WAIT);
    assert_eq!(
        (offer.minimum_revision, offer.required_capabilities),
        (20, 0x7004_0781)
    );
    for wrong in [
        ShellClientOptions {
            minimum_revision: 19,
            ..offer
        },
        ShellClientOptions {
            maximum_revision: 21,
            ..offer
        },
        ShellClientOptions {
            minimum_revision: 19,
            maximum_revision: 19,
            ..offer
        },
        ShellClientOptions {
            required_capabilities: 0x3004_0781,
            ..offer
        },
        ShellClientOptions {
            required_capabilities: 0xf004_0781,
            ..offer
        },
    ] {
        let (result, peer) = attach(20, CAPS, publish, wrong);
        assert_eq!(result.err(), Some(ShellClientError::MissingCapability));
        assert!(peer.negotiate.is_none(), "nothing was offered");
    }
    for (revision, caps) in (0..64)
        .map(|bit| (20, CAPS ^ 1 << bit))
        // Above all, not the revision 19 answer.
        .chain([(19, 0x3004_0783), (19, CAPS), (21, CAPS), (13, CAPS)])
    {
        let (result, _) = attach(revision, caps, publish, offer);
        assert!(result.is_err(), "{revision} {caps:#x}");
    }
    // The object of revision 19, a permission that is neither 0 nor 1, and an
    // overlay that nobody asked for.
    let edits: [fn(&mut Vec<u8>); 3] = [
        |_| {},
        |b| {
            publish(b);
            b[32 + 264] = 2;
        },
        |b| {
            publish(b);
            b[32 + 280] = 1;
        },
    ];
    for edit in edits {
        assert!(attach(20, CAPS, edit, offer).0.is_err());
    }
    // The ordinary panel offer does not take the revision 20 answer.
    let ordinary = ShellClientOptions::panel_pull(WAIT);
    assert!(attach(20, CAPS, publish, ordinary).0.is_err());
}

#[test]
fn a_panel_commits_128_targets_and_follows_the_pointer() {
    let (mut c, mut p) = open();
    assert_eq!(c.pointer_limits(), Some(&limits()));
    assert!(crate::ContentLifecycle::with_pointer_limits(c.pointer_limits().unwrap()).is_ok());
    picture(&mut c);
    let key = ShellFrameStreamKey {
        grant: GRANT,
        output: BAR.output,
        allocation: BAR.allocation,
        facts_generation: TOPOLOGY,
        stream_id: 1,
    };
    let mut stream = FrameStream::new();
    let admission = stream.open(&mut c, tx(9), key).unwrap();
    sent(
        &mut c,
        &mut p,
        admission,
        ShellFileKind::FrameStreamOpen as u16,
    );
    frame_event(
        &mut p,
        &ShellFrameRecord::Opened {
            transaction: tx(9),
            key,
            ttl_millis: 100,
        },
    );
    run(&mut c, &mut p);
    stream.observe(&c.take_frame().unwrap().unwrap()).unwrap();

    // Refused before the credit is spent.
    assert!(
        stream
            .submit_targets(&mut c, &scene(), &targets(129))
            .is_err()
    );
    let mut wrong = targets(128);
    wrong[2].1 = DRAG_X;
    assert!(stream.submit_targets(&mut c, &scene(), &wrong).is_err());
    assert!(stream.has_credit());
    let admission = stream
        .submit_targets(&mut c, &scene(), &targets(128))
        .unwrap();
    assert!(!stream.has_credit());
    let bytes = sent(&mut c, &mut p, admission, ShellFileKind::FrameCommit as u16);
    assert_eq!(
        decode_commit(&limits(), &bytes).unwrap(),
        (scene(), targets(128))
    );
    frame_event(
        &mut p,
        &ShellFrameRecord::Outcome {
            transaction: tx(10),
            outcome: ContentCandidateOutcome {
                grant: GRANT,
                candidate_generation: 1,
                output: BAR.output,
                kind: 2,
                reason: 0,
                presentation_epoch: 21,
                work_area_generation: 1,
                wm_commit_generation: 1,
            },
            stream_id: 1,
            allocation: BAR.allocation,
            facts_generation: TOPOLOGY,
            credit_expires_msec: 50,
        },
    );
    run(&mut c, &mut p);
    stream.observe(&c.take_frame().unwrap().unwrap()).unwrap();
    assert!(stream.has_credit());

    // A click on the button. One ack covers the records taken, and no more.
    assert_eq!(c.enqueue_pointer_ack(tx(70)), Ok(None));
    let inputs = [
        say(&mut p, 1, over(HERE, 1)),
        say(
            &mut p,
            2,
            PointerValue::Press {
                place: HERE,
                press_id: 1,
            },
        ),
        say(&mut p, 3, wheel(HERE, 1)),
        say(&mut p, 4, none(1, 2)),
    ];
    let last = say(&mut p, 5, over(HERE, 3));
    for input in inputs {
        hears(&mut c, &mut p, input);
    }
    assert_eq!(c.pointer_state().unwrap().hover(), None);
    acknowledges(&mut c, &mut p, AckKind::Hover, 2);
    acknowledges(&mut c, &mut p, AckKind::Steps, 1);
    assert_eq!(c.enqueue_pointer_ack(tx(70)), Ok(None));
    hears(&mut c, &mut p, last);
    let input = say(&mut p, 6, end(1, 1));
    hears(&mut c, &mut p, input);
    let input = act(&mut p, 7, 1, HERE);
    hears(&mut c, &mut p, input);
    let direct = ContentActionAck {
        grant: GRANT,
        output: HERE.output,
        candidate_generation: 1,
        presentation_epoch: 21,
        interaction_generation: 1,
        allocation: HERE.allocation,
        target_id: 1,
        target_generation: 2,
        action_id: 100,
        event_id: 7,
        disposition: 1,
    };
    assert!(
        c.enqueue_content(tx(72), &ShellContentRecord::ActionAck(direct))
            .is_err()
    );
    answers(&mut c, &mut p, 7);

    // The secondary button, cancelled before the answer: none is owed.
    for kind in [4, 3] {
        let input = act(&mut p, 8, kind, HERE);
        hears(&mut c, &mut p, input);
    }
    assert_eq!(c.enqueue_pointer_answer(tx(71), 8, 1), Ok(None));

    // The slider: a step, then a drag that its ack crosses, then a step.
    for (id, value) in [
        (9, none(1, 4)),
        (10, wheel(THERE, 2)),
        (
            11,
            PointerValue::Press {
                place: THERE,
                press_id: 2,
            },
        ),
        (12, drag(2, false, 1)),
    ] {
        let input = say(&mut p, id, value);
        hears(&mut c, &mut p, input);
    }
    acknowledges(&mut c, &mut p, AckKind::Hover, 4);
    acknowledges(&mut c, &mut p, AckKind::Drag, 1);
    acknowledges(&mut c, &mut p, AckKind::Steps, 2);
    for (id, value) in [
        (13, drag(2, true, 2)),
        (14, end(2, 1)),
        (15, wheel(THERE, 3)),
    ] {
        let input = say(&mut p, id, value);
        hears(&mut c, &mut p, input);
    }
    acknowledges(&mut c, &mut p, AckKind::Drag, 2);
    acknowledges(&mut c, &mut p, AckKind::Steps, 3);
}

/// A full queue refuses an ack and an answer without counting them as sent.
#[test]
fn room_comes_first() {
    let (mut c, mut p) = open();
    for input in [say(&mut p, 1, over(HERE, 1)), act(&mut p, 2, 1, HERE)] {
        hears(&mut c, &mut p, input);
    }
    c.set_queue_limits(QueueLimits {
        records: 1,
        bytes: 40,
        control_records: 0,
        control_bytes: 0,
    })
    .unwrap();
    assert!(c.enqueue_pointer_ack(tx(70)).is_err());
    assert!(c.enqueue_pointer_answer(tx(71), 2, 1).is_err());
    c.set_queue_limits(QueueLimits {
        records: 4,
        bytes: 8192,
        control_records: 0,
        control_bytes: 0,
    })
    .unwrap();
    acknowledges(&mut c, &mut p, AckKind::Hover, 1);
    answers(&mut c, &mut p, 2);
}

/// The receipt of a PointerAck is checked like any other.
#[test]
fn a_receipt_names_this_connection_and_this_submission() {
    // The epoch, the submission and the kind, by the byte that is changed.
    for at in [8, 32, 40] {
        let (mut c, mut p) = open();
        let input = say(&mut p, 1, over(HERE, 1));
        hears(&mut c, &mut p, input);
        c.enqueue_pointer_ack(tx(70)).unwrap().unwrap();
        run(&mut c, &mut p);
        let held = p.submits.pop_front().unwrap();
        let submit = decode_shell_file_submit(&held.data).unwrap();
        p.answer_write(held.tag, SHELL_FILE_SUBMIT_BYTES as u32);
        let mut receipt = p.submitted(submit.submission_id, ShellFileKind::ActionAck);
        receipt[40..42].copy_from_slice(&283u16.to_le_bytes());
        receipt[at] = if at == 40 { 9 } else { receipt[at] + 1 };
        p.push(receipt);
        let mut ended = false;
        for _ in 0..8 {
            p.pump();
            ended |= c.poll_io().is_err();
        }
        assert!(ended, "{at}");
    }
}

/// One record that Session may not send ends the connection, whether the
/// caller takes inputs or reads the journal itself.
#[test]
fn a_stray_record_ends_the_connection() {
    let press = |place, press_id| PointerValue::Press { place, press_id };
    let strays = [
        (2, over(HERE, 3)),
        (1, over(HERE, 2)),
        (2, press(THERE, 1)),
        (2, wheel(THERE, 1)),
        (2, end(1, 1)),
        (2, drag(1, true, 1)),
    ];
    for automatic in [true, false] {
        for i in 0..strays.len() + 3 {
            let (mut c, mut p) = open();
            c.set_automatic_event_delivery(automatic).unwrap();
            let first = say(&mut p, 1, over(HERE, 1));
            run(&mut c, &mut p);
            if automatic {
                assert_eq!(c.take_pointer().unwrap(), Some(first));
            } else {
                let JournalRecord::Pointer(seen) = c.journal_event().unwrap().record else {
                    panic!("not a pointer record");
                };
                assert_eq!(*seen, first);
                assert!(c.consume_journal_event().unwrap());
            }
            if let Some((id, value)) = strays.get(i) {
                say(&mut p, *id, *value);
            } else if i == strays.len() {
                act(&mut p, 2, 1, THERE);
            } else if i == strays.len() + 1 {
                act(&mut p, 2, 3, HERE);
            } else {
                p.take_sequence();
                say(&mut p, 2, over(HERE, 2));
            }
            let mut ended = false;
            for _ in 0..8 {
                p.pump();
                ended |= c.poll_io().is_err() || automatic && c.take_pointer().is_err();
            }
            assert!(ended, "{automatic} {i}");
            assert!(c.enqueue_pointer_ack(tx(70)).is_err());
        }
    }
}
