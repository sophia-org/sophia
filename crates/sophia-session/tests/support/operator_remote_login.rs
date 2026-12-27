//! Login uses the real admission steps and exchange. The display, keyboard
//! and lock events below are supplied. Nothing in this test opens a seat.
use super::*;
use crate::live_session::operator_trial_display::{self, TrialDisplay};
use sophia_backend_live::{NativeDeviceCapabilities, NativeLibinputDeviceRecord};
use std::{os::fd::AsFd, thread::sleep};

const SEAT: SeatId = SeatId::from_raw(1);
const KEY: DeviceId = DeviceId::from_raw(256);

fn keyboard() -> NativeLibinputDeviceRecord {
    NativeLibinputDeviceRecord {
        device: KEY,
        capabilities: NativeDeviceCapabilities {
            keyboard: true,
            review_keys: true,
            ..Default::default()
        },
        origin: sophia_protocol::DeviceOrigin::Hardware,
    }
}

fn f12(pressed: bool) -> InputEventPacket {
    let now = rustix::time::clock_gettime(rustix::time::ClockId::Monotonic);
    let mut event = operator_trial_display::pause(KEY.raw(), pressed);
    event.time_msec = u64::from(
        (now.tv_sec as u32)
            .wrapping_mul(1000)
            .wrapping_add((now.tv_nsec / 1_000_000) as u32),
    );
    event.kind = InputEventKind::Key {
        keycode: 88,
        pressed,
    };
    event
}

#[test]
fn registered_confirmation_requires_a_fresh_hold_on_the_selected_keyboard() {
    let mut virtual_key = keyboard();
    virtual_key.origin = sophia_protocol::DeviceOrigin::Virtual;
    assert!(Confirmation::new(SEAT, &[KEY], &[virtual_key]).is_err());
    assert!(Confirmation::new(SEAT, &[], &[keyboard()]).is_err());
    let mut k = Confirmation::new(SEAT, &[KEY], &[keyboard()]).unwrap();
    assert!(!k.key(SEAT, KEY, true, f12(true).time_msec));
    assert!(!k.presented());
    sleep(Duration::from_millis(5));
    let time = f12(true).time_msec;
    assert!(!k.key(SEAT, DeviceId::from_raw(257), true, time));
    assert!(!k.key(SEAT, KEY, true, time.wrapping_sub(700)));
    assert!(k.key(SEAT, KEY, true, time));
    assert!(!k.key(SEAT, KEY, false, time));
    assert!(!k.presented());
}

