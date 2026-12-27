//! Feed modeled batches at the native routing boundary. This tests Session
//! state and routing only. It supplies no physical-device evidence.
use super::*;
use crate::live_session::{preempt_operator, preempt_operator_batch};
use sophia_backend_live::{NativeDeviceCapabilities, NativeLibinputDeviceRecord};
use sophia_engine::{WmShortcutRegistry, WmShortcutRouter};
use sophia_protocol::{DeviceId, InputEventKind, InputEventPacket, SeatId};

const SEAT: SeatId = SeatId::from_raw(1);
const KEYBOARD: DeviceId = DeviceId::from_raw(256);

fn device() -> NativeLibinputDeviceRecord {
    NativeLibinputDeviceRecord {
        device: KEYBOARD,
        capabilities: NativeDeviceCapabilities {
            keyboard: true,
            review_keys: true,
            ..Default::default()
        },
        origin: sophia_protocol::DeviceOrigin::Hardware,
    }
}

pub(super) fn pin(seat: &mut AuthenticatedSeat) {
    seat.bind_owner_keyboards(SEAT, &[KEYBOARD], &[device()])
        .unwrap();
}

pub(in crate::live_session::tests::operator_admission) fn pin_handoff(
    seat: &mut AuthenticatedSeat,
) {
    // The launcher passes an empty directory. Supply only the sysfs match
    // and roster here, keeping the real handoff and one-shot selection.
    seat.select_owner_keyboard(SEAT, true, &[device()], |node| {
        assert!(
            rustix::io::fcntl_getfd(node)
                .unwrap()
                .contains(rustix::io::FdFlags::CLOEXEC)
        );
        assert!(
            rustix::fs::fcntl_getfl(node)
                .unwrap()
                .contains(rustix::fs::OFlags::PATH)
        );
        vec![KEYBOARD]
    })
    .unwrap();
    assert!(
        seat.select_owner_keyboard(SEAT, true, &[device()], |_| panic!("reused node"))
            .is_err()
    );
}

pub(in crate::live_session::tests::operator_admission) fn refuse_handoffs(
    f: &Fixture,
    policies: &std::fs::File,
    receipts: &std::fs::File,
) {
    use rustix::fs::{Mode, OFlags, open};
    use std::os::fd::AsFd;
    let node = open("/tmp", OFlags::PATH | OFlags::CLOEXEC, Mode::empty()).unwrap();
    for (i, (native, resolved)) in [
        (false, Some(KEYBOARD)),
        (true, None),
        (true, Some(DeviceId::from_raw(257))),
    ]
    .into_iter()
    .enumerate()
    {
        let scope = CheckpointScope {
            owner: NonZeroU64::new(20 + i as u64).unwrap(),
            ..checkpoint_scope(Desktop::Personal)
        };
        let (_owner, file) = scope.create(policies, receipts).unwrap();
        let (console, _peer) = UnixStream::pair().unwrap();
        let fds = [file.as_fd(), console.as_fd(), node.as_fd()];
        let handoff = send_handoff(&fds, 2, 33, true, 0).unwrap();
        let mut seat = handoff.open(Desktop::Personal, &f.coordinator).unwrap();
        assert!(
            seat.select_owner_keyboard(SEAT, native, &[device()], |_| {
                assert!(native);
                resolved.into_iter().collect()
            })
            .is_err()
        );
        assert!(
            seat.select_owner_keyboard(SEAT, true, &[device()], |_| vec![KEYBOARD])
                .is_err()
        );
    }
}

fn key(pressed: bool) -> InputEventPacket {
    let t = rustix::time::clock_gettime(rustix::time::ClockId::Monotonic);
    let ms = (t.tv_sec as u32)
        .wrapping_mul(1000)
        .wrapping_add((t.tv_nsec / 1_000_000) as u32);
    InputEventPacket {
        seat: SEAT,
        device: KEYBOARD,
        serial: if pressed { 1 } else { 2 },
        kind: InputEventKind::Key {
            keycode: 88,
            pressed,
        },
        time_msec: u64::from(ms),
        global_position: None,
        target_surface: None,
        local_position: None,
    }
}

fn shortcuts() -> WmShortcutRouter {
    WmShortcutRouter::new(
        WmShortcutRegistry::new(
            &[],
            sophia_protocol::WmCapabilities::all_supported(),
            1,
            sophia_protocol::WmChromePolicy::default(),
        )
        .unwrap(),
    )
}

