use super::*;
use crate::live_session::*;
use sophia_engine::{LauncherCapture, LauncherInput, LauncherKeyboard};

fn route_overlay_input(
    events: Vec<InputEventPacket>,
    capture: &mut LauncherCapture,
    keyboard: &mut LauncherKeyboard,
    pointer: &mut SessionPointerPlacement,
) -> PhysicalInputRouteReport {
    let (report, targets) = route_focused_overlay(
        events,
        capture,
        keyboard,
        pointer,
        &InputFocusState::new(),
        &[],
    );
    assert!(targets.is_empty());
    report
}

pub(in crate::live_session) fn route_focused_overlay(
    events: Vec<InputEventPacket>,
    capture: &mut LauncherCapture,
    keyboard: &mut LauncherKeyboard,
    pointer: &mut SessionPointerPlacement,
    focus: &InputFocusState,
    committed: &[CommittedSurfaceState],
) -> (PhysicalInputRouteReport, Vec<(SurfaceId, InputEventKind)>) {
    OverlayKeys::new().route(events, capture, keyboard, pointer, focus, committed)
}

/// Keep the application ledger and repeat clock across input turns.
struct OverlayKeys {
    repeat: KeyRepeatState,
    keymap: FrontendKeyRepeat,
    client: SessionClientKeyState,
    modifiers: FrontendKeyMapper,
    handoff: KeyboardFocusHandoffState,
    shortcuts: Option<WmShortcutRouter>,
    mode: PhysicalInputRoutingMode,
    next: u64,
}

impl OverlayKeys {
    fn new() -> Self {
        let (repeat, keymap) = test_key_repeat_parts();
        Self {
            repeat,
            keymap,
            client: Default::default(),
            modifiers: FrontendKeyMapper::new(),
            handoff: Default::default(),
            shortcuts: None,
            mode: PhysicalInputRoutingMode::Full,
            next: 1,
        }
    }

    fn route(
        &mut self,
        events: Vec<InputEventPacket>,
        capture: &mut LauncherCapture,
        keyboard: &mut LauncherKeyboard,
        pointer: &mut SessionPointerPlacement,
        focus: &InputFocusState,
        committed: &[CommittedSurfaceState],
    ) -> (PhysicalInputRouteReport, Vec<(SurfaceId, InputEventKind)>) {
        let (sender, receiver) = sync_channel(8);
        let routes = committed
            .first()
            .map(|c| single_client_routes(c.surface, c.geometry))
            .unwrap_or_default();
        let report = route_input_events_with_launcher(
            events,
            focus,
            committed,
            &[],
            &Default::default(),
            &routes,
            &sender,
            &mut self.modifiers,
            &mut self.repeat,
            &self.keymap,
            &mut self.client,
            &mut EmergencyChordState::awaiting_arm(),
            &mut VirtualTerminalChordState::default(),
            &mut PhysicalKeyboardCoverage::default(),
            self.shortcuts.as_mut(),
            pointer,
            true,
            false,
            false,
            self.mode,
            &mut self.next,
            10,
            None,
            Some(&mut self.handoff),
            None,
            focus.focused_surface(SeatId::from_raw(1)),
            None,
            None,
            None,
            None,
            None,
            None,
            Some(OutputId::from_raw(1)),
            7,
            None,
            None,
            None,
            Some((capture, keyboard)),
            None,
            &mut sophia_engine::RoutedInputCoalescer::new(),
            true,
            &mut None,
            std::time::Duration::ZERO,
            None,
        )
        .unwrap();
        (
            report,
            receiver
                .try_iter()
                .map(|event| (event.request.target_surface, event.request.kind))
                .collect(),
        )
    }
}

