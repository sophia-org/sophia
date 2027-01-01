// A bar click whose device leaves before releasing the button (t393).
// Included by application_lease_routing.rs, whose fixtures it uses.

/// Inside the window at 100..200.
const WINDOW: f64 = 150.0;
/// Inside the bar's one target at 200..300.
const BAR: f64 = 250.0;

type DeviceStep = (u64, InputEventKind, Option<f64>);

fn button(device: u64, pressed: bool, x: f64) -> DeviceStep {
    let kind = InputEventKind::PointerButton {
        button: sophia_engine::CHROME_PRIMARY_BUTTON,
        pressed,
    };
    (device, kind, Some(x))
}

fn click(device: u64, x: f64) -> [DeviceStep; 2] {
    [button(device, true, x), button(device, false, x)]
}

fn leaves(device: u64) -> DeviceStep {
    (device, InputEventKind::DeviceRemoved, None)
}

fn arrives(device: u64) -> DeviceStep {
    let kind = InputEventKind::DeviceAdded {
        keyboard: false,
        pointer: true,
        touch: false,
        origin: sophia_protocol::DeviceOrigin::Hardware,
    };
    (device, kind, None)
}

/// A seat with a window and a bar presented, and what they were given.
struct BarDesk {
    window: SurfaceId,
    layout: PersistentLiveLayout,
    scene: sophia_backend_live::LivePresentedInputProjection,
    captures: sophia_engine::ContentCaptureState,
    leases: ApplicationRouteLeaseState,
    dismissals: usize,
    activations: usize,
    window_buttons: usize,
    launcher: Option<(
        sophia_engine::LauncherCapture,
        sophia_engine::LauncherKeyboard,
    )>,
    launcher_events: usize,
}

impl BarDesk {
    fn new() -> Self {
        let window = SurfaceId::new(201, 1);
        let mut layout = PersistentLiveLayout::default();
        let layer = add_surface(&mut layout, window, admission(1, 4), 100);
        layout.presentation_roles.insert(
            window,
            sophia_protocol::SurfacePresentationRole::PolicyManaged,
        );
        let output = sophia_protocol::ContentOutputId {
            id: 1,
            generation: 1,
        };
        let grant = sophia_protocol::ContentGrant {
            connection_epoch: 3,
            content_grant_epoch: 4,
        };
        let allocation = sophia_protocol::ContentAllocationId {
            id: 5,
            generation: 1,
        };
        let logical = sophia_protocol::ContentLogicalRect {
            x: 200,
            y: 0,
            width: 100,
            height: 100,
        };
        let pixel = sophia_protocol::ContentPixelRect {
            x: 0,
            y: 0,
            width: 100,
            height: 100,
        };
        let mut scene = projection(vec![layer]);
        scene.content = vec![sophia_engine::PresentedContentBinding {
            grant,
            output,
            candidate_generation: 10,
            presentation_epoch: 11,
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
            authority_current: true,
            targets: vec![sophia_engine::PresentedContentTarget {
                pointer: sophia_engine::ContentPointerPolicy::default(),
                continuity: sophia_engine::ContentTargetContinuity::mint(),
                scale_generation: 1,
                grant,
                output,
                candidate_generation: 10,
                presentation_epoch: 11,
                interaction_generation: 1,
                allocation,
                allocation_logical: logical,
                allocation_pixel: pixel,
                target_id: 7,
                target_generation: 1,
                action_id: 9,
                bounds_px: pixel,
            }],
            popouts: vec![],
            allocations: vec![(allocation, logical, pixel)],
        }];
        Self {
            window,
            layout,
            scene,
            captures: Default::default(),
            leases: Default::default(),
            dismissals: 0,
            activations: 0,
            window_buttons: 0,
            launcher: None,
            launcher_events: 0,
        }
    }

    fn events(steps: &[DeviceStep], centre: Point) -> Vec<InputEventPacket> {
        steps
            .iter()
            .zip(1..)
            .map(|(&(device, kind, x), serial)| InputEventPacket {
                device: sophia_protocol::DeviceId::from_raw(device),
                global_position: x.map(|x| Point {
                    x: x - centre.x,
                    y: 0.0,
                }),
                ..event(serial, kind, 0.0)
            })
            .collect()
    }