fn button(keycode: u32, pressed: bool) -> InputEventPacket {
    InputEventPacket {
        kind: InputEventKind::Key { keycode, pressed },
        ..key(pressed)
    }
}

#[test]
fn only_plain_f9_from_the_selected_keyboard_requests_the_attended_review() {
    let stages = status::recorded(|recorder| {
        let (_f, mut seat, _, _) = fixture();
        let _owner = console(&mut seat);
        seat.test_button();
        seat.record_assistant(recorder).unwrap();
        let mut held = Default::default();
        let mut router = shortcuts();
        let pair = [button(67, true), button(67, false)];
        let mut events = pair.to_vec();
        preempt_operator_batch(Some(&mut seat), &mut held, &mut events, Some(&router));
        assert_eq!(events, pair);
        seat.set_request_key(RequestKey::F9).unwrap();
        preempt_operator(Some(&mut seat), &mut held, &mut events);
        assert_eq!(events, pair, "no shortcut state");
        let other = DeviceId::from_raw(257);
        for event in &mut events {
            event.device = other;
        }
        preempt_operator_batch(Some(&mut seat), &mut held, &mut events, Some(&router));
        assert_eq!(events.len(), 2);
        for modifier in [42, 54, 29, 97, 56, 100, 125, 126] {
            let _ = router.key_event(SEAT, other, modifier, true, 0).decline();
            let mut events = pair.to_vec();
            preempt_operator_batch(Some(&mut seat), &mut held, &mut events, Some(&router));
            assert_eq!(events, pair);
            let _ = router.key_event(SEAT, other, modifier, false, 1).decline();
        }
        let mut events = vec![button(67, true), button(42, true)];
        preempt_operator_batch(Some(&mut seat), &mut held, &mut events, Some(&router));
        assert!(matches!(events.as_slice(), [e] if e.kind == button(42, true).kind));
        let mut release = vec![button(67, false)];
        preempt_operator_batch(Some(&mut seat), &mut held, &mut release, Some(&router));
        assert!(release.is_empty());
        assert!(held.is_empty() && !seat.button_pending());
        local_key(&mut seat, 67);
    });
    assert_eq!(stages, "InputInterrupted\nRequested\nEnd\n");
}

#[test]
fn ctrl_alt_f9_reaches_vt9_across_poll_boundaries() {
    use crate::session_keyboard::{VirtualTerminalChordAction, VirtualTerminalChordState};
    let (_f, mut seat, _, _) = fixture();
    let _owner = console(&mut seat);
    seat.test_button();
    seat.set_request_key(RequestKey::F9).unwrap();
    for width in 1..=3 {
        let mut held = Default::default();
        let mut router = shortcuts();
        let mut vt = VirtualTerminalChordState::default();
        let mut activations = Vec::new();
        // Release the modifiers first. F9 up must still reach the VT handler.
        let chord = [
            button(29, true),
            button(56, true),
            button(67, true),
            button(29, false),
            button(56, false),
            button(67, false),
        ];
        for batch in chord.chunks(width) {
            let mut events = batch.to_vec();
            preempt_operator_batch(Some(&mut seat), &mut held, &mut events, Some(&router));
            assert_eq!(events, batch);
            for event in events {
                let InputEventKind::Key { keycode, pressed } = event.kind else {
                    unreachable!()
                };
                match vt.observe_at_device(KEYBOARD, keycode, pressed, event.time_msec) {
                    VirtualTerminalChordAction::Activate(n) => activations.push(n),
                    VirtualTerminalChordAction::Pass => {
                        let _ = router
                            .key_event(SEAT, KEYBOARD, keycode, pressed, event.time_msec)
                            .decline();
                    }
                    VirtualTerminalChordAction::Consume => {}
                }
            }
        }
        assert_eq!(activations, [9]);
        assert!(held.is_empty() && !seat.button_pending());
    }
}

