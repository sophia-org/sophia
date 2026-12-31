//! A focused application and the same keyboard ledger on every turn.
use super::*;
use sophia_protocol::InputEventKind::Key;

pub(in crate::live_session) struct Desktop {
    keys: OverlayKeys,
    pub(in crate::live_session) capture: LauncherCapture,
    keyboard: LauncherKeyboard,
    focus: InputFocusState,
    app: [CommittedSurfaceState; 1],
}

impl Desktop {
    pub(in crate::live_session) fn new() -> Self {
        let surface = SurfaceId::new(13, 1);
        let app = [CommittedSurfaceState {
            surface,
            committed_generation: 1,
            geometry: Rect {
                x: 0,
                y: 0,
                width: 64,
                height: 32,
            },
            content: sophia_protocol::SurfaceContentSet::singleton(
                BufferSource::CpuBuffer { handle: 1 },
                Size {
                    width: 64,
                    height: 32,
                },
            ),
            damage: Region::empty(),
        }];
        let mut focus = InputFocusState::new();
        focus.focus_surface(SeatId::from_raw(1), surface, &app);
        Self {
            app,
            focus,
            keys: OverlayKeys::new(),
            capture: LauncherCapture::default(),
            keyboard: LauncherKeyboard::new(
                "evdev",
                "pc105",
                "us",
                "",
                "",
                std::ffi::OsStr::new("C.UTF-8"),
            )
            .unwrap(),
        }
    }

    pub(in crate::live_session) fn sync(
        &mut self,
        owner: &mut metadata_shell::component_session::ShellComponentSession,
        catalog: &component_catalog::ComponentCatalog,
    ) {
        component_service::synchronize_native_capture(
            owner,
            catalog,
            &mut self.capture,
            &mut self.keyboard,
            &mut self.keys.repeat,
        )
        .unwrap();
    }

    pub(in crate::live_session) fn route(
        &mut self,
        events: Vec<InputEventPacket>,
        expected: &[InputEventKind],
    ) -> PhysicalInputRouteReport {
        let (report, sent) = self.keys.route(
            events,
            &mut self.capture,
            &mut self.keyboard,
            &mut Default::default(),
            &self.focus,
            &self.app,
        );
        assert_eq!(
            sent,
            expected
                .iter()
                .map(|&kind| (self.app[0].surface, kind))
                .collect::<Vec<_>>()
        );
        report
    }

    pub(in crate::live_session) fn silent(&mut self, events: Vec<InputEventPacket>) {
        let report = self.route(events, &[]);
        assert!(report.launcher_events.is_empty());
        assert!(report.deferred_key_presses.is_empty());
    }

    pub(in crate::live_session) fn pulse(&mut self, expected_device: Option<u64>) {
        let (sender, receiver) = sync_channel(2);
        let report = route_due_key_repeat(
            &mut self.keys.repeat,
            SeatId::from_raw(1),
            5000,
            PhysicalInputRoutingMode::Full,
            &self.focus,
            &self.app,
            &self.keys.client,
            &sender,
            &mut self.keys.next,
        )
        .unwrap();
        assert_eq!(report.routed, usize::from(expected_device.is_some()));
        assert_eq!(
            receiver
                .try_recv()
                .ok()
                .map(|event| event.request.device.raw()),
            expected_device
        );
    }

    fn reset(&mut self) {
        self.capture.present(None, 0, &[], true);
        self.capture.reset_keys(SeatId::from_raw(1));
        locked::reset_desktop_keyboard_for_lock(
            SeatId::from_raw(1),
            self.keys.shortcuts.as_mut(),
            &mut self.keys.modifiers,
            &mut self.keyboard,
        );
    }
}

pub(in crate::live_session) fn key(device: u64, keycode: u32, pressed: bool) -> InputEventPacket {
    InputEventPacket {
        serial: 1,
        seat: SeatId::from_raw(1),
        device: DeviceId::from_raw(device),
        time_msec: 1,
        kind: Key { keycode, pressed },
        global_position: None,
        target_surface: None,
        local_position: None,
    }
}