#[test]
fn launcher_capture_preserves_cursor_motion_accounting_and_click_activation() {
    let mut capture = LauncherCapture::default();
    capture.present(
        Some((OutputId::from_raw(1), 7)),
        1,
        &[(
            1,
            Rect {
                x: 0,
                y: 0,
                width: 100,
                height: 100,
            },
        )],
        false,
    );
    let mut keyboard = LauncherKeyboard::new(
        "evdev",
        "pc105",
        "us",
        "",
        "",
        std::ffi::OsStr::new("C.UTF-8"),
    )
    .unwrap();
    let events = [
        InputEventKind::PointerMotion,
        InputEventKind::PointerButton {
            button: 272,
            pressed: true,
        },
        InputEventKind::PointerButton {
            button: 272,
            pressed: false,
        },
    ]
    .into_iter()
    .enumerate()
    .map(|(index, kind)| InputEventPacket {
        serial: index as u64 + 1,
        seat: SeatId::from_raw(1),
        device: DeviceId::from_raw(1),
        time_msec: 1,
        kind,
        global_position: Some(Point { x: 10.0, y: 20.0 }),
        target_surface: None,
        local_position: None,
    })
    .collect();
    let mut pointer = SessionPointerPlacement::default();
    let report = route_overlay_input(events, &mut capture, &mut keyboard, &mut pointer);
    assert_eq!(pointer.position(), Some(Point { x: 10.0, y: 20.0 }));
    assert_eq!(report.launcher_events.len(), 1);
    assert_eq!(report.launcher_events[0].input, LauncherInput::Activate(1));
    assert_eq!(report.pointer_events, 3);
    assert_eq!(report.pointer_buttons_observed, 2);
    assert_eq!(report.pointer_axes_observed, 0);
    // The owner uses observed motion to schedule the visible cursor update;
    // modal capture must still prevent delivery to the application underneath.
    assert_eq!(report.pointer_routed, 0);
    assert!(
        report.policy_inputs.is_empty(),
        "launcher capture must suppress hover even with a presented output epoch"
    );
}

#[test]
fn virtual_terminal_handoff_releases_launcher_modifiers_before_input_returns() {
    for capture_active in [false, true] {
        check_virtual_terminal_handoff(capture_active);
    }
}

fn check_virtual_terminal_handoff(capture_active: bool) {
    let mut keyboard = LauncherKeyboard::new(
        "evdev",
        "pc105",
        "us",
        "",
        "",
        std::ffi::OsStr::new("C.UTF-8"),
    )
    .unwrap();
    let mut capture = LauncherCapture::default();
    if capture_active {
        capture.present(Some((OutputId::from_raw(1), 7)), 1, &[], false);
    }
    let mut pointer = SessionPointerPlacement::default();
    let events = [29, 56, 60]
        .into_iter()
        .enumerate()
        .map(|(index, keycode)| InputEventPacket {
            serial: index as u64 + 1,
            seat: SeatId::from_raw(1),
            device: DeviceId::from_raw(1),
            time_msec: 1,
            kind: InputEventKind::Key {
                keycode,
                pressed: true,
            },
            global_position: None,
            target_surface: None,
            local_position: None,
        })
        .collect();
    let report = route_overlay_input(events, &mut capture, &mut keyboard, &mut pointer);
    assert_eq!(report.virtual_terminal, Some(2));
    // Physical releases can occur on the other VT. The same synthetic release
    // used by application and shortcut state must reach the launcher keyboard.
    assert!(!keyboard.command_modifier_active());
    for keycode in [29, 56] {
        keyboard.observe(sophia_protocol::DeviceId::from_raw(1), keycode, true, false);
        keyboard.observe(
            sophia_protocol::DeviceId::from_raw(1),
            keycode,
            false,
            false,
        );
    }
    assert!(!keyboard.command_modifier_active());
    assert_eq!(
        keyboard
            .observe(sophia_protocol::DeviceId::from_raw(1), 30, true, true)
            .0,
        Some("a".to_owned())
    );
}