pub(in crate::live_session::tests::operator_admission) fn check_button_routing(
    seat: &mut AuthenticatedSeat,
    enabled: bool,
) {
    for device in [DeviceId::from_raw(257), KEYBOARD] {
        let mut held = Default::default();
        let mut events = [true, false]
            .map(|pressed| InputEventPacket {
                device,
                kind: InputEventKind::Key {
                    keycode: 0x247,
                    pressed,
                },
                ..key(pressed)
            })
            .to_vec();
        preempt_operator(Some(seat), &mut held, &mut events);
        assert_eq!(events.is_empty(), enabled && device == KEYBOARD);
        assert!(held.is_empty());
        assert!(!seat.button_pending(), "a tap cannot invoke an Assistant");
    }
}

pub(in crate::live_session::tests::operator_admission) fn local_request(
    seat: &mut AuthenticatedSeat,
) {
    let key = seat.request_key(SEAT, KEYBOARD).unwrap();
    local_key(seat, key as u32);
}

pub(in crate::live_session::tests::operator_admission) fn local_key(
    seat: &mut AuthenticatedSeat,
    keycode: u32,
) {
    hold_key(seat, keycode, |_| {
        if matches!(keycode, 0x247 | 70 | 67) {
            std::thread::sleep(Duration::from_millis(1050));
        }
    });
}

pub(in crate::live_session::tests::operator_admission) fn hold_key(
    seat: &mut AuthenticatedSeat,
    keycode: u32,
    mut while_down: impl FnMut(&mut AuthenticatedSeat),
) {
    let mut held = Default::default();
    let router = shortcuts();
    for pressed in [true, false] {
        if !pressed {
            while_down(seat);
        }
        let mut events = vec![button(keycode, pressed)];
        preempt_operator_batch(Some(seat), &mut held, &mut events, Some(&router));
        assert!(events.is_empty());
    }
    assert!(held.is_empty());
    assert_eq!(seat.button_pending(), matches!(keycode, 0x247 | 70 | 67));
}

#[test]
fn a_rejected_hold_reports_its_cause_once_and_never_requests_access() {
    use crate::diagnostics::assistant::Stage;
    let stages = status::recorded(|recorder| {
        let (f, mut seat, lock, catalog) = fixture();
        let _owner = console(&mut seat);
        seat.test_button();
        seat.set_request_key(RequestKey::ScrollLock).unwrap();
        seat.record_assistant(recorder).unwrap();
        let mut held = Default::default();
        let scroll = |pressed| InputEventPacket {
            kind: InputEventKind::Key {
                keycode: 70,
                pressed,
            },
            ..key(pressed)
        };
        let mut auth = Some(f);
        for case in [
            "tap",
            "stale",
            "motion",
            "display",
            "lock",
            "stop",
            "authority",
        ] {
            let mut down = vec![scroll(true)];
            preempt_operator(Some(&mut seat), &mut held, &mut down);
            assert!(down.is_empty());
            let mut up = scroll(false);
            match case {
                "tap" => (),
                "stale" => up.time_msec = u64::from((up.time_msec as u32).wrapping_sub(501)),
                "motion" => {
                    let mut motion = vec![InputEventPacket {
                        kind: InputEventKind::PointerMotion,
                        ..key(false)
                    }];
                    preempt_operator(Some(&mut seat), &mut held, &mut motion);
                    assert_eq!(motion.len(), 1);
                    std::thread::sleep(Duration::from_millis(1050));
                    up = scroll(false);
                }
                "display" => seat.interrupt_with(Stage::DisplayUnavailable),
                "lock" => {
                    let mut locked = SessionLockState::new();
                    locked.lock().unwrap();
                    seat.observe(&locked, catalog.generation);
                }
                "stop" => seat.interrupt_with(Stage::SessionStopping),
                "authority" => {
                    drop(auth.take());
                    seat.observe(&lock, catalog.generation);
                }
                _ => unreachable!(),
            }
            let mut up = vec![up];
            preempt_operator(Some(&mut seat), &mut held, &mut up);
            assert!(up.is_empty() && held.is_empty());
            assert!(!seat.button_pending() && !seat.admission_pending());
            assert!(seat.try_request(&lock, catalog.generation).is_none());
        }
    });
    assert_eq!(
        stages,
        "HoldTooShort\nHoldStale\nInputInterrupted\nDisplayUnavailable\nSeatChanged\nSessionStopping\nAuthorityUnavailable\nEnd\n"
    );
}

