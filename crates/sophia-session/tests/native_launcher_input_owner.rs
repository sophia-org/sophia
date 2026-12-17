#![cfg(feature = "native-session")]
//! Real private transport with supplied native presentation/protection facts.
use sophia_engine::PresentedContentTarget;
use sophia_protocol::*;
use sophia_session::session_actions::SessionLaunchQueue;
use sophia_session::shell_native_launcher::{
    NativeLauncherActionService, NativeLauncherContentService,
};
#[path = "support/content_actions/native_launcher_fixture.rs"]
#[allow(dead_code)]
mod fixture;
#[path = "../../sophia-runtime/tests/support/shell_file_peer.rs"]
mod shell_file_peer;
use fixture::*;

#[test]
fn lock_revokes_enter_without_replacing_the_displayed_launcher() {
    let mut h = Harness::new();
    let mut owner =
        NativeLauncherContentService::new(&h.peer.transport.connection(&mut h.epochs)).unwrap();
    let old = h.accept();
    assert!(h.acknowledge(old, 1));
    let late = h.accept();
    owner
        .revoke_pending_accepts(&mut h.peer.transport.connection(&mut h.epochs))
        .unwrap();
    let fresh = h.accept();
    assert!(!h.acknowledge(late, 1));
    for stale in [old, late] {
        assert_eq!(h.activate(stale, 0).status, 2);
        assert_eq!(h.queue.pending_len(), 0);
    }
    assert_eq!(h.activate(fresh, 0).status, 1);
    assert_eq!(h.queue.pending_len(), 1);
}

#[test]
fn lock_discards_local_enter_but_keeps_queued_text() {
    let mut h = Harness::new();
    let mut t = h.peer.transport.connection(&mut h.epochs);
    let mut owner = NativeLauncherContentService::new(&t).unwrap();
    assert!(
        owner
            .queue_input(
                &t,
                h.focus,
                tx(10),
                NativeLauncherInputKind::Accept,
                "",
                1000
            )
            .unwrap()
    );
    assert!(
        owner
            .queue_input(
                &t,
                h.focus,
                tx(11),
                NativeLauncherInputKind::Text,
                "λ",
                1000
            )
            .unwrap()
    );
    owner.revoke_pending_accepts(&mut t).unwrap();
    assert_eq!(owner.service_inputs(&mut t, 1001).unwrap(), 1);
    assert_eq!(owner.pending_inputs(), 0);
    t.poll_io().unwrap();
    let (transaction, ShellNativeLauncherRecord::Input(input)) = h.peer.read_native(&mut h.epochs)
    else {
        panic!("text input")
    };
    assert_eq!(transaction, tx(11));
    assert_eq!(input.text, "λ");
}

#[test]
fn exact_inputs_survive_receipt_saturation_and_resume_after_ack_without_replay() {
    let mut h = Harness::new();
    let mut owner =
        NativeLauncherContentService::new(&h.peer.transport.connection(&mut h.epochs)).unwrap();
    for i in 0..32 {
        assert!(
            owner
                .queue_input(
                    &h.peer.transport.connection(&mut h.epochs),
                    h.focus,
                    tx(100 + i),
                    NativeLauncherInputKind::Text,
                    &format!("λ{i}"),
                    1000
                )
                .unwrap()
        );
    }
    assert!(
        !owner
            .queue_input(
                &h.peer.transport.connection(&mut h.epochs),
                h.focus,
                tx(200),
                NativeLauncherInputKind::Text,
                "overflow",
                1000
            )
            .unwrap()
    );
    assert_eq!(
        owner
            .service_inputs(&mut h.peer.transport.connection(&mut h.epochs), 1001)
            .unwrap(),
        16
    );
    assert_eq!(owner.pending_inputs(), 16);
    assert_eq!(
        owner
            .service_inputs(&mut h.peer.transport.connection(&mut h.epochs), 1002)
            .unwrap(),
        0
    );
    h.peer.transport.poll_io(&mut h.epochs).unwrap();
    let mut events = vec![];
    for i in 0..16 {
        let (transaction, ShellNativeLauncherRecord::Input(input)) =
            h.peer.read_native(&mut h.epochs)
        else {
            panic!("input")
        };
        assert_eq!(transaction, tx(100 + i));
        assert_eq!(input.text, format!("λ{i}"));
        assert_eq!(input.event.binding, h.focus);
        events.push(input.event);
    }
    for event in events {
        h.peer.send(
            &mut h.epochs,
            ShellNativeLauncherRecord::InputAck(NativeLauncherInputAck {
                event,
                disposition: 1,
            }),
        );
    }
    assert_eq!(
        owner
            .service_inputs(&mut h.peer.transport.connection(&mut h.epochs), 1003)
            .unwrap(),
        16
    );
    assert_eq!(owner.pending_inputs(), 0);
    h.peer.transport.poll_io(&mut h.epochs).unwrap();
    for i in 16..32 {
        let (transaction, ShellNativeLauncherRecord::Input(input)) =
            h.peer.read_native(&mut h.epochs)
        else {
            panic!("input")
        };
        assert_eq!(transaction, tx(100 + i));
        assert_eq!(input.text, format!("λ{i}"));
        assert_eq!(input.issued_mono_usec, 1003);
    }
    assert_eq!(
        owner
            .service_inputs(&mut h.peer.transport.connection(&mut h.epochs), 1004)
            .unwrap(),
        0
    );
}