#[test]
fn native_capture_uses_real_text_composition_and_retains_modal_pointer_accounting() {
    use sophia_engine::NativeLauncherCommand;
    use sophia_protocol::{
        ContentAllocationId, ContentGrant, ContentOutputId, NativeLauncherBinding,
        NativeLauncherInputKind,
    };
    let binding = NativeLauncherBinding {
        grant: ContentGrant {
            connection_epoch: 4,
            content_grant_epoch: 9,
        },
        opening: 3,
        output: ContentOutputId {
            id: 1,
            generation: 1,
        },
        allocation: ContentAllocationId {
            id: 5,
            generation: 2,
        },
        catalog_generation: 7,
        candidate_generation: 11,
        presentation_epoch: 13,
        interaction_generation: 1,
        state_revision: 8,
        focus_lease: 6,
    };
    let mut capture = LauncherCapture::default();
    capture.present_native(Some(binding)); // supplied retirement/focus; no native renderer
    let mut keyboard = LauncherKeyboard::new(
        "evdev",
        "pc105",
        "us",
        "",
        "",
        std::ffi::OsStr::new("C.UTF-8"),
    )
    .unwrap();
    let kinds = [
        InputEventKind::Key {
            keycode: 30,
            pressed: true,
        },
        InputEventKind::Key {
            keycode: 30,
            pressed: false,
        },
        InputEventKind::Key {
            keycode: 28,
            pressed: true,
        },
        InputEventKind::Key {
            keycode: 28,
            pressed: false,
        },
        InputEventKind::PointerMotion,
        InputEventKind::PointerButton {
            button: 272,
            pressed: true,
        },
        InputEventKind::PointerButton {
            button: 272,
            pressed: false,
        },
        InputEventKind::PointerAxis {
            horizontal_v120: 0,
            vertical_v120: 120,
        },
    ];
    let events = kinds
        .into_iter()
        .enumerate()
        .map(|(index, kind)| InputEventPacket {
            serial: index as u64 + 1,
            seat: SeatId::from_raw(1),
            device: DeviceId::from_raw(1),
            time_msec: 1,
            kind,
            global_position: Some(Point { x: 10.0, y: 20.0 }),
            target_surface: None,
            local_position: None,
        })
        .collect();
    let mut pointer = SessionPointerPlacement::default();
    let report = route_overlay_input(events, &mut capture, &mut keyboard, &mut pointer);
    assert_eq!(pointer.position(), Some(Point { x: 10.0, y: 20.0 }));
    let input = |kind, text: &str| NativeLauncherCommand::Input {
        kind,
        text: text.into(),
    };
    let expected = [
        input(NativeLauncherInputKind::Text, "a"),
        input(NativeLauncherInputKind::Accept, ""),
        NativeLauncherCommand::Dismiss,
        input(NativeLauncherInputKind::Next, ""),
    ];
    assert_eq!(report.launcher_events.len(), expected.len());
    for (record, command) in report.launcher_events.iter().zip(expected) {
        assert_eq!(record.input, LauncherInput::Native { binding, command });
    }
    assert_eq!(report.pointer_events, 4);
    assert_eq!(report.pointer_buttons_observed, 2);
    assert_eq!(report.pointer_axes_observed, 1);
    assert_eq!(report.chrome_events_consumed, 3); // release suppressed at first capture visit
    assert!(report.policy_inputs.is_empty());
    assert!(report.content_activations.is_empty());
    assert_eq!(report.pointer_routed, 0);
    assert_eq!(report.keys_routed, 0);
}

