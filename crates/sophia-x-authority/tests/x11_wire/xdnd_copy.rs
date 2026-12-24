//! t361: cross-namespace Xdnd copy between real X clients, through the
//! production portal coordinator, a Session-style exact-point hit test and
//! physical-origin input.
use super::*;
use sophia_portal::execution_fence::PortalExecutionFence;
use std::{
    collections::BTreeMap,
    io::{Read, Write},
    num::NonZeroUsize,
    os::unix::net::UnixStream,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc,
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

include!("xdnd_support.rs");
include!("xdnd_controls.rs");
include!("xdnd_ordinary_source.rs");
include!("pointer_press_abandoned.rs");

#[test]
fn xdnd_copy_crosses_once_to_the_current_accepting_target() {
    let mut s = Scene::new(Duration::from_secs(30));
    let a = s.a;
    let (pt, w, t1, t2) = (s.pt, s.w, s.t1, s.t2);
    // The root fallback names Pt, which names itself and is XdndAware.
    assert_eq!(s.src.words(pt, a.proxy), Ok(vec![pt]));
    assert_eq!(s.src.words(pt, a.aware), Ok(vec![5]));
    assert_eq!(
        s.foreign.words(pt, a.proxy),
        Err(BAD_WINDOW),
        "Pt does not exist elsewhere"
    );
    assert_eq!(
        s.dst.words(ROOT, a.proxy),
        Ok(vec![]),
        "only the source namespace is advertised"
    );
    assert_eq!(
        s.foreign.refused(pt, a.enter, [w, 5 << 24, a.plain, 0, 0]),
        BAD_WINDOW
    );

    s.press();
    s.enter();
    s.dst.quiet();
    s.position(310, 100, a.copy);
    let ps1 = Scene::entered(&mut s.dst, a, t1, 310, 100);
    assert_eq!(
        s.dst.words(ps1, a.type_list),
        Ok(vec![a.plain, a.png, a.html, a.json])
    );
    assert_eq!(
        s.src.words(ps1, a.type_list),
        Err(BAD_WINDOW),
        "Ps exists only for the target side"
    );
    assert_eq!(
        s.dst2.refused(ps1, a.status, [t1, 1, 0, 0, a.copy]),
        BAD_WINDOW
    );
    assert_eq!(
        s.src.refused(ps1, a.status, [t1, 1, 0, 0, a.copy]),
        BAD_WINDOW
    );

    s.dst.message(ps1, ps1, a.status, [t1, 3, 0, 0, a.copy]);
    s.status_to_source(true);

    // The target changes after its accepted Status: the old one is left,
    // and a Drop before the new one accepts reaches nobody.
    s.position(510, 101, a.copy);
    assert_eq!(
        s.dst.xdnd(),
        Message {
            window: t1,
            message_type: a.leave,
            data: [ps1, 0, 0, 0, 0]
        }
    );
    let ps2 = Scene::entered(&mut s.dst2, a, t2, 510, 101);
    assert_ne!(ps1, ps2);
    s.drop_at(102);
    s.finished_to_source(false);
    assert_eq!(
        s.dst2.xdnd(),
        Message {
            window: t2,
            message_type: a.leave,
            data: [ps2, 0, 0, 0, 0]
        }
    );
    s.dst.quiet();
    assert_eq!(
        s.dst.convert(t1, a.selection, a.png, a.prop),
        0,
        "a target that accepted earlier holds no permit"
    );
    assert_eq!(
        s.dst2.refused(ps2, a.status, [t2, 1, 0, 0, a.copy]),
        BAD_WINDOW,
        "an ended drag's Ps is gone"
    );

    // The same owner generation starts a new drag; nothing of the old one
    // carries over.
    s.enter();
    s.position(510, 103, a.copy);
    let ps3 = Scene::entered(&mut s.dst2, a, t2, 510, 103);
    assert_ne!(ps3, ps2);
    s.dst2.message(ps3, ps3, a.status, [t2, 1, 0, 0, a.copy]);
    s.status_to_source(true);
    s.drop_at(104);
    assert_eq!(
        s.dst2.xdnd(),
        Message {
            window: t2,
            message_type: a.drop,
            data: [ps3, 0, 104, 0, 0]
        }
    );
    s.dst.quiet();

    // A type other than the first, converted once, by the dropped-on client.
    s.dst2.send(&convert_selection_request(
        LE,
        t2,
        a.selection,
        a.png,
        a.prop,
        104,
    ));
    s.serve(b"\x89PNG-t361", a.png);
    let notify = s.dst2.event(31);
    assert_eq!(read_u32(LE, &notify[20..24]), a.prop);
    assert_eq!(s.dst2.bytes(t2, a.prop), b"\x89PNG-t361");
    assert_eq!(
        s.dst2.convert(t2, a.selection, a.png, a.prop),
        0,
        "one execution per drop"
    );

    s.dst2.message(ps3, ps3, a.finished, [t2, 1, a.copy, 0, 0]);
    s.dst2.barrier();
    s.finished_to_source(true);
    assert_eq!(
        s.dst2.refused(ps3, a.status, [t2, 1, 0, 0, a.copy]),
        BAD_WINDOW
    );
}

#[test]
fn xdnd_refuses_unadmitted_gestures_actions_points_and_targets() {
    let mut s = Scene::new(Duration::from_secs(30));
    let a = s.a;
    let (sw, t1, w, pt) = (s.sw, s.t1, s.w, s.pt);

    // XTEST-style input arms nothing.
    s.f.button(sw, true, AuthorityRoutedInputOrigin::Synthetic);
    s.enter();
    s.position(310, 1, a.copy);
    s.src.quiet();
    s.dst.quiet();
    s.f.button(sw, false, AuthorityRoutedInputOrigin::Synthetic);

    // A physical press whose grab ended without a button-up arms nothing,
    // and a later grab cannot rearm it.
    s.press();
    s.src.send(&[27, 0, 2, 0, 0, 0, 0, 0]);
    s.src.barrier();
    s.enter();
    s.position(310, 2, a.copy);
    s.src.quiet();
    s.dst.quiet();
    s.f.button(sw, false, AuthorityRoutedInputOrigin::Physical);

    // Another client of the source namespace cannot drive the drag.
    s.press();
    s.src2
        .message(pt, ROOT, a.enter, [w, (5 << 24) | 1, 0, 0, 0]);
    s.src2
        .message(pt, ROOT, a.position, [w, 0, pack(310, 10), 3, a.copy]);
    s.src2.barrier();
    s.dst.quiet();

    s.enter();
    // Move, an inexact point, a namespace without the right, a denied pair.
    s.position(310, 4, a.move_);
    s.status_to_source(false);
    s.position(311, 5, a.copy);
    s.status_to_source(false);
    s.position(710, 6, a.copy);
    s.status_to_source(false);
    s.foreign.quiet();
    s.f.policy.allow.store(false, Ordering::SeqCst);
    s.position(310, 7, a.copy);
    s.status_to_source(false);
    s.dst.quiet();
    s.f.policy.allow.store(true, Ordering::SeqCst);

    // A target that answers move is not accepted, and gets no Drop.
    s.position(310, 8, a.copy);
    let ps = Scene::entered(&mut s.dst, a, t1, 310, 8);
    s.dst.message(ps, ps, a.status, [t1, 1, 0, 0, a.move_]);
    s.status_to_source(false);
    s.drop_at(9);
    s.finished_to_source(false);
    assert_eq!(
        s.dst.xdnd(),
        Message {
            window: t1,
            message_type: a.leave,
            data: [ps, 0, 0, 0, 0]
        }
    );
    s.dst.quiet();
    let _ = (s.s1, s.s2, s.sf, s.tf);
}

/// A drag accepted by the first target, with the press held.
fn accepted(s: &mut Scene, time: u32) -> u32 {
    let (a, t1) = (s.a, s.t1);
    s.enter();
    s.position(310, time, a.copy);
    let ps = Scene::entered(&mut s.dst, a, t1, 310, time);
    s.dst.message(ps, ps, a.status, [t1, 1, 0, 0, a.copy]);
    s.status_to_source(true);
    ps
}

fn left(s: &mut Scene, ps: u32) {
    let (a, t1) = (s.a, s.t1);
    assert_eq!(
        s.dst.xdnd(),
        Message {
            window: t1,
            message_type: a.leave,
            data: [ps, 0, 0, 0, 0]
        }
    );
    s.finished_to_source(false);
}

#[test]
fn xdnd_ends_on_epoch_lock_owner_loss_and_target_departure() {
    // Idle expiry is far away here, so only the event under test ends a drag.
    let mut s = Scene::new(Duration::from_secs(30));
    let a = s.a;
    let t1 = s.t1;
    s.press();

    // An input security epoch with the same hit restored and the portal
    // live: the drag does not survive it, and its Status and Drop go nowhere.
    let ps = accepted(&mut s, 10);
    assert!(s.f.input.advance_control_epoch(2));
    // Applied when the routed service next takes input. The hit at the
    // drag's point never changed.
    s.f.button(s.sw, false, AuthorityRoutedInputOrigin::Physical);
    assert!(s.f.fence.live());
    left(&mut s, ps);
    assert_eq!(
        s.dst.refused(ps, a.status, [t1, 1, 0, 0, a.copy]),
        BAD_WINDOW
    );
    s.drop_at(11);
    s.src.quiet();
    s.dst.quiet();
    // The epoch spent the gesture too: without a new press, nothing arms.
    s.enter();
    s.position(310, 11, a.copy);
    s.src.quiet();
    s.dst.quiet();
    s.press();

    // A lock cycle with nobody speaking.
    let ps = accepted(&mut s, 12);
    s.f.fence.block();
    s.f.fence.unblock();
    left(&mut s, ps);

    // The source's owner gives up XdndSelection; the root stops naming Pt.
    let ps = accepted(&mut s, 13);
    s.src
        .send(&set_selection_owner_request(LE, 0, a.selection, 14));
    left(&mut s, ps);
    assert_eq!(s.src.words(ROOT, a.proxy), Ok(vec![]));
    assert_eq!(
        s.src.words(s.pt, a.aware),
        Err(BAD_WINDOW),
        "Pt went with it"
    );
    s.src
        .send(&set_selection_owner_request(LE, s.w, a.selection, 15));
    let pt = s.src.words(ROOT, a.proxy).unwrap();
    assert_eq!(pt.len(), 1);
    assert_ne!(pt[0], s.pt, "re-owning publishes a fresh Pt");
    s.pt = pt[0];

    // A lock between Drop and conversion spends the permit.
    let ps = accepted(&mut s, 17);
    s.drop_at(18);
    assert_eq!(
        s.dst.xdnd(),
        Message {
            window: t1,
            message_type: a.drop,
            data: [ps, 0, 18, 0, 0]
        }
    );
    s.f.fence.block();
    s.f.fence.unblock();
    assert_eq!(s.dst.convert(t1, a.selection, a.plain, a.prop), 0);
    s.src.barrier();
    assert!(s.src.take_event(30).is_none(), "the source is never asked");
    s.finished_to_source(false);

    // The presented target changes between Drop and conversion.
    let ps = accepted(&mut s, 19);
    s.drop_at(20);
    assert_eq!(
        s.dst.xdnd(),
        Message {
            window: t1,
            message_type: a.drop,
            data: [ps, 0, 20, 0, 0]
        }
    );
    s.f.hit((310, 10), Some(s.s2));
    assert_eq!(s.dst.convert(t1, a.selection, a.plain, a.prop), 0);
    s.src.barrier();
    assert!(s.src.take_event(30).is_none(), "the source is never asked");
    s.f.hit((310, 10), Some(s.s1));

    // The target departs mid-drag.
    let _ = accepted(&mut s, 21);
    s.dst.stream.shutdown(std::net::Shutdown::Both).unwrap();
    s.finished_to_source(false);
}

#[test]
fn xdnd_ends_an_orphaned_drag_after_the_idle_bound() {
    let mut s = Scene::new(Duration::from_millis(600));
    s.press();
    let ps = accepted(&mut s, 16);
    let quiet_since = Instant::now();
    s.src.quiet();
    s.dst.quiet();
    left(&mut s, ps);
    assert!(
        quiet_since.elapsed() >= Duration::from_millis(550),
        "ended by the bound, not before it"
    );
}

#[test]
fn xdnd_payload_is_bounded_at_the_v1_limit() {
    for (size, clipboard_v2) in [
        (65_536, false),
        (65_537, false),
        (65_536, true),
        (65_537, true),
    ] {
        let mut s = Scene::with_clipboard(Duration::from_secs(30), clipboard_v2);
        let a = s.a;
        let t1 = s.t1;
        s.press();
        let ps = accepted(&mut s, 30);
        s.drop_at(31);
        assert_eq!(
            s.dst.xdnd(),
            Message {
                window: t1,
                message_type: a.drop,
                data: [ps, 0, 31, 0, 0]
            }
        );
        s.dst.send(&convert_selection_request(
            LE,
            t1,
            a.selection,
            a.json,
            a.prop,
            31,
        ));
        let payload = vec![b'7'; size];
        s.serve(&payload, a.json);
        let notify = s.dst.event(31);
        let property = read_u32(LE, &notify[20..24]);
        if size == 65_536 {
            assert_eq!(property, a.prop);
            assert_eq!(s.dst.bytes(t1, a.prop), payload);
        } else {
            assert_eq!(property, X_ATOM_NONE);
        }
    }
}

#[test]
fn xdnd_leaves_a_root_a_client_already_made_a_drop_site() {
    let mut f = Fixture::new(Duration::from_secs(30), &[S], false);
    let mut src = f.connect();
    let a = Atoms::intern(&mut src);
    let (w, _) = f.window(&mut src, 0);
    src.set_words(ROOT, a.aware, X_ATOM_ATOM, &[5]);
    src.send(&set_selection_owner_request(LE, w, a.selection, 1));
    assert_eq!(
        src.words(ROOT, a.proxy),
        Ok(vec![]),
        "local X keeps its own root drop site"
    );
    assert_eq!(src.words(ROOT, a.aware), Ok(vec![5]));
    // No Pt stands behind the refusal: the first proxy XID names nothing.
    assert_eq!(
        src.refused(0x8000, a.enter, [w, 5 << 24, a.plain, 0, 0]),
        BAD_WINDOW
    );
    // Once the client gives the root up, re-owning publishes a working Pt.
    src.send(&delete_property_request(LE, ROOT, a.aware));
    src.send(&set_selection_owner_request(LE, w, a.selection, 2));
    let pt = src.words(ROOT, a.proxy).unwrap();
    assert_eq!(pt.len(), 1);
    assert_eq!(src.words(pt[0], a.aware), Ok(vec![5]));
}

#[derive(Clone, Copy, Debug)]
enum Cut {
    SourceLeave,
    RootTakenOver,
    ReplacementEnter,
    TargetUnmap,
    InputEpoch,
    LockCycle,
    PrematureFinished,
    Expiry,
}

/// Every way a drop stops being current, landing after the source was asked
/// and before its bytes come back: none of them is delivered.
#[test]
fn xdnd_in_flight_conversion_ends_with_its_drop() {
    use Cut::*;
    for cut in [
        SourceLeave,
        RootTakenOver,
        ReplacementEnter,
        TargetUnmap,
        InputEpoch,
        LockCycle,
        PrematureFinished,
        Expiry,
    ] {
        let idle = match cut {
            Expiry => Duration::from_millis(600),
            _ => Duration::from_secs(30),
        };
        let mut s = Scene::new(idle);
        let (a, t1, w, pt) = (s.a, s.t1, s.w, s.pt);
        s.press();
        let ps = accepted(&mut s, 40);
        s.drop_at(41);
        assert_eq!(s.dst.xdnd().message_type, a.drop, "{cut:?}");
        s.dst.send(&convert_selection_request(
            LE,
            t1,
            a.selection,
            a.plain,
            a.prop,
            41,
        ));
        let request = s.src.event(30);
        // The source must answer after the cut is applied, so every cut
        // here is ordered before the answer without sleeping on a sweep.
        let finished = match cut {
            SourceLeave => {
                s.src.message(pt, ROOT, a.leave, [w, 0, 0, 0, 0]);
                false
            }
            RootTakenOver => {
                s.src.set_words(ROOT, a.proxy, X_ATOM_WINDOW, &[w]);
                true
            }
            ReplacementEnter => {
                s.enter();
                false
            }
            TargetUnmap => {
                s.dst.send(&[
                    10,
                    0,
                    2,
                    0,
                    t1 as u8,
                    (t1 >> 8) as u8,
                    (t1 >> 16) as u8,
                    (t1 >> 24) as u8,
                ]);
                s.dst.barrier();
                true
            }
            InputEpoch => {
                assert!(s.f.input.advance_control_epoch(2));
                s.f.button(s.sw, false, AuthorityRoutedInputOrigin::Physical);
                true
            }
            LockCycle => {
                s.f.fence.block();
                s.f.fence.unblock();
                true
            }
            PrematureFinished => {
                s.dst.message(ps, ps, a.finished, [t1, 1, a.copy, 0, 0]);
                s.dst.barrier();
                // The target's claim of success before delivery is not relayed.
                s.finished_to_source(false);
                false
            }
            Expiry => {
                // A Position after Drop cannot keep an unused permit alive.
                std::thread::sleep(Duration::from_millis(400));
                s.position(310, 42, a.copy);
                std::thread::sleep(Duration::from_millis(400));
                true
            }
        };
        s.answer(&request, b"t361-late", a.plain);
        let notify = s.dst.event(31);
        assert_eq!(read_u32(LE, &notify[20..24]), 0, "{cut:?} delivered");
        assert_eq!(s.dst.bytes(t1, a.prop), b"", "{cut:?} wrote bytes");
        if finished {
            s.finished_to_source(false);
        }
        assert_eq!(
            s.dst.convert(t1, a.selection, a.plain, a.prop),
            0,
            "{cut:?} left a permit"
        );
    }
}

/// The dropped-on client converts only into a window of its own, and only
/// its success after delivery reaches the source as success.
#[test]
fn xdnd_conversion_stays_with_the_dropped_on_client() {
    let mut s = Scene::new(Duration::from_secs(30));
    let (a, t1) = (s.a, s.t1);
    let mut other = s.f.connect();
    let (ow, _) = s.f.window(&mut other, 900);
    s.press();
    let ps = accepted(&mut s, 50);
    s.drop_at(51);
    assert_eq!(s.dst.xdnd().message_type, a.drop);
    // A requestor of another client in the target's own namespace: refused,
    // and as in X the refusal is told to the requestor's owner.
    s.dst.send(&convert_selection_request(
        LE,
        ow,
        a.selection,
        a.plain,
        a.prop,
        51,
    ));
    let notify = other.event(31);
    assert_eq!(read_u32(LE, &notify[20..24]), 0);
    assert_eq!(other.bytes(ow, a.prop), b"");
    s.src.barrier();
    assert!(s.src.take_event(30).is_none(), "the source is never asked");
    // The other client holds no permit of its own either.
    assert_eq!(other.convert(ow, a.selection, a.plain, a.prop), 0);
    // A failed attempt spent the permit: one execution per drop.
    assert_eq!(s.dst.convert(t1, a.selection, a.plain, a.prop), 0);
    s.src.barrier();
    assert!(
        s.src.take_event(30).is_none(),
        "a retry must not ask the source"
    );
    s.dst.message(ps, ps, a.finished, [t1, 1, a.copy, 0, 0]);
    s.finished_to_source(false);
}

/// An acceptance answers one Position: a newer Position at the same window
/// withdraws it until its own Status, and a second Position waits.
#[test]
fn xdnd_drop_needs_the_status_of_the_latest_position() {
    let mut s = Scene::new(Duration::from_secs(30));
    let (a, t1) = (s.a, s.t1);
    s.press();
    let ps = accepted(&mut s, 60);
    s.position(310, 61, a.copy);
    assert_eq!(
        s.dst.xdnd(),
        Message {
            window: t1,
            message_type: a.position,
            data: [ps, 0, pack(310, 10), 61, a.copy]
        }
    );
    // Outstanding: this one is not forwarded.
    s.position(310, 62, a.copy);
    s.dst.quiet();
    s.drop_at(63);
    left(&mut s, ps);
    s.dst.quiet();
    assert_eq!(s.dst.convert(t1, a.selection, a.plain, a.prop), 0);
}

/// The root stops naming Pt when the owner window goes, not only when the
/// selection is given up by request.
#[test]
fn xdnd_root_advertisement_ends_with_its_owner() {
    let mut s = Scene::new(Duration::from_secs(30));
    let (a, pt) = (s.a, s.pt);
    assert_eq!(s.src2.words(ROOT, a.proxy), Ok(vec![pt]));
    s.src.stream.shutdown(std::net::Shutdown::Both).unwrap();
    let deadline = Instant::now() + Duration::from_secs(2);
    while s.src2.words(ROOT, a.proxy) != Ok(vec![]) {
        assert!(Instant::now() < deadline, "root still names Pt");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(
        s.src2.words(pt, a.aware),
        Err(BAD_WINDOW),
        "Pt outlived its owner"
    );
}