#[test]
fn f9_cue_failure_is_advisory_and_never_retried_or_counted_as_coverage() {
    struct Fails(u32);
    impl OperatorDisplay for Fails {
        fn set_notice(
            &mut self,
            _: Option<sophia_backend_live::LiveSessionNotice>,
        ) -> io::Result<()> {
            self.0 += 1;
            Err(io::Error::other("display unavailable"))
        }
        fn presented(&mut self) -> Option<sophia_backend_live::PresentedSessionNotice<'_>> {
            panic!("an F9 cue cannot supply a receipt")
        }
    }
    let stages = status::recorded(|recorder| {
        let (_f, mut seat, _, _) = fixture();
        let _owner = console(&mut seat);
        seat.test_button();
        seat.set_request_key(RequestKey::F9).unwrap();
        seat.record_assistant(recorder).unwrap();
        hold_key(&mut seat, 67, |seat| {
            let mut display = Fails(0);
            assert!(!seat.needs_notice());
            std::thread::sleep(Duration::from_millis(1050));
            assert!(seat.needs_notice());
            for _ in 0..2 {
                assert!(seat.present_on(&mut display).unwrap().is_none());
                assert!(
                    !seat.button_pending()
                        && !seat.admission_pending()
                        && !seat.reviewing_locally()
                );
            }
            assert_eq!(display.0, 1);
        });
        assert!(!seat.needs_notice());
    });
    assert_eq!(stages, "Requested\nEnd\n");
}

#[test]
fn late_release_differs_from_an_unfinished_hold_at_the_next_input() {
    for release in [true, false] {
        let stages = status::recorded(|recorder| {
            let (_f, mut seat, _, _) = fixture();
            let _owner = console(&mut seat);
            seat.test_button();
            seat.set_request_key(RequestKey::F9).unwrap();
            seat.record_assistant(recorder).unwrap();
            let mut held = Default::default();
            let router = shortcuts();
            for pressed in [true, false] {
                if !pressed {
                    std::thread::sleep(Duration::from_millis(1050));
                    assert!(seat.needs_notice());
                    std::thread::sleep(Duration::from_millis(3550));
                    assert!(!seat.needs_notice());
                    std::thread::sleep(Duration::from_secs(1));
                }
                let mut event = key(pressed);
                if pressed || release {
                    event = button(67, pressed);
                }
                preempt_operator_batch(Some(&mut seat), &mut held, &mut vec![event], Some(&router));
            }
            assert!(!seat.button_pending() && !seat.admission_pending());
        });
        assert_eq!(
            stages,
            if release {
                "HoldTooLong\nEnd\n"
            } else {
                "HoldExpired\nEnd\n"
            }
        );
    }
}

pub(in crate::live_session::tests::operator_admission) fn confirm(seat: &mut AuthenticatedSeat) {
    let mut held = Default::default();
    for (pressed, delay) in [(true, 5), (false, 1050)] {
        std::thread::sleep(Duration::from_millis(delay));
        let mut events = vec![key(pressed)];
        preempt_operator(Some(seat), &mut held, &mut events);
        assert!(events.is_empty());
        assert!(seat.reviewing_locally());
    }
    assert!(held.is_empty());
}

#[test]
fn personal_console_requires_a_pinned_native_keyboard() {
    let (_f, mut seat, lock, c) = fixture();
    let (session, _owner) = UnixStream::pair().unwrap();
    assert!(
        seat.bind_owner_keyboards(SEAT, &[KEYBOARD], &[device()])
            .is_err()
    );
    seat.bind_owner(session).unwrap();
    let who = Signer::new(42);
    let enroll = || Request::Enroll(who.policy(c.clone()));
    assert!(seat.begin(enroll(), who.peer(), &lock, &c).is_err());
    for record in [
        NativeLibinputDeviceRecord {
            device: DeviceId::from_raw(3),
            ..device()
        },
        NativeLibinputDeviceRecord {
            origin: sophia_protocol::DeviceOrigin::Virtual,
            ..device()
        },
        NativeLibinputDeviceRecord {
            capabilities: NativeDeviceCapabilities {
                keyboard: true,
                ..Default::default()
            },
            ..device()
        },
    ] {
        assert!(
            seat.bind_owner_keyboards(SEAT, &[record.device], &[record])
                .is_err()
        );
    }
    assert!(seat.bind_owner_keyboards(SEAT, &[KEYBOARD], &[]).is_err());
    pin(&mut seat);
    assert!(
        seat.bind_owner_keyboards(SEAT, &[KEYBOARD], &[device()])
            .is_err()
    );
    who.prove(&mut seat, enroll(), &lock, &c);
    let mut held = Default::default();
    let mut events = vec![InputEventPacket {
        kind: InputEventKind::DeviceRemoved,
        ..key(false)
    }];
    preempt_operator(Some(&mut seat), &mut held, &mut events);
    assert_eq!(events.len(), 1);
    assert!(seat.begin(enroll(), who.peer(), &lock, &c).is_err());
    assert!(
        seat.bind_owner_keyboards(SEAT, &[KEYBOARD], &[device()])
            .is_err()
    );
}