/// The native launcher covers 0..100 on both axes. The top 20 pixels are a row.
fn native_launcher_pointer_commands(
    x: f64,
    y: f64,
    authority_current: bool,
    inputs: &[InputEventKind],
) -> Vec<sophia_engine::NativeLauncherCommand> {
    use sophia_protocol::{
        ContentAllocationId, ContentGrant, ContentLogicalRect, ContentOutputId, ContentPixelRect,
        NativeLauncherBinding,
    };
    let grant = ContentGrant {
        connection_epoch: 4,
        content_grant_epoch: 9,
    };
    let output = ContentOutputId {
        id: 1,
        generation: 1,
    };
    let allocation = ContentAllocationId {
        id: 5,
        generation: 2,
    };
    let logical = ContentLogicalRect {
        x: 0,
        y: 0,
        width: 100,
        height: 100,
    };
    let pixel = |height| ContentPixelRect {
        x: 0,
        y: 0,
        width: 100,
        height,
    };
    let content = sophia_engine::PresentedContentBinding {
        grant,
        output,
        candidate_generation: 11,
        presentation_epoch: 13,
        interaction_generation: 1,
        transform: sophia_engine::PresentedContentTransform {
            viewport: Rect {
                x: 0,
                y: 0,
                width: 300,
                height: 100,
            },
            layout_generation: 1,
        },
        authority_current,
        targets: vec![sophia_engine::PresentedContentTarget {
            pointer: sophia_engine::ContentPointerPolicy::default(),
            continuity: sophia_engine::ContentTargetContinuity::mint(),
            scale_generation: 1,
            grant,
            output,
            candidate_generation: 11,
            presentation_epoch: 13,
            interaction_generation: 1,
            allocation,
            allocation_logical: logical,
            allocation_pixel: pixel(100),
            target_id: 1,
            target_generation: 1,
            action_id: 1,
            bounds_px: pixel(20),
        }],
        popouts: vec![],
        allocations: vec![(allocation, logical, pixel(100))],
    };
    let scene = sophia_backend_live::LivePresentedInputProjection {
        policy_publication: None,
        frame_completed: false,
        policy_visible: false,
        presented_keyboard: Default::default(),
        output: OutputId::from_raw(1),
        epoch: 13,
        layers: vec![],
        chrome_targets: vec![],
        chrome_occlusion: None,
        descriptor_targets: vec![],
        descriptor_occlusion: None,
        content: vec![content],
        descriptor_projection: None,
        tab_occlusions: vec![],
    };
    let outputs = [sophia_engine::HeadlessOutput {
        id: scene.output,
        size: Size {
            width: 300,
            height: 100,
        },
        scale: 1,
    }];
    let mut capture = LauncherCapture::default();
    capture.present_native(Some(NativeLauncherBinding {
        grant,
        opening: 3,
        output,
        allocation,
        catalog_generation: 7,
        candidate_generation: 11,
        presentation_epoch: 13,
        interaction_generation: 1,
        state_revision: 8,
        focus_lease: 6,
    }));
    let mut keyboard = LauncherKeyboard::new(
        "evdev",
        "pc105",
        "us",
        "",
        "",
        std::ffi::OsStr::new("C.UTF-8"),
    )
    .unwrap();
    let mut pointer = SessionPointerPlacement::default();
    let centre = pointer.center_on_primary_output(outputs[0].size);
    let events = inputs
        .iter()
        .enumerate()
        .map(|(i, &kind)| InputEventPacket {
            serial: i as u64 + 1,
            seat: SeatId::from_raw(1),
            device: DeviceId::from_raw(1),
            time_msec: i as u64 + 1,
            kind,
            global_position: Some(Point {
                x: x - centre.x,
                y: y - centre.y,
            }),
            target_surface: None,
            local_position: None,
        })
        .collect();
    let (sender, receiver) = sync_channel(8);
    let (mut repeat, keymap) = test_key_repeat_parts();
    let report = route_input_events_with_launcher(
        events,
        &InputFocusState::new(),
        &[],
        &[],
        &Default::default(),
        &Default::default(),
        &sender,
        &mut FrontendKeyMapper::new(),
        &mut repeat,
        &keymap,
        &mut SessionClientKeyState::default(),
        &mut EmergencyChordState::awaiting_arm(),
        &mut VirtualTerminalChordState::default(),
        &mut PhysicalKeyboardCoverage::default(),
        None,
        &mut pointer,
        true,
        false,
        false,
        PhysicalInputRoutingMode::Full,
        &mut 1,
        10,
        None,
        None,
        None,
        None,
        None,
        None,
        None,
        None,
        Some(&mut sophia_engine::ContentCaptureState::default()),
        None,
        Some(scene.output),
        scene.epoch,
        Some(std::slice::from_ref(&scene)),
        Some(&outputs),
        None,
        Some((&mut capture, &mut keyboard)),
        None,
        &mut sophia_engine::RoutedInputCoalescer::new(),
        true,
        &mut None,
        std::time::Duration::ZERO,
        None,
    )
    .unwrap();
    assert_eq!(pointer.position(), Some(Point { x, y }));
    assert_eq!(report.chrome_events_consumed, inputs.len());
    assert!(report.content_activations.is_empty());
    assert_eq!(receiver.try_iter().count(), 0, "no application sees it");
    report
        .launcher_events
        .into_iter()
        .map(|event| match event.input {
            LauncherInput::Native { command, .. } => command,
            other => panic!("unexpected launcher input: {other:?}"),
        })
        .collect()
}