#[test]
fn stale_focus_invalid_text_and_expiry_never_retarget_or_consume_pending_input() {
    let mut h = Harness::new();
    let mut owner =
        NativeLauncherContentService::new(&h.peer.transport.connection(&mut h.epochs)).unwrap();
    let mut wrong = h.focus;
    wrong.grant.content_grant_epoch += 1;
    assert!(
        owner
            .queue_input(
                &h.peer.transport.connection(&mut h.epochs),
                wrong,
                tx(100),
                NativeLauncherInputKind::Text,
                "x",
                1000
            )
            .is_err()
    );
    assert!(
        owner
            .queue_input(
                &h.peer.transport.connection(&mut h.epochs),
                h.focus,
                tx(100),
                NativeLauncherInputKind::Text,
                "\0",
                1000
            )
            .is_err()
    );
    assert_eq!(owner.pending_inputs(), 0);
    assert!(
        owner
            .queue_input(
                &h.peer.transport.connection(&mut h.epochs),
                h.focus,
                tx(100),
                NativeLauncherInputKind::Text,
                "x",
                1000
            )
            .unwrap()
    );
    assert!(
        owner
            .service_inputs(&mut h.peer.transport.connection(&mut h.epochs), 999)
            .is_err()
    );
    assert_eq!(owner.pending_inputs(), 1);
    assert!(
        owner
            .service_inputs(&mut h.peer.transport.connection(&mut h.epochs), 5_001_001)
            .is_err()
    );
    assert_eq!(owner.pending_inputs(), 1);
}

#[test]
fn exact_close_cancels_only_local_input_and_preserves_issued_receipt_ownership() {
    let mut h = Harness::new();
    let mut owner =
        NativeLauncherContentService::new(&h.peer.transport.connection(&mut h.epochs)).unwrap();
    for i in 0..32 {
        assert!(
            owner
                .queue_input(
                    &h.peer.transport.connection(&mut h.epochs),
                    h.focus,
                    tx(100 + i),
                    NativeLauncherInputKind::Text,
                    "x",
                    1000
                )
                .unwrap()
        );
    }
    assert_eq!(
        owner
            .service_inputs(&mut h.peer.transport.connection(&mut h.epochs), 1001)
            .unwrap(),
        16
    );
    let opening = h
        .peer
        .transport
        .connection(&mut h.epochs)
        .native_launcher_state()
        .unwrap()
        .0;
    let mut wrong = opening;
    wrong.opening += 1;
    assert!(
        owner
            .begin_close(
                &mut h.peer.transport.connection(&mut h.epochs),
                wrong,
                tx(200),
                ContentReason::Cancelled
            )
            .is_err()
    );
    assert_eq!(owner.pending_inputs(), 16);
    owner
        .begin_close(
            &mut h.peer.transport.connection(&mut h.epochs),
            opening,
            tx(200),
            ContentReason::Cancelled,
        )
        .unwrap();
    assert_eq!(owner.pending_inputs(), 0);
    assert!(
        h.peer
            .transport
            .connection(&mut h.epochs)
            .native_launcher_focus()
            .is_none()
    );
    h.peer.transport.poll_io(&mut h.epochs).unwrap();
    for i in 0..16 {
        let (transaction, ShellNativeLauncherRecord::Input(input)) =
            h.peer.read_native(&mut h.epochs)
        else {
            panic!("issued input retained")
        };
        assert_eq!(transaction, tx(100 + i));
        assert_eq!(input.text, "x");
    }
    // Closing owns revocation/Closed after the already-issued FIFO records.
    assert!(matches!(
        h.peer.read_native(&mut h.epochs).1,
        ShellNativeLauncherRecord::FocusRevoked(_)
    ));
    assert!(matches!(
        h.peer.read_native(&mut h.epochs).1,
        ShellNativeLauncherRecord::Closed(_)
    ));
}