#[test]
#[ignore = "child of the isolated registered relay launcher"]
fn remote_as_desktop() {
    assert_eq!(rustix::process::getuid().as_raw(), 12);
    assert!(File::open("test-host").is_err());
    assert!(File::open("receipts").is_err());
    let startup =
        RemoteStartup::receive(io::stdin().as_fd().try_clone_to_owned().unwrap()).unwrap();
    let resume = startup.resume();
    let local = SessionFactotum {
        agent: "/factotum".into(),
        user: "fixture".into(),
        pam_helper: "/pam-helper".into(),
        pam_service: "sophia-lock".into(),
    };
    let wake = sophia_wake::Wake::new().unwrap();
    let (authenticator, service) =
        lock_authenticator::start_session_authenticator(Some(&local), wake.notifier());
    let _guard = authenticator.unwrap();
    let mut launches = crate::launch_authentication::LaunchCoordinator::new(
        service,
        Arc::new(Mutex::new(NamespaceRegistry::new(31).unwrap())),
    );
    let end = Instant::now() + Duration::from_secs(6);
    while !launches.ready() {
        assert!(Instant::now() < end);
        launches.poll(Instant::now()).unwrap();
        sleep(Duration::from_millis(1));
    }
    let mut scripting = LiveControlState::with_service(None);
    scripting.remote = Some(
        Owner::new(
            startup,
            &mut launches,
            &local,
            wake.notifier(),
            None,
            std::path::Path::new("/usr/bin/bwrap"),
        )
        .unwrap(),
    );
    // Native output activation advances the epoch before the first review.
    scripting.interrupt_operator(crate::diagnostics::assistant::Stage::SeatChanged);
    let mut owner = scripting.remote.take().unwrap();
    assert!(
        owner.waiting(),
        "startup revoked the unstarted registration"
    );
    owner
        .select_keyboard(SEAT, &[keyboard()], |_| vec![KEY])
        .unwrap();
    let mut display = TrialDisplay::new();
    let mut lock = SessionLockState::new();
    let catalog = ControlCatalog {
        // The new WM may publish a different number of startup catalogs.
        generation: if resume { 6 } else { 5 },
        commands: vec![],
    };
    let mut held = std::collections::BTreeSet::new();
    let mut approved = false;
    let mut cover = None;
    loop {
        assert!(Instant::now() < end);
        let opening = owner
            .admission
            .advance(&mut display, &lock, &catalog, cover);
        if opening.is_err() && std::env::var("CASE").unwrap() == "disconnect" {
            assert!(approved && lock.holds_input() && display.presented().is_none());
            break;
        }
        let opening = opening.unwrap();
        if let Some((attempt, notice)) = opening {
            assert!(resume && approved);
            let cover = cover.unwrap();
            let shown = display.presented().unwrap();
            assert!(shown.confirms(&notice));
            let (mut holder, streams) = attempt
                .open(
                    &lock,
                    cover,
                    catalog.generation,
                    shown,
                    (SEAT, DeviceId::from_raw(99)),
                    None,
                )
                .unwrap();
            owner
                .admission
                .exchange
                .finish(Some(streams.unwrap()))
                .unwrap();
            crate::live_session::tests::registered_view(
                &mut holder,
                &lock,
                &display,
                catalog.generation,
                end,
            );
            assert!(holder.stop());
            assert!(lock.holds_input());
            assert!(display.coverage() == cover);
            break;
        }
        if !approved && display.presented().is_some() {
            let case = std::env::var("CASE").unwrap();
            if matches!(case.as_str(), "lost-launcher" | "revoke-review") {
                assert!(resume && matches!(owner.admission.step, Step::Review(_)));
                File::create_new(std::path::Path::new("/session-tmp").join(&case)).unwrap();
                let until = Instant::now() + Duration::from_secs(2);
                while owner
                    .admission
                    .advance(&mut display, &lock, &catalog, cover)
                    .is_ok()
                {
                    assert!(matches!(owner.admission.step, Step::Review(_)));
                    assert!(Instant::now() < until, "review survived {case}");
                    sleep(Duration::from_millis(5));
                }
                owner.finish().unwrap();
                return;
            }
            if case == "interrupt" {
                assert!(resume && matches!(owner.admission.step, Step::Review(_)));
                scripting.remote = Some(owner);
                scripting.interrupt_operator(crate::diagnostics::assistant::Stage::SeatChanged);
                let owner = scripting.remote.take().unwrap();
                assert!(matches!(owner.admission.step, Step::Ended));
                owner.finish().unwrap();
                return;
            }
            // One more owner turn records retirement of the review.
            assert!(
                owner
                    .admission
                    .advance(&mut display, &lock, &catalog, cover)
                    .unwrap()
                    .is_none()
            );
            let shown = display.presented().unwrap();
            assert!(shown.presented_lines().iter().any(|s| s.contains("F12")));
            for press in [true, false] {
                sleep(Duration::from_millis(if press { 5 } else { 1050 }));
                let mut keys = vec![f12(press)];
                owner.preempt(&mut held, &mut keys);
                assert!(keys.is_empty());
                assert!(!matches!(owner.admission.step, Step::Ended));
            }
            assert!(held.is_empty());
            approved = true;
        }
        if owner.armed() {
            assert!(approved && resume);
            assert!(display.presented().is_none());
            let shortcut = |pressed| {
                [125, 38]
                    .map(|keycode| InputEventPacket {
                        kind: InputEventKind::Key { keycode, pressed },
                        ..f12(pressed)
                    })
                    .to_vec()
            };
            let mut down = shortcut(true);
            owner.preempt(&mut held, &mut down);
            assert_eq!(down.len(), 2);
            lock.lock().unwrap();
            owner.lock_started(2);
            let target = display.lock(lock.cover_epoch().unwrap());
            // Scanout can retire before the input epoch. Neither condition
            // alone may start the relay, and neither cancels the approval.
            assert!(!lock.observe_covered(Some(target.presented.epoch), false));
            assert!(
                owner
                    .admission
                    .advance(&mut display, &lock, &catalog, Some(target))
                    .unwrap()
                    .is_none()
            );
            assert!(matches!(owner.admission.step, Step::Armed(..)));
            assert!(lock.observe_covered(Some(target.presented.epoch), true));
            assert!(
                owner
                    .admission
                    .advance(&mut display, &lock, &catalog, Some(target))
                    .unwrap()
                    .is_none()
            );
            assert!(matches!(owner.admission.step, Step::Armed(..)));
            let mut up = shortcut(false);
            owner.preempt(&mut held, &mut up);
            assert_eq!(up.len(), 2);
            assert!(matches!(owner.admission.step, Step::Armed(..)));
            cover = Some(target);
        }
        if matches!(owner.admission.step, Step::Ended) {
            assert!(!resume && approved);
            break;
        }
        sleep(Duration::from_millis(1));
    }
    owner.finish().unwrap();
}