#[test]
fn the_wheel_selects_in_a_native_launcher_wherever_the_pointer_is() {
    use sophia_protocol::NativeLauncherInputKind::{Next, Previous};
    let axis = |horizontal_v120, vertical_v120| InputEventKind::PointerAxis {
        horizontal_v120,
        vertical_v120,
    };
    let command = |kind| sophia_engine::NativeLauncherCommand::Input {
        kind,
        text: String::new(),
    };
    for (x, y) in [(200.0, 50.0), (50.0, 50.0), (50.0, 10.0)] {
        let at = |events: &[InputEventKind]| native_launcher_pointer_commands(x, y, true, events);
        assert_eq!(at(&[axis(0, 120)]), [command(Next)], "at ({x}, {y})");
        assert_eq!(at(&[axis(0, -60), axis(0, -60)]), [command(Previous)]);
        assert!(at(&[axis(120, 0), axis(0, 60)]).is_empty());
    }
    let down = InputEventKind::PointerButton {
        button: sophia_engine::CHROME_PRIMARY_BUTTON,
        pressed: true,
    };
    assert!(native_launcher_pointer_commands(50.0, 10.0, true, &[down, axis(0, 120)]).is_empty());
    assert!(native_launcher_pointer_commands(50.0, 10.0, false, &[axis(0, 120)]).is_empty());
}

/// The device that would have released Shift is gone, so its share goes with
/// it. The key of the other keyboard is then plain.
#[test]
fn a_departed_keyboard_leaves_no_modifier_in_the_launcher() {
    let mut keyboard = LauncherKeyboard::new(
        "evdev",
        "pc105",
        "us",
        "",
        "",
        std::ffi::OsStr::new("C.UTF-8"),
    )
    .unwrap();
    let event = |serial, device, kind| InputEventPacket {
        serial,
        seat: SeatId::from_raw(1),
        device: DeviceId::from_raw(device),
        time_msec: serial,
        target_surface: None,
        global_position: None,
        local_position: None,
        kind,
    };
    let shift = InputEventKind::Key {
        keycode: 42,
        pressed: true,
    };
    route_overlay_input(
        vec![
            event(1, 1, shift),
            event(2, 1, InputEventKind::DeviceRemoved),
        ],
        &mut LauncherCapture::default(),
        &mut keyboard,
        &mut SessionPointerPlacement::default(),
    );
    let text = keyboard.observe(DeviceId::from_raw(2), 30, true, true).0;
    assert_eq!(text.as_deref(), Some("a"));
}