#[test]
fn seat_review_requires_one_present_physical_keyboard_for_the_whole_gesture() {
    let (_f, mut seat, lock, c) = fixture();
    let (session, owner) = UnixStream::pair().unwrap();
    seat.bind_owner(session).unwrap();
    let other = DeviceId::from_raw(257);
    let virtual_id = DeviceId::from_raw(258);
    let inventory = [
        device(),
        NativeLibinputDeviceRecord {
            device: other,
            ..device()
        },
        NativeLibinputDeviceRecord {
            device: virtual_id,
            origin: sophia_protocol::DeviceOrigin::Virtual,
            ..device()
        },
    ];
    seat.bind_owner_keyboards(SEAT, &[KEYBOARD, other, virtual_id], &inventory)
        .unwrap();
    let who = Signer::new(42);
    let enroll = || Request::Enroll(who.policy(c.clone()));
    who.prove(&mut seat, enroll(), &lock, &c);
    let mut display = TrialDisplay::new();
    request(&mut seat, &mut display, &owner, &lock, &c, "enroll");
    std::thread::sleep(Duration::from_millis(5));
    let down = key(true).time_msec;
    assert!(!seat.review_key(SEAT, virtual_id, true, down));
    assert!(seat.review_key(SEAT, other, true, down));
    std::thread::sleep(Duration::from_millis(1050));
    let up = key(false).time_msec;
    assert!(!seat.review_key(SEAT, KEYBOARD, false, up));
    assert!(seat.review_key(SEAT, other, false, up));
    seat.owner_device_removed(other);
    seat.owner_device_removed(KEYBOARD);
    assert!(
        seat.bind_owner_keyboards(SEAT, &[other], &inventory)
            .is_err()
    );
}

#[test]
fn invalid_gestures_end_review_and_cannot_leave_a_release_for_the_application() {
    let (_f, mut seat, lock, c) = fixture();
    let mut owner = console(&mut seat);
    let mut display = TrialDisplay::new();
    let who = Signer::new(42);
    let mut held = Default::default();
    let mut ordinary = vec![key(true), key(false)];
    let original = ordinary.clone();
    preempt_operator(Some(&mut seat), &mut held, &mut ordinary);
    assert_eq!(ordinary, original);
    for case in [
        "before display",
        "queued",
        "old",
        "future",
        "other device",
        "other seat",
        "repeat",
        "short",
        "pause",
        "ordinary",
        "extra reply",
    ] {
        who.prove(&mut seat, Request::Enroll(who.policy(c.clone())), &lock, &c);
        let queued = key(true);
        if case != "before display" {
            let token = request(&mut seat, &mut display, &owner, &lock, &c, "enroll");
            owner.write_all(&[&b"E"[..], &token].concat()).unwrap();
            assert!(
                seat.poll_owner(display.receipt(), None, &lock, &c)
                    .unwrap()
                    .is_none()
            );
        }
        std::thread::sleep(Duration::from_millis(3));
        let mut down = key(true);
        match case {
            "queued" => down = queued,
            "old" => down.time_msec = u64::from((down.time_msec as u32).wrapping_sub(1000)),
            "future" => down.time_msec = u64::from((down.time_msec as u32).wrapping_add(1000)),
            "other device" => down.device = DeviceId::from_raw(257),
            "other seat" => down.seat = SeatId::from_raw(2),
            _ => (),
        }
        let mut events = vec![down.clone()];
        match case {
            "repeat" => events.push(down.clone()),
            "pause" => {
                for pressed in [true, false] {
                    events.push(InputEventPacket {
                        kind: InputEventKind::Key {
                            keycode: 119,
                            pressed,
                        },
                        ..key(pressed)
                    });
                }
            }
            "ordinary" => events.push(InputEventPacket {
                kind: InputEventKind::PointerMotion,
                ..key(false)
            }),
            _ => (),
        }
        preempt_operator(Some(&mut seat), &mut held, &mut events);
        if case == "ordinary" {
            assert_eq!(events.len(), 1);
            assert_eq!(events[0].kind, InputEventKind::PointerMotion);
        } else {
            assert!(events.is_empty());
        }
        assert_eq!(
            seat.needs_notice(),
            matches!(case, "short" | "extra reply"),
            "{case}"
        );
        if case == "extra reply" {
            owner.write_all(b"!").unwrap();
            assert!(seat.poll_owner(display.receipt(), None, &lock, &c).is_err());
        }
        let mut up = vec![InputEventPacket {
            device: down.device,
            seat: down.seat,
            ..key(false)
        }];
        preempt_operator(Some(&mut seat), &mut held, &mut up);
        assert!(up.is_empty() && held.is_empty(), "{case}");
        assert!(!seat.needs_notice(), "{case}");
        assert!(seat.begin(who.request(), who.peer(), &lock, &c).is_err());
    }
}