    fn route(&mut self, steps: &[DeviceStep]) {
        let outputs = [sophia_engine::HeadlessOutput {
            id: self.scene.output,
            size: Size {
                width: 300,
                height: 100,
            },
            scale: 1,
        }];
        let mut pointer = SessionPointerPlacement::default();
        let centre = pointer.center_on_primary_output(outputs[0].size);
        let (sender, receiver) = sync_channel(32);
        let (release_sender, _release_receiver) = sync_channel(8);
        let (mut repeat, keymap) = super::test_key_repeat_parts();
        let report = route_input_events_with_launcher(
            Self::events(steps, centre),
            &InputFocusState::new(),
            &[],
            &self.scene.layers,
            &self.layout.presentation_roles,
            &self.layout.client_routes,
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
            Some(self.window),
            None,
            Some(&mut self.leases),
            None,
            None,
            Some(&mut self.captures),
            Some(&release_sender),
            Some(self.scene.output),
            self.scene.epoch,
            Some(std::slice::from_ref(&self.scene)),
            Some(&outputs),
            None,
            self.launcher
                .as_mut()
                .map(|(capture, keyboard)| (capture, keyboard)),
            None,
            &mut sophia_engine::RoutedInputCoalescer::new(),
            true,
            &mut None,
            std::time::Duration::ZERO,
            None,
        )
        .unwrap();
        self.dismissals += report.content_dismissals.len();
        self.activations += report.content_activations.len();
        self.launcher_events += report.launcher_events.len();
        self.window_buttons += receiver
            .try_iter()
            .filter(|input| matches!(input.request.kind, InputEventKind::PointerButton { .. }))
            .count();
    }
}

impl BarDesk {
    /// As `route`, while the session is locked.
    fn route_locked(&mut self, steps: &[DeviceStep]) {
        let keyboard = sophia_engine::SessionLockKeyboard::new(
            "evdev",
            "pc105",
            "us",
            "",
            "",
            std::ffi::OsStr::new("C.UTF-8"),
        )
        .unwrap();
        let (sender, receiver) = sync_channel(8);
        let (mut repeat, _) = super::test_key_repeat_parts();
        crate::live_session::locked::route_locked_input(
            Self::events(steps, Point::default()),
            &mut crate::session_lock_input::SessionLockInput::new(keyboard).unwrap(),
            &mut SessionClientKeyState::default(),
            &sender,
            &mut FrontendKeyMapper::new(),
            &mut repeat,
            &mut EmergencyChordState::awaiting_arm(),
            &mut VirtualTerminalChordState::default(),
            &mut PhysicalKeyboardCoverage::default(),
            &mut self.captures,
            &mut 1,
            10,
        )
        .unwrap();
        assert_eq!(receiver.try_iter().count(), 0);
    }

    fn route_question(&mut self, steps: &[DeviceStep]) {
        let mut question = super::session_question_route_tests::open(std::time::Instant::now());
        let (sender, receiver) = sync_channel(8);
        let (mut repeat, _) = super::test_key_repeat_parts();
        let report = crate::live_session::question::route_question_input(
            Self::events(steps, Point::default()),
            &mut question,
            &mut SessionClientKeyState::default(),
            &sender,
            &mut FrontendKeyMapper::new(),
            &mut repeat,
            &mut EmergencyChordState::awaiting_arm(),
            &mut VirtualTerminalChordState::default(),
            &mut PhysicalKeyboardCoverage::default(),
            &mut self.captures,
            &mut SessionPointerPlacement::default(),
            &mut 1,
            10,
        )
        .unwrap();
        assert_eq!(receiver.try_iter().count(), 0);
        assert_eq!(report.pointer_buttons_observed, steps.len());
        assert!(report.content_activations.is_empty() && report.content_dismissals.is_empty());
    }
}

/// Bar activations and window buttons after `steps`.
fn bar_and_window(steps: &[DeviceStep]) -> (usize, usize) {
    let mut desk = BarDesk::new();
    desk.route(steps);
    (desk.activations, desk.window_buttons)
}