/// The X frontend hears of a layout chosen in the launcher with the next key it
/// gets, and a key held back during a focus change keeps the layout it was
/// typed with.
#[test]
fn a_routed_key_carries_the_layout_selected_before_it() {
    const TOGGLE: u32 = 100;
    const Z_OR_Y: u32 = 21;
    let seat = SeatId::from_raw(1);
    let surface = SurfaceId::new(41, 1);
    let geometry = Rect {
        x: 0,
        y: 0,
        width: 640,
        height: 480,
    };
    let committed = [CommittedSurfaceState {
        surface,
        committed_generation: 1,
        geometry,
        content: sophia_protocol::SurfaceContentSet::singleton(
            BufferSource::CpuBuffer { handle: 1 },
            Size {
                width: 640,
                height: 480,
            },
        ),
        damage: Region::single(geometry),
    }];
    let mut focus = InputFocusState::new();
    focus.focus_surface(seat, surface, &committed);
    let routes = single_client_routes(surface, geometry);
    let mut keyboard = LauncherKeyboard::new(
        "evdev",
        "pc105",
        "us,de",
        "",
        "grp:toggle",
        std::ffi::OsStr::new("C.UTF-8"),
    )
    .unwrap();
    let mut capture = LauncherCapture::default();
    let mut pointer = SessionPointerPlacement::default();
    let mut modifiers = FrontendKeyMapper::new();
    let mut client_keys = SessionClientKeyState::default();
    let mut handoff = KeyboardFocusHandoffState::default();
    let mut next_delivery = 1;
    let (sender, receiver) = sync_channel(16);
    let (mut repeat, keymap) = test_key_repeat_parts();
    let taps = |keys: &[u32]| -> Vec<_> {
        keys.iter()
            .flat_map(|key| [(*key, true), (*key, false)])
            .enumerate()
            .map(|(index, (keycode, pressed))| InputEventPacket {
                serial: index as u64 + 1,
                seat,
                device: DeviceId::from_raw(1),
                time_msec: 1,
                kind: InputEventKind::Key { keycode, pressed },
                global_position: None,
                target_surface: None,
                local_position: None,
            })
            .collect()
    };
    let mut route = |events, mode, applied, keyboard: &mut LauncherKeyboard| {
        route_input_events_with_launcher(
            events,
            &focus,
            &committed,
            &[],
            &Default::default(),
            &routes,
            &sender,
            &mut modifiers,
            &mut repeat,
            &keymap,
            &mut client_keys,
            &mut EmergencyChordState::awaiting_arm(),
            &mut VirtualTerminalChordState::default(),
            &mut PhysicalKeyboardCoverage::default(),
            None,
            &mut pointer,
            true,
            false,
            false,
            mode,
            &mut next_delivery,
            10,
            None,
            Some(&mut handoff),
            None,
            applied,
            None,
            None,
            None,
            None,
            None,
            None,
            Some(OutputId::from_raw(1)),
            7,
            None,
            None,
            None,
            Some((&mut capture, keyboard)),
            None,
            &mut sophia_engine::RoutedInputCoalescer::new(),
            true,
            &mut None,
            std::time::Duration::ZERO,
            None,
        )
        .unwrap();
        receiver
            .try_iter()
            .map(|routed| routed.seat_layout)
            .collect::<Vec<_>>()
    };
    // The launcher took the toggle; the application never saw it.
    keyboard.observe(DeviceId::from_raw(1), TOGGLE, true, true);
    keyboard.observe(DeviceId::from_raw(1), TOGGLE, false, true);
    let full = PhysicalInputRoutingMode::Full;
    assert_eq!(
        route(taps(&[Z_OR_Y]), full, Some(surface), &mut keyboard),
        [Some(1), Some(1)]
    );

    let held = taps(&[TOGGLE, Z_OR_Y, TOGGLE]);
    let waiting = PhysicalInputRoutingMode::ControlPlaneOnly;
    assert_eq!(route(held, waiting, None, &mut keyboard), []);
    assert_eq!(keyboard.locked_layout(), 1);
    assert_eq!(
        route(vec![], full, Some(surface), &mut keyboard),
        [Some(1), Some(0), Some(0), Some(0), Some(0), Some(1)]
    );
}

fn single_client_routes(surface: SurfaceId, geometry: Rect) -> AuthorityClientSurfaceRoutes {
    let client = sophia_protocol::AuthorityClientId::from_raw(1);
    let mut batch = wm_update_coordinator_batch(TransactionId::from_raw(1));
    batch.client = Some(client);
    batch
        .surface_routes
        .push(sophia_protocol::AuthoritySurfaceRouteObservation {
            surface,
            client,
            admission: None,
        });
    let content = sophia_protocol::SurfaceContentSet::singleton(
        BufferSource::CpuBuffer { handle: 1 },
        Size {
            width: geometry.width,
            height: geometry.height,
        },
    );
    batch.transactions.push(SurfaceTransaction {
        input_region: None,
        transaction: TransactionId::from_raw(1),
        authority: AuthorityKind::SophiaX,
        surface,
        namespace: None,
        target_geometry: geometry,
        presentation_extent: Size {
            width: geometry.width,
            height: geometry.height,
        },
        content,
        damage: Region::single(geometry),
        readiness: SurfaceTransactionReadiness::Ready,
        timeout_msec: 1_000,
        previous_committed_generation: 0,
    });
    let mut routes = AuthorityClientSurfaceRoutes::default();
    routes.observe(&batch).unwrap();
    routes
}

#[path = "launcher_opening_keys.rs"]
pub(in crate::live_session) mod opening_keys;