#[test]
fn the_opener_precedes_acceptance_and_protected_shortcuts_still_work() {
    let mut d = Desktop::new();
    let opener = WmActionId::from_raw(7);
    let lock = WmActionId::from_raw(u64::MAX - 2);
    let bindings =
        [(opener, 57), (lock, 1)].map(|(action, keycode)| sophia_protocol::WmBindingRegistration {
            action,
            keycode,
            modifiers: WmModifierMask {
                bits: WmModifierMask::SUPER,
            },
        });
    d.keys.shortcuts = Some(WmShortcutRouter::new(
        sophia_engine::WmShortcutRegistry::new(
            &bindings,
            sophia_protocol::WmCapabilities::all_supported(),
            1,
            sophia_protocol::WmChromePolicy::default(),
        )
        .unwrap(),
    ));
    let down = key(1, 125, true);
    let up = key(1, 125, false);
    let letter = key(1, 30, true);
    let release = key(1, 30, false);
    let report = d.route(
        vec![
            down.clone(),
            key(1, 57, true),
            key(1, 57, true),
            key(1, 57, false),
            up.clone(),
            letter.clone(),
            release.clone(),
        ],
        &[down.kind, up.kind, letter.kind, release.kind],
    );
    assert_eq!(report.wm_actions, [opener]);
    d.capture.wait_for_native_focus(true);
    let report = d.route(
        vec![
            letter,
            release,
            down.clone(),
            key(1, 1, true),
            key(1, 1, false),
            up.clone(),
        ],
        &[down.kind, up.kind],
    );
    assert_eq!(report.wm_actions, [lock]);
    assert!(report.launcher_events.is_empty());
}

#[test]
fn a_deferred_press_keeps_its_owner_but_does_not_restart_repeat() {
    let mut d = Desktop::new();
    d.keys.mode = PhysicalInputRoutingMode::ControlPlaneOnly;
    let down = key(1, 30, true);
    let up = key(1, 30, false);
    assert_eq!(
        d.route(vec![down.clone()], &[]).deferred_key_presses.len(),
        1
    );
    d.capture.wait_for_native_focus(true);
    d.silent(vec![key(2, 31, true)]);
    d.keys.mode = PhysicalInputRoutingMode::Full;
    d.route(vec![], &[down.kind]);
    d.pulse(None);
    d.route(vec![up.clone(), key(2, 31, false)], &[up.kind]);
}

#[test]
fn device_removal_does_not_settle_the_other_keyboards_press() {
    let mut d = Desktop::new();
    d.capture.wait_for_native_focus(true);
    let a = key(1, 30, true);
    let b = key(2, 30, true);
    d.silent(vec![
        a.clone(),
        b.clone(),
        InputEventPacket {
            kind: InputEventKind::DeviceRemoved,
            ..a.clone()
        },
    ]);
    assert!(!d.capture.owns_key(a.seat, a.device, 30));
    assert!(d.capture.owns_key(b.seat, b.device, 30));
    d.capture.wait_for_native_focus(false);
    d.silent(vec![b, key(2, 30, false)]);
}

#[test]
fn a_private_release_during_a_question_or_lock_cannot_eat_a_fresh_press() {
    use crate::live_session::tests::session_question_route_tests as question;
    use crate::session_question::Choice;
    for takeover in [false, true] {
        let mut d = Desktop::new();
        d.capture.wait_for_native_focus(true);
        let letter = key(1, 30, true);
        let release = key(1, 30, false);
        d.silent(vec![letter.clone()]);
        d.reset();
        let now = Instant::now();
        let mut open = question::open(now);
        let mut pointer = Default::default();
        if takeover {
            d.reset();
            let keyboard = sophia_engine::SessionLockKeyboard::new(
                "evdev",
                "pc105",
                "us",
                "",
                "",
                std::ffi::OsStr::new("C.UTF-8"),
            )
            .unwrap();
            let mut lock = crate::session_lock_input::SessionLockInput::new(keyboard).unwrap();
            let (sender, receiver) = sync_channel(2);
            let report = locked::route_locked_input(
                vec![release],
                &mut lock,
                &mut d.keys.client,
                &sender,
                &mut d.keys.modifiers,
                &mut d.keys.repeat,
                &mut EmergencyChordState::awaiting_arm(),
                &mut VirtualTerminalChordState::default(),
                &mut PhysicalKeyboardCoverage::default(),
                &mut Default::default(),
                &mut d.keys.next,
                10,
            )
            .unwrap();
            assert_eq!(report.events, 0);
            assert!(receiver.try_recv().is_err());
        } else {
            question::route(
                &mut open,
                &mut pointer,
                &[
                    (release.kind, None),
                    (key(1, 1, true).kind, None),
                    (key(1, 1, false).kind, None),
                ],
            );
            assert_eq!(open.question.answer(true, now), Some(Choice::Cancel));
            d.reset();
        }
        d.silent(vec![]);
        d.route(vec![letter.clone()], &[letter.kind]);
        d.pulse(Some(1));
    }
}