#[test]
fn gesture_alone_cannot_enroll_or_cross_a_lost_display() {
    let (_f, mut seat, lock, c) = fixture();
    let mut owner = console(&mut seat);
    let mut display = TrialDisplay::new();
    let who = Signer::new(42);
    who.prove(&mut seat, Request::Enroll(who.policy(c.clone())), &lock, &c);
    let token = request(&mut seat, &mut display, &owner, &lock, &c, "enroll");
    confirm(&mut seat);
    assert!(
        seat.poll_owner(display.receipt(), None, &lock, &c)
            .unwrap()
            .is_none()
    );
    assert!(seat.reviewing_locally());
    display.clear();
    owner.write_all(&[&b"E"[..], &token].concat()).unwrap();
    seat.observe(&lock, c.generation);
    assert!(!seat.needs_notice());
    assert!(seat.begin(who.request(), who.peer(), &lock, &c).is_err());
}

#[cfg(feature = "operator-trial")]
#[test]
fn attended_window_input_requires_the_selected_keyboard_even_with_a_supervisor_reply() {
    let (f, mut personal, lock, mut catalog) = fixture();
    catalog.commands.clear();
    let who = Signer::new(42);
    let mut policy = who.policy(catalog.clone());
    policy.consent = AssistantConsent::AskEveryTime;
    policy.profile = sophia_runtime::OperatorProfile::Isolated;
    policy.window_access = Some(WindowAccess::Input);
    let enroll = || Request::Enroll(policy.clone());
    assert!(
        personal
            .begin(enroll(), who.peer(), &lock, &catalog)
            .is_err()
    );
    let mut seat = AuthenticatedSeat::new(Desktop::Disposable, &f.coordinator).unwrap();
    let (session, mut owner) = UnixStream::pair().unwrap();
    seat.bind_owner(session).unwrap();
    use rustix::fs::{Mode, OFlags, open};
    let node = open("/tmp", OFlags::PATH | OFlags::CLOEXEC, Mode::empty()).unwrap();
    seat.require_trial_review(node.into()).unwrap();
    assert!(seat.begin(enroll(), who.peer(), &lock, &catalog).is_err());
    pin_handoff(&mut seat);
    who.prove(&mut seat, enroll(), &lock, &catalog);
    let mut display = TrialDisplay::new();
    let receipt = seat.present_on(&mut display).unwrap().unwrap();
    assert!(
        seat.poll_owner(receipt, None, &lock, &catalog)
            .unwrap()
            .is_none()
    );
    let mut line = String::new();
    BufReader::new(&owner).read_line(&mut line).unwrap();
    let frame: serde_json::Value = serde_json::from_str(&line).unwrap();
    assert_eq!(frame["stage"], "enroll");
    let proof: [u8; 16] = serde_json::from_value(frame["receipt"].clone()).unwrap();
    owner.write_all(&[&b"E"[..], &proof].concat()).unwrap();
    assert!(
        seat.poll_owner(display.receipt(), None, &lock, &catalog)
            .unwrap()
            .is_none()
    );
    confirm(&mut seat);
    assert!(matches!(
        seat.poll_owner(display.receipt(), None, &lock, &catalog)
            .unwrap(),
        Some(OwnerEvent::Enrolled)
    ));
}