#[test]
fn a_bar_click_ends_when_its_device_leaves() {
    let held = button(1, true, BAR);
    let rows: [(&str, Vec<DeviceStep>, (usize, usize)); 11] = [
        ("nothing leaves", click(1, BAR).to_vec(), (1, 0)),
        // The next device has its own ID.
        (
            "new ID, two bar clicks",
            [
                &[held, leaves(1), arrives(2)][..],
                &click(2, BAR),
                &click(2, BAR),
            ]
            .concat(),
            (2, 0),
        ),
        (
            "new ID, window click",
            [&[held, leaves(1), arrives(2)][..], &click(2, WINDOW)].concat(),
            (0, 2),
        ),
        (
            "new ID, release alone",
            vec![held, leaves(1), arrives(2), button(2, false, BAR)],
            (0, 0),
        ),
        // The next device has the departed one's ID.
        (
            "same ID, release alone",
            vec![held, leaves(1), arrives(1), button(1, false, BAR)],
            (0, 0),
        ),
        (
            "same ID, two bar clicks",
            [
                &[held, leaves(1), arrives(1)][..],
                &click(1, BAR),
                &click(1, BAR),
            ]
            .concat(),
            (2, 0),
        ),
        (
            "same ID, window click",
            [&[held, leaves(1), arrives(1)][..], &click(1, WINDOW)].concat(),
            (0, 2),
        ),
        // Session refuses the window a release over the bar and cancels its
        // press another way, so the window is sent one button.
        (
            "same ID, window press released on the bar",
            vec![
                held,
                leaves(1),
                arrives(1),
                button(1, true, WINDOW),
                button(1, false, BAR),
            ],
            (0, 1),
        ),
        // Another device on the seat keeps what is its own.
        (
            "another device leaves",
            vec![held, leaves(2), button(1, false, BAR)],
            (1, 0),
        ),
        (
            "a second button's release is still owed when the first device leaves",
            [
                &[
                    held,
                    button(2, true, BAR),
                    leaves(1),
                    button(2, false, WINDOW),
                ][..],
                &click(2, BAR),
            ]
            .concat(),
            (1, 0),
        ),
        (
            "a second button leaves with its own device",
            [
                &[held, button(2, true, BAR), leaves(2), arrives(2)][..],
                &[button(1, false, BAR)],
                &click(2, WINDOW),
            ]
            .concat(),
            (1, 2),
        ),
    ];
    let wrong: Vec<_> = rows
        .iter()
        .map(|(name, steps, expected)| (name, bar_and_window(steps), expected))
        .filter(|(_, observed, expected)| observed != *expected)
        .map(|(name, observed, expected)| format!("{name}: {observed:?}, expected {expected:?}"))
        .collect();
    assert!(wrong.is_empty(), "(bar, window)\n{}", wrong.join("\n"));
}

/// The lock counts pointer buttons and drops them, so the release a mouse sends
/// as it is unplugged never reaches the click it ends.
#[test]
fn a_bar_click_ends_when_its_device_leaves_while_locked() {
    for next in [1, 2] {
        let mut desk = BarDesk::new();
        desk.route(&[button(1, true, BAR)]);
        desk.captures.revoke_targets();
        desk.route_locked(&[button(1, false, BAR), leaves(1), arrives(next)]);
        desk.route(&click(next, WINDOW));
        assert_eq!((desk.activations, desk.window_buttons), (0, 2), "ID {next}");
        desk.leases = Default::default();
        desk.route(&click(next, BAR));
        assert_eq!((desk.activations, desk.window_buttons), (1, 2), "ID {next}");
    }
}

#[test]
fn a_covered_release_settles_only_the_dismissing_button() {
    for cover in [BarDesk::route_locked, BarDesk::route_question] {
        for withdraw_first in [false, true] {
            let mut desk = BarDesk::new();
            desk.scene
                .content
                .push(super::transient_dismissal::popout());
            desk.route(&[button(1, true, WINDOW)]);
            assert_eq!(desk.dismissals, 1);
            desk.captures.revoke_targets();
            if withdraw_first {
                desk.scene.content.pop();
                cover(&mut desk, &[button(2, false, BAR)]);
                desk.route(&click(2, BAR));
                assert_eq!(desk.activations, 0, "wrong device released");
            }
            cover(&mut desk, &[button(1, false, BAR)]);
            if !withdraw_first {
                desk.route(&click(2, BAR));
                assert_eq!(desk.activations, 0, "popout still presented");
                desk.scene.content.pop();
            }
            desk.route(&click(1, BAR));
            assert_eq!(
                (desk.activations, desk.window_buttons, desk.dismissals),
                (1, 0, 1)
            );
        }
    }
}

#[test]
fn a_covered_release_ends_a_bar_press_without_activating_it() {
    for cover in [BarDesk::route_locked, BarDesk::route_question] {
        let mut desk = BarDesk::new();
        desk.route(&[button(1, true, BAR)]);
        desk.captures.revoke_targets();
        desk.captures.cancel_content_pointer(SeatId::from_raw(1));
        cover(&mut desk, &[button(1, false, BAR)]);
        assert_eq!((desk.activations, desk.window_buttons), (0, 0));
        desk.route(&click(1, BAR));
        assert_eq!((desk.activations, desk.window_buttons), (1, 0));
    }
}