#[test]
fn captured_text_and_escape_use_shared_dispatch_with_exact_focus_and_real_fifo() {
    let mut h = Harness::new();
    let mut owner =
        NativeLauncherContentService::new(&h.peer.transport.connection(&mut h.epochs)).unwrap();
    let mut capture = sophia_engine::LauncherCapture::default();
    capture.present_native(Some(h.focus));
    let key = |keycode| InputEventPacket {
        serial: 1,
        seat: SeatId::from_raw(1),
        device: DeviceId::from_raw(2),
        time_msec: 1,
        kind: InputEventKind::Key {
            keycode,
            pressed: true,
        },
        global_position: None,
        target_surface: None,
        local_position: None,
    };
    let text = capture
        .route(&key(30), Some("λ"), None, false, false)
        .1
        .unwrap();
    let mut stale = text.clone();
    stale.presentation_epoch += 1;
    assert!(
        !owner
            .dispatch_capture(
                &mut h.peer.transport.connection(&mut h.epochs),
                &stale,
                tx(100),
                1000
            )
            .unwrap()
    );
    assert_eq!(owner.pending_inputs(), 0);
    assert!(
        owner
            .dispatch_capture(
                &mut h.peer.transport.connection(&mut h.epochs),
                &text,
                tx(101),
                1000
            )
            .unwrap()
    );
    assert_eq!(
        owner
            .service_inputs(&mut h.peer.transport.connection(&mut h.epochs), 1001)
            .unwrap(),
        1
    );
    let escape = capture.route(&key(1), None, None, false, false).1.unwrap();
    assert!(
        owner
            .dispatch_capture(
                &mut h.peer.transport.connection(&mut h.epochs),
                &escape,
                tx(102),
                1002
            )
            .unwrap()
    );
    assert!(
        !owner
            .dispatch_capture(
                &mut h.peer.transport.connection(&mut h.epochs),
                &escape,
                tx(103),
                1003
            )
            .unwrap()
    );
    assert!(
        !owner
            .dispatch_capture(
                &mut h.peer.transport.connection(&mut h.epochs),
                &text,
                tx(104),
                1004
            )
            .unwrap()
    );
    h.peer.transport.poll_io(&mut h.epochs).unwrap();
    let (transaction, ShellNativeLauncherRecord::Input(input)) = h.peer.read_native(&mut h.epochs)
    else {
        panic!("input")
    };
    assert_eq!(transaction, tx(101));
    assert_eq!(input.text, "λ");
    assert!(matches!(
        h.peer.read_native(&mut h.epochs).1,
        ShellNativeLauncherRecord::FocusRevoked(_)
    ));
    let (transaction, ShellNativeLauncherRecord::Closed(_)) = h.peer.read_native(&mut h.epochs)
    else {
        panic!("close")
    };
    assert_eq!(transaction, tx(102));
}

#[test]
fn idle_missing_ack_closes_exact_opening_after_local_input_has_transferred() {
    let mut h = Harness::new();
    let mut owner =
        NativeLauncherContentService::new(&h.peer.transport.connection(&mut h.epochs)).unwrap();
    assert!(
        owner
            .queue_input(
                &h.peer.transport.connection(&mut h.epochs),
                h.focus,
                tx(100),
                NativeLauncherInputKind::Text,
                "x",
                1000
            )
            .unwrap()
    );
    assert_eq!(
        owner
            .service_inputs(&mut h.peer.transport.connection(&mut h.epochs), 1001)
            .unwrap(),
        1
    );
    assert_eq!(owner.pending_inputs(), 0);
    let deadline = 1001 + u64::from(limits().action_ack_timeout_ms) * 1000;
    assert!(
        !owner
            .service_input_deadlines(
                &mut h.peer.transport.connection(&mut h.epochs),
                tx(101),
                deadline - 1
            )
            .unwrap()
    );
    assert!(
        owner
            .service_input_deadlines(
                &mut h.peer.transport.connection(&mut h.epochs),
                tx(102),
                deadline
            )
            .unwrap()
    );
    assert!(
        owner
            .service_input_deadlines(
                &mut h.peer.transport.connection(&mut h.epochs),
                tx(103),
                deadline + 1
            )
            .unwrap()
    );
    assert!(
        h.peer
            .transport
            .connection(&mut h.epochs)
            .native_launcher_focus()
            .is_none()
    );
    let closed = h
        .peer
        .transport
        .connection(&mut h.epochs)
        .native_launcher_closed_opening()
        .unwrap();
    assert_eq!(closed.opening, h.focus.opening);
    assert_eq!(closed.grant, h.focus.grant);
    h.peer.transport.poll_io(&mut h.epochs).unwrap();
    assert!(matches!(
        h.peer.read_native(&mut h.epochs).1,
        ShellNativeLauncherRecord::Input(_)
    ));
    assert!(matches!(
        h.peer.read_native(&mut h.epochs).1,
        ShellNativeLauncherRecord::FocusRevoked(_)
    ));
    let (transaction, ShellNativeLauncherRecord::Closed(closed)) =
        h.peer.read_native(&mut h.epochs)
    else {
        panic!("close")
    };
    assert_eq!(transaction, tx(102));
    assert_eq!(closed.reason, ContentReason::Timeout as u16);
}