impl BarDesk {
    /// Shows a launcher beside the bar, so that covering it is never the reason.
    fn present_launcher(&mut self) {
        let mut shown = self.scene.content[0].clone();
        shown.grant.connection_epoch += 1;
        shown.targets.clear();
        let (allocation, logical, pixel) = &mut shown.allocations[0];
        allocation.id += 1;
        (logical.x, logical.width, pixel.width) = (0, 200, 200);
        self.scene.content.push(shown);
    }

    fn focus_launcher(&mut self) {
        let shown = self.scene.content.last().unwrap();
        let mut capture = sophia_engine::LauncherCapture::default();
        capture.present_native(Some(sophia_protocol::NativeLauncherBinding {
            grant: shown.grant,
            opening: 3,
            output: shown.output,
            allocation: shown.allocations[0].0,
            catalog_generation: 7,
            candidate_generation: shown.candidate_generation,
            presentation_epoch: shown.presentation_epoch,
            interaction_generation: shown.interaction_generation,
            state_revision: 8,
            focus_lease: 6,
        }));
        let keyboard = sophia_engine::LauncherKeyboard::new(
            "evdev",
            "pc105",
            "us",
            "",
            "",
            std::ffi::OsStr::new("C.UTF-8"),
        )
        .unwrap();
        self.launcher = Some((capture, keyboard));
    }

    fn close_launcher(&mut self) {
        self.scene.content.pop();
        self.launcher = None;
    }

    fn seen(&self) -> (usize, usize, usize) {
        (self.activations, self.window_buttons, self.launcher_events)
    }
}

/// The button is down on the bar before the launcher opens (t538).
#[test]
fn a_press_held_on_the_bar_ends_when_a_launcher_takes_focus() {
    // The launcher is still open at the release, or it closed after a motion.
    for closed_first in [false, true] {
        let mut desk = BarDesk::new();
        desk.route(&[button(1, true, BAR)]);
        desk.present_launcher();
        desk.focus_launcher();
        if closed_first {
            desk.route(&[(1, InputEventKind::PointerMotion, Some(BAR))]);
            desk.close_launcher();
        }
        desk.route(&[button(1, false, BAR)]);
        assert_eq!(desk.seen(), (0, 0, 0), "closed first: {closed_first}");
        if !closed_first {
            desk.close_launcher();
        }
        // The old press owes nothing more, and the bar works again.
        desk.route(&click(1, BAR));
        assert_eq!(desk.seen(), (1, 0, 0), "closed first: {closed_first}");
    }
}

/// At draft revision 20 the picture alone ends the press, before any focus and
/// without another pointer event.
#[cfg(feature = "experimental-target-pointer")]
#[test]
fn a_press_held_on_the_bar_ends_when_a_launcher_is_presented() {
    use crate::live_session::component_service::pointer::{PointerTurn, launcher_presented};
    let mut desk = BarDesk::new();
    let press = &mut desk.scene.content[0].targets[0].pointer;
    press.press = true;
    desk.route(&[button(1, true, BAR)]);
    let seat = SeatId::from_raw(1);
    assert!(desk.captures.captured_content_target(seat).is_some());
    desk.present_launcher();
    let grant = desk.scene.content.last().unwrap().grant;
    let unfocused = sophia_engine::LauncherCapture::default();
    let (end, reason) = PointerTurn {
        launcher: &unfocused,
        application: false,
        modal: launcher_presented(Some(grant), std::slice::from_ref(&desk.scene)),
    }
    .resolve(
        &mut desk.captures,
        seat,
        Some(Point { x: BAR, y: 50.0 }),
        Some(&desk.scene),
        None,
    )
    .expect("the bar is told at once");
    assert_eq!(reason, 3);
    assert!(
        matches!(
            end.event,
            Some(sophia_engine::ContentPointerEvent::End {
                outcome: sophia_engine::ContentPressOutcome::Cancelled(_),
                ..
            })
        ),
        "{:?}",
        end.event
    );
    desk.close_launcher();
    desk.route(&[button(1, false, BAR)]);
    assert_eq!(desk.seen(), (0, 0, 0));
    desk.route(&click(1, BAR));
    assert_eq!(desk.seen(), (1, 0, 0));
}
