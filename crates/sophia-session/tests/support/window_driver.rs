use super::super::{lock_provider_factotum::Fixture, operator_admission::Signer};
use super::{PersistentLiveLayout, add_surface, admission, projection};
use crate::live_session::operator_trial_display::TrialDisplay;
use crate::operator::DriverScene;
use crate::{operator as op, session_lock::SessionLockState};
use sophia_9p_authority::driver::{Decision, DriverService, Outcome, Presented, Target};
use sophia_backend_live::LivePresentedInputProjection;
use sophia_engine::{InputFocusState, PresentedKeyboardScope};
use sophia_protocol::{
    CommittedSurfaceState, DeviceId, InputEventKind, Point, RoutedInputRequest, SeatId, SurfaceId,
};
use std::{
    os::{fd::OwnedFd, unix::net::UnixStream},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

const SEAT: SeatId = SeatId::from_raw(1);
const DEVICE: DeviceId = DeviceId::from_raw(99);

#[path = "operator_clipboard.rs"]
mod clipboard;
#[path = "window_driver_demo.rs"]
pub(in crate::live_session) mod demo;
#[path = "desktop_control.rs"]
mod desktop_control;
#[path = "window_driver_screens.rs"]
mod screens;
#[path = "x_fixture.rs"]
mod x_fixture;

#[cfg(feature = "operator-trial")]
fn start_remote_view(
    remote: &mut op::remote::Offscreen<'_>,
    lock: &SessionLockState,
    display: &TrialDisplay,
    generation: u64,
    input: bool,
) -> (x_fixture::Fixture, Desktop, op::remote::View) {
    use sophia_renderer_live::{LiveCpuCompositionElementRef, compose_live_cpu_display_list_frame};
    let (app, windows) = x_fixture::Fixture::start(true);
    let desktop = Desktop::with_windows(app.target, app.other);
    // Independent CPU paint, never a frame from the locked runtime.
    let frame = compose_live_cpu_display_list_frame(
        sophia_protocol::Size {
            width: 200,
            height: 100,
        },
        &[LiveCpuCompositionElementRef::Solid {
            opacity: 255,
            geometry: desktop.head.layers[0].geometry,
            color: sophia_engine::CompositorRgb8 {
                red: 0xad,
                green: 0x36,
                blue: 0x7c,
            },
        }],
        None,
    )
    .unwrap()
    .frame;
    let mut view = remote.view(windows.filter(|_| input)).unwrap();
    let cover = display.coverage();
    remote
        .turn(lock, Some(cover), generation, |c| {
            view.turn(c, cover.topology, desktop.scene(), Some(&frame))
        })
        .unwrap();
    (app, desktop, view)
}

#[cfg(all(feature = "operator-trial", feature = "remote-login"))]
pub(in crate::live_session) fn registered_view(
    remote: &mut op::remote::Offscreen<'_>,
    lock: &SessionLockState,
    display: &TrialDisplay,
    generation: u64,
    end: Instant,
) {
    let (app, desktop, mut view) = start_remote_view(remote, lock, display, generation, true);
    let cover = display.coverage();
    let mut delivered = 0;
    while let Ok(reply) = remote.turn(lock, Some(display.coverage()), generation, |c| {
        view.turn(c, cover.topology, desktop.scene(), None)
    }) {
        if let Some((serial, outcome)) = reply {
            delivered += 1;
            assert_eq!((serial, outcome), (delivered, Outcome::Applied));
        }
        assert!(Instant::now() < end, "lease survived device disconnect");
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(delivered, 2);
    app.verify_keys();
}

#[cfg(feature = "operator-trial")]
pub(in crate::live_session) fn remote_peers(
    remote: &mut op::remote::Offscreen<'_>,
    streams: Option<&op::DesktopStreams>,
    lock: &SessionLockState,
    display: &TrialDisplay,
    swap: bool,
    wire: &mut UnixStream,
) {
    let (app, desktop, mut view) = start_remote_view(remote, lock, display, 5, streams.is_some());
    let cover = display.coverage();
    let Some(streams) = streams else {
        use std::io::Read;
        let deadline = Instant::now() + Duration::from_secs(5);
        wire.set_nonblocking(true).unwrap();
        let mut tag = [0];
        loop {
            remote
                .turn(lock, Some(display.coverage()), 5, |c| {
                    view.turn(c, cover.topology, desktop.scene(), None)
                })
                .unwrap();
            match wire.read(&mut tag) {
                Ok(1) if tag == *b"R" => break,
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => (),
                _ => panic!("confined reader failed"),
            }
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(1));
        }
        wire.set_nonblocking(false).unwrap();
        return;
    };
    let mut peers = ["SOPHIA_DESKTOP_C", "SOPHIA_DESKTOP_RUST"];
    if swap {
        peers.reverse();
    }
    let mut children = [
        ("keys", streams.input.as_ref().unwrap()),
        ("observe", streams.frames.as_ref().unwrap()),
    ]
    .into_iter()
    .zip(peers)
    .map(|((role, stream), path)| {
        let child = Command::new(std::env::var_os(path).unwrap())
            .env_clear()
            .arg(role)
            .stdin(Stdio::from(OwnedFd::from(stream.try_clone().unwrap())))
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        (role, child)
    })
    .collect::<Vec<_>>();
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut delivered = 0;
    while children
        .iter_mut()
        .any(|(_, child)| child.try_wait().unwrap().is_none())
    {
        assert!(Instant::now() < deadline);
        if let Some((serial, outcome)) = remote
            .turn(lock, Some(display.coverage()), 5, |c| {
                view.turn(c, cover.topology, desktop.scene(), None)
            })
            .unwrap()
        {
            delivered += 1;
            assert_eq!((serial, outcome), (delivered, Outcome::Applied));
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    for (role, child) in children {
        let result = child.wait_with_output().unwrap();
        assert!(result.status.success());
        assert_eq!(
            result.stdout,
            format!("desktop_peer {role} pass\n").as_bytes()
        );
    }
    assert_eq!(delivered, 2);
    app.verify_keys();
}

#[test]
#[ignore = "requires SOPHIA_WINDOW_DRIVER_PEER pointing to an independent SDK peer"]
fn independent_window_driver_x_socket() {
    for case in CASES {
        let mut app = x_fixture::Fixture::new();
        let (target, other) = (app.target, app.other);
        let mut desktop = Desktop::with_windows(target, other);
        let mut service = DriverService::new(SEAT, DEVICE, 1, 2, Duration::from_secs(2)).unwrap();
        service.set_active(true);
        service
            .allow(target.application.namespace.id, true)
            .unwrap();
        let window =
            op::register_x_window(&mut service, target, app.ingress.take().unwrap()).unwrap();
        let hidden = service.register(other).unwrap();
        exercise(case, &mut desktop, &mut service, window, Some(&app));
        assert!(!service.pending());
        assert!(service.next_event(window).is_none() && service.next_event(hidden).is_none());
        app.verify(case);
    }
}

const CASES: [Case; 11] = [
    Case::Success,
    Case::Grab,
    Case::Covered,
    Case::WithdrawKey,
    Case::LockDrag,
    Case::InterruptKey(Trigger::Lock),
    Case::InterruptDrag(Trigger::Lock),
    Case::InterruptKey(Trigger::Motion),
    Case::InterruptDrag(Trigger::Motion),
    Case::DisplayLost,
    Case::Expire,
];

struct Desktop {
    layout: PersistentLiveLayout,
    head: LivePresentedInputProjection,
    focus: InputFocusState,
    committed: Vec<CommittedSurfaceState>,
    target: Target,
    other: Target,
}

impl Desktop {
    fn new(namespace: u64) -> Self {
        let target = Target {
            application: admission(1, 4),
            surface: SurfaceId::new(101, 1),
        };
        let other = Target {
            application: admission(2, namespace),
            surface: SurfaceId::new(102, 1),
        };
        Self::with_windows(target, other)
    }

    fn with_windows(target: Target, other: Target) -> Self {
        let mut layout = PersistentLiveLayout::default();
        let mut head = projection(vec![
            add_surface(&mut layout, target.surface, target.application, 100),
            add_surface(&mut layout, other.surface, other.application, 0),
        ]);
        // The occlusion case moves the sibling over the target. X allocation
        // order does not establish the stacking order of this presentation.
        head.layers[0].stack_rank = 1;
        head.layers[1].stack_rank = 2;
        head.frame_completed = true;
        let committed: Vec<_> = head
            .layers
            .iter()
            .map(CommittedSurfaceState::from_layer_snapshot)
            .collect();
        let mut focus = InputFocusState::new();
        focus.focus_surface(SEAT, target.surface, &committed);
        Self {
            layout,
            head,
            focus,
            committed,
            target,
            other,
        }
    }
    fn scene(&self) -> DriverScene<'_> {
        DriverScene {
            routes: &self.layout.client_routes,
            focused: &self.focus,
            committed: &self.committed,
            head: &self.head,
            keyboard_grab: None,
            pointer_grab: None,
            shared_groups: false,
        }
    }
}

#[cfg(feature = "operator-trial")]
#[test]
fn attended_window_input_requires_one_projection_and_one_committed_window() {
    let mut d = Desktop::new(4);
    assert!(DriverScene::single_head(&[]).is_none());
    let mut heads = [d.head.clone(), d.head.clone()];
    assert!(DriverScene::single_head(&heads).is_none());
    heads[1].output = sophia_protocol::OutputId::from_raw(42);
    assert!(DriverScene::single_head(&heads).is_none());
    assert!(DriverScene::single_head(&heads[..1]).is_some());
    assert!(d.scene().only_window(SEAT).is_none());
    d.committed.truncate(1);
    d.head.layers.truncate(1);
    assert_eq!(d.scene().only_window(SEAT), Some(d.target));
    d.head.frame_completed = false;
    assert!(d.scene().only_window(SEAT).is_none());
}

#[test]
fn same_namespace_is_insufficient_for_pointer_and_keyboard_delivery() {
    let mut d = Desktop::new(4);
    let target = d.target;
    let request = RoutedInputRequest {
        serial: 1,
        seat: SEAT,
        device: DEVICE,
        time_msec: 1,
        target_surface: target.surface,
        global_position: Point::default(),
        local_position: Point { x: 12.0, y: 34.0 },
        kind: InputEventKind::PointerButton {
            button: 272,
            pressed: true,
        },
    };
    let hit = |scene: &DriverScene<'_>| scene.pointer(target, &request, false);
    assert_eq!(hit(&d.scene()), Some(Point { x: 112.0, y: 34.0 }));
    assert_eq!(d.scene().keyboard(SEAT), Some(target));
    assert_eq!(d.scene().semantic_target(SEAT), Some(target));
    d.head.policy_visible = true;
    assert!(d.scene().semantic_target(SEAT).is_none());
    d.head.policy_visible = false;
    assert!(d.scene().keyboard(SeatId::from_raw(2)).is_none());
    let mut grabbed = d.scene();
    grabbed.keyboard_grab = Some(d.other.surface);
    grabbed.pointer_grab = Some(d.other.surface);
    assert!(grabbed.keyboard(SEAT).is_none() && hit(&grabbed).is_none());
    d.head.chrome_occlusion = Some(d.head.layers[0].geometry);
    assert!(hit(&d.scene()).is_none());
    d.head.chrome_occlusion = None;
    d.head.layers[1].geometry.x = 100;
    assert!(d.scene().semantic_target(SEAT).is_none());
    assert!(hit(&d.scene()).is_none());
    d.focus.focus_surface(SEAT, d.other.surface, &d.committed);
    assert_eq!(d.scene().keyboard(SEAT), Some(d.other));
    d.head.presented_keyboard = PresentedKeyboardScope::Modal;
    assert!(d.scene().keyboard(SEAT).is_none());
    d.head.presented_keyboard = PresentedKeyboardScope::None;
    d.head.frame_completed = false;
    assert!(d.scene().keyboard(SEAT).is_none() && hit(&d.scene()).is_none());
}

#[test]
#[ignore = "requires SOPHIA_WINDOW_DRIVER_PEER pointing to an independent SDK peer"]
fn independent_window_driver() {
    for case in CASES {
        let mut desktop = Desktop::new(4);
        let mut s = DriverService::new(SEAT, DEVICE, 1, 2, Duration::from_secs(2)).unwrap();
        let ns = desktop.target.application.namespace.id;
        s.set_active(true);
        s.allow(ns, true).unwrap();
        let w = s.register(desktop.target).unwrap();
        let hidden = s.register(desktop.other).unwrap();
        let applied = exercise(case, &mut desktop, &mut s, w, None);
        verify_mailbox(case, &mut s, w, applied);
        assert!(s.next_event(hidden).is_none() && !s.pending());
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Trigger {
    Lock,
    Motion,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Case {
    Success,
    Grab,
    Covered,
    WithdrawKey,
    LockDrag,
    InterruptKey(Trigger),
    InterruptDrag(Trigger),
    DisplayLost,
    Expire,
}

struct Approval {
    access: Option<op::WindowAccess>,
    desktop: Option<op::DesktopAccess>,
    _fixture: Fixture,
    seat: op::AuthenticatedSeat,
    display: TrialDisplay,
    console: UnixStream,
    signer: Signer,
    lock: SessionLockState,
    catalog: sophia_protocol::ControlCatalog,
}

impl Approval {
    fn lock_round_trip(&mut self, indicator: &op::Indicator, while_locked: impl FnOnce()) {
        use crate::session_lock::{SessionUnlockVerdict, SessionVerdictOutcome};
        self.lock.lock().unwrap();
        self.seat.observe(&self.lock, self.catalog.generation);
        assert!(!self.seat.needs_notice());
        let epoch = self.lock.cover_epoch().unwrap();
        self.display.retire_cover(Some(epoch));
        assert!(!self.lock.observe_covered(Some(epoch), false));
        assert!(self.lock.observe_covered(Some(epoch), true));
        let rejected = self.lock.begin_attempt().unwrap();
        assert_eq!(
            self.lock.settle(rejected, SessionUnlockVerdict::Rejected),
            SessionVerdictOutcome::Failed(rejected, SessionUnlockVerdict::Rejected)
        );
        assert!(self.lock.holds_input());
        while_locked();
        let attempt = self.lock.begin_attempt().unwrap();
        self.lock.settle(attempt, SessionUnlockVerdict::Accepted);
        assert!(!self.lock.observe_unlocked(false));
        assert!(self.lock.observe_unlocked(true));
        self.display.retire_cover(None);
        self.seat.observe(&self.lock, self.catalog.generation);
        assert!(!self.seat.needs_notice());
        assert!(
            self.seat
                .presented(indicator, None, &self.lock, &self.catalog)
                .is_err()
        );
    }

    fn new() -> Self {
        Self::with_access(op::WindowAccess::Input)
    }
    fn with_access(access: op::WindowAccess) -> Self {
        Self::with_policy(Some(access), None)
    }
    fn with_policy(access: Option<op::WindowAccess>, desktop: Option<op::DesktopAccess>) -> Self {
        let fixture = Fixture::new();
        let mut seat =
            op::AuthenticatedSeat::new(op::Desktop::Disposable, &fixture.coordinator).unwrap();
        let catalog = sophia_protocol::ControlCatalog {
            generation: 5,
            commands: vec![],
        };
        let (channel, console) = UnixStream::pair().unwrap();
        console
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        seat.bind_owner(channel).unwrap();
        let mut owner = Self {
            access,
            desktop,
            console,
            _fixture: fixture,
            seat,
            signer: Signer::new(42),
            lock: SessionLockState::new(),
            display: TrialDisplay::new(),
            catalog,
        };
        let mut policy = owner.signer.policy(owner.catalog.clone());
        policy.consent = op::AssistantConsent::AskEveryTime;
        policy.profile = if desktop.is_some() {
            sophia_runtime::OperatorProfile::Operator
        } else {
            sophia_runtime::OperatorProfile::Isolated
        };
        policy.window_access = access;
        policy.desktop_access = desktop;
        owner.signer.prove(
            &mut owner.seat,
            op::Request::Enroll(policy),
            &owner.lock,
            &owner.catalog,
        );
        assert!(matches!(
            owner.answer("enroll", b'E', None),
            Some(op::OwnerEvent::Enrolled)
        ));
        owner
    }

    fn answer(
        &mut self,
        stage: &str,
        reply: u8,
        target: Option<op::WindowInput>,
    ) -> Option<op::OwnerEvent> {
        use std::io::{BufRead, BufReader, Write};
        self.display.show(&mut self.seat);
        let mut poll = || {
            self.seat
                .poll_owner(self.display.receipt(), None, &self.lock, &self.catalog)
                .unwrap()
        };
        assert!(poll().is_none());
        let mut line = String::new();
        BufReader::new(&self.console).read_line(&mut line).unwrap();
        let frame: serde_json::Value = serde_json::from_str(&line).unwrap();
        assert_eq!(frame["stage"], stage);
        assert_eq!(frame["commands"], serde_json::json!([]));
        assert!(frame["inspection"].is_null());
        let scope = match target {
            Some(w) => serde_json::json!({
                "seat": w.seat.raw(), "target": w.window.name(), "namespace": w.namespace.raw(),
                "application_session": w.application_session,
                "driver": w.driver.raw(), "driver_namespace": w.driver_namespace.raw(),
            }),
            None => serde_json::json!("ask-every-time"),
        };
        if self.desktop.is_none() {
            assert!(frame.get("desktop_access").is_none());
        }
        if self.desktop != Some(op::DesktopAccess::LaunchWitness) {
            assert!(frame.get("launch_application").is_none());
        }
        if self.desktop != Some(op::DesktopAccess::Capture) {
            assert!(frame.get("capture").is_none());
        }
        match self.access {
            None if self.desktop == Some(op::DesktopAccess::Capture) => {
                assert_eq!(frame["capture"], "once");
                assert!(frame.get("desktop_access").is_none());
            }
            None if self.desktop == Some(op::DesktopAccess::LaunchWitness) => {
                assert_eq!(frame["launch_application"], "launchproof");
                for name in [
                    "desktop_access",
                    "window_input",
                    "window_semantics",
                    "toggle",
                ] {
                    assert!(frame.get(name).is_none());
                }
            }
            None => {
                let grant = self.desktop.unwrap();
                assert_eq!(
                    frame["desktop_access"],
                    serde_json::json!({"input":grant.input(),"frames":grant.frames()})
                );
                for name in ["window_input", "window_semantics", "toggle"] {
                    assert!(frame.get(name).is_none());
                }
            }
            Some(op::WindowAccess::Input) => {
                assert!(frame.get("window_semantics").is_none() && frame.get("toggle").is_none());
                assert_eq!(frame["window_input"], scope);
            }
            Some(right @ (op::WindowAccess::CopyFromWindow | op::WindowAccess::PasteToWindow)) => {
                let copy = right == op::WindowAccess::CopyFromWindow;
                assert_eq!(
                    frame[if copy {
                        "copy_from_window"
                    } else {
                        "paste_to_window"
                    }],
                    scope
                );
                assert!(
                    frame
                        .get(if copy {
                            "paste_to_window"
                        } else {
                            "copy_from_window"
                        })
                        .is_none()
                );
                for name in ["window_input", "window_semantics", "toggle"] {
                    assert!(frame.get(name).is_none());
                }
            }
            Some(right) => {
                assert!(frame.get("window_input").is_none());
                assert_eq!(frame["window_semantics"], scope);
                assert_eq!(
                    frame["toggle"],
                    if right == op::WindowAccess::ReadToggle {
                        "read"
                    } else {
                        "activate"
                    }
                );
            }
        }
        let receipt: [u8; 16] = serde_json::from_value(frame["receipt"].clone()).unwrap();
        self.console
            .write_all(&[&[reply][..], &receipt].concat())
            .unwrap();
        poll()
    }

    fn approve(&mut self, window: op::WindowInput) -> (op::Indicator, op::WindowGrant) {
        let request = op::Request::Drive {
            principal: self.signer.principal(),
            lease_ms: 10_000,
            window,
        };
        self.signer
            .prove(&mut self.seat, request, &self.lock, &self.catalog);
        assert!(self.answer("admit", b'A', Some(window)).is_none());
        let Some(op::OwnerEvent::Granted(indicator, streams)) =
            self.answer("active", b'V', Some(window))
        else {
            panic!("missing input grant")
        };
        assert!(streams.commands.is_none() && streams.inspection.is_none());
        assert!(streams.desktop.is_none());
        (*indicator, streams.input.unwrap())
    }
}

fn scope(window: sophia_9p_authority::driver::Window) -> op::WindowInput {
    let driver = admission(3, 6);
    op::WindowInput {
        application_session: std::num::NonZeroU64::MIN,
        seat: SEAT,
        window,
        namespace: admission(1, 4).namespace.id,
        driver: driver.client_id,
        driver_namespace: driver.namespace.id,
        demo: None,
    }
}

#[test]
fn window_permission_expires_on_substitution_withdrawal_and_retirement() {
    let desktop = Desktop::new(4);
    let mut service = DriverService::new(SEAT, DEVICE, 1, 2, Duration::from_secs(2)).unwrap();
    service.set_active(true);
    service
        .allow(desktop.target.application.namespace.id, true)
        .unwrap();
    let w = service.register(desktop.target).unwrap();
    let driver = admission(3, 6);
    let mut owner = Approval::new();
    let (_indicator, grant) = owner.approve(scope(w));
    let (_peer, stream) = UnixStream::pair().unwrap();
    assert!(
        grant
            .open_toggle(&service, driver, desktop.target, stream)
            .is_err()
    );
    owner.seat.observe(&owner.lock, owner.catalog.generation);
    assert!(!owner.seat.needs_notice());
    for change in 0..5 {
        let mut requested = scope(w);
        match change {
            0 => requested.driver = admission(4, 6).client_id,
            1 => requested.driver_namespace = admission(3, 7).namespace.id,
            2 => requested.seat = SeatId::from_raw(2),
            _ => (),
        }
        let (_indicator, permission) = owner.approve(requested);
        if change == 3 {
            owner.seat.stop(owner.signer.principal());
        }
        if change == 4 {
            service.retire(w);
            assert_ne!(service.register(desktop.target).unwrap(), w);
        }
        assert!(permission.open(&mut service, driver).is_err());
        owner.seat.observe(&owner.lock, owner.catalog.generation);
        assert!(!owner.seat.needs_notice());
        assert!(service.deadline().is_none());
    }
}

#[test]
fn semantic_rights_never_open_an_input_stream_or_survive_presentation_loss() {
    use op::WindowAccess::*;
    use std::io::Read;
    for right in [ReadToggle, ActivateToggle] {
        let mut owner = Approval::with_access(right);
        let mut desktop = Desktop::new(4);
        let mut windows = DriverService::new(SEAT, DEVICE, 1, 2, Duration::from_secs(2)).unwrap();
        windows.set_active(true);
        let target = desktop.target;
        windows
            .allow(target.application.namespace.id, true)
            .unwrap();
        let mut w = windows.register(target).unwrap();
        let driver = admission(3, 6);
        let (_indicator, grant) = owner.approve(scope(w));
        assert!(grant.open(&mut windows, driver).is_err());
        owner.seat.observe(&owner.lock, owner.catalog.generation);
        assert!(!owner.seat.needs_notice());
        for change in 0..5 {
            desktop.head.frame_completed = true;
            let (_indicator, grant) = owner.approve(scope(w));
            let (mut peer, stream) = UnixStream::pair().unwrap();
            let result = grant.open_toggle(
                &windows,
                driver,
                if change == 0 { desktop.other } else { target },
                stream,
            );
            if change == 0 {
                assert!(result.is_err());
            } else {
                let (mut toggle, mut client) = result.unwrap();
                assert!(toggle.turn(&windows, Some(&desktop.scene())).unwrap());
                match change {
                    1 => desktop.head.frame_completed = false,
                    2 => {
                        windows.retire(w);
                        w = windows.register(target).unwrap();
                    }
                    3 => {
                        assert!(owner.seat.stop_current());
                    }
                    _ => {
                        windows.lock();
                        windows.set_active(true);
                    }
                }
                assert!(!toggle.turn(&windows, Some(&desktop.scene())).unwrap());
                desktop.head.frame_completed = true;
                assert!(!toggle.turn(&windows, Some(&desktop.scene())).unwrap());
                // A concurrently forked child can retain the other end until exec.
                for socket in [&mut client, &mut peer] {
                    socket
                        .set_read_timeout(Some(Duration::from_secs(2)))
                        .unwrap();
                    assert_eq!(socket.read(&mut [0]).unwrap(), 0);
                }
            }
            owner.seat.observe(&owner.lock, owner.catalog.generation);
            assert!(!owner.seat.needs_notice());
        }
    }
}

fn exercise(
    case: Case,
    desktop: &mut Desktop,
    s: &mut DriverService,
    w: sophia_9p_authority::driver::Window,
    app: Option<&x_fixture::Fixture>,
) -> usize {
    let mut owner = Approval::new();
    let mut request = scope(w);
    request.namespace = desktop.target.application.namespace.id;
    let (indicator, permission) = owner.approve(request);
    let (g, c) = permission.open(s, admission(3, 6)).unwrap();
    let mut peer = Command::new(std::env::var_os("SOPHIA_WINDOW_DRIVER_PEER").unwrap())
        .env_clear()
        .stdin(Stdio::from(OwnedFd::from(c)))
        .spawn()
        .unwrap();
    let end = Instant::now() + Duration::from_secs(8);
    let mut count = 0;
    let mut repeat =
        crate::operator::DriverRepeat::new(sophia_engine::KeyRepeatConfig::new(100, 10).unwrap());
    loop {
        s.turn().unwrap();
        // With the key held, the owner never commits the release. Only the
        // service's own deadline may decide it, before the peer closes.
        if s.pending() && !(case == Case::Expire && count == 1) {
            count += 1;
            match (case, count) {
                (Case::WithdrawKey, 2) => owner.seat.stop(owner.signer.principal()),
                (Case::InterruptKey(trigger), 2) | (Case::InterruptDrag(trigger), 4) => {
                    let key = matches!(case, Case::InterruptKey(_));
                    let deadline = s.deadline().unwrap();
                    if let Some(app) = app {
                        app.verify_held(key);
                    }
                    assert!(peer.try_wait().unwrap().is_none());
                    let mut check_release = || {
                        // Leave the mailbox untouched until the next commit, even across unlock.
                        if let Some(app) = app {
                            while s.pending() {
                                assert!(Instant::now() < deadline, "release stalled");
                                s.turn().unwrap();
                            }
                            assert!(s.deadline().is_none());
                            app.verify_release(key);
                            assert!(Instant::now() < deadline, "release missed the deadline");
                        }
                    };
                    match trigger {
                        Trigger::Lock => owner.lock_round_trip(&indicator, check_release),
                        Trigger::Motion => {
                            let motion = sophia_protocol::InputEventPacket {
                                kind: InputEventKind::PointerMotion,
                                ..crate::live_session::operator_trial_display::pause(2, false)
                            };
                            let mut events = vec![motion.clone()];
                            crate::live_session::preempt_operator(
                                Some(&mut owner.seat),
                                &mut Default::default(),
                                &mut events,
                            );
                            assert_eq!(events, [motion]);
                            assert!(!owner.seat.needs_notice());
                            check_release();
                        }
                    }
                }
                (Case::DisplayLost, 4) => owner.display.clear(),
                (Case::LockDrag, 4) => {
                    s.lock();
                    s.set_active(true);
                }
                (Case::Covered, 3) => desktop.head.layers[1].geometry.x = 100,
                _ => {}
            }
            let mut scene = desktop.scene();
            if case == Case::Grab {
                scene.keyboard_grab = Some(desktop.other.surface);
            }
            if s.commit_next(&scene).is_none() && s.pending() {
                count -= 1;
            }
            if case == Case::WithdrawKey {
                let times = if count == 1 {
                    [0, 99, 100]
                } else {
                    [110, 120, 130]
                };
                for time in times {
                    repeat.advance(s, &scene, time, |code| code == 30);
                }
            }
        }
        if let Some(status) = peer.try_wait().unwrap() {
            assert_eq!(
                status.code(),
                Some(i32::from(case != Case::Success)),
                "{case:?}"
            );
            break;
        }
        if Instant::now() >= end {
            let _ = peer.kill();
            let _ = peer.wait();
            panic!("driver deadline");
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    s.turn().unwrap();
    let (lost, entries) = s.journal();
    assert_eq!(lost, 0);
    let (applied, failure) = match case {
        Case::Success => (5, None),
        Case::Grab => (0, Some(Outcome::NotTargetable)),
        Case::Covered => (2, Some(Outcome::NotTargetable)),
        Case::WithdrawKey | Case::InterruptKey(_) => (1, Some(Outcome::GrantEnded)),
        Case::DisplayLost | Case::InterruptDrag(_) => (3, Some(Outcome::GrantEnded)),
        Case::LockDrag => (3, Some(Outcome::EpochChanged)),
        Case::Expire => (1, Some(Outcome::Expired)),
    };
    let expected = applied + usize::from(failure.is_some());
    // The expired request was never offered for commit.
    assert_eq!(count, expected - usize::from(case == Case::Expire));
    let entries: Vec<_> = entries.collect();
    assert_eq!(entries.len(), expected);
    for (i, j) in entries.into_iter().enumerate() {
        assert_eq!((j.grant, j.window), (g, w));
        assert_eq!(
            j.origin,
            sophia_protocol::AuthorityRoutedInputOrigin::Synthetic
        );
        assert_eq!(
            j.decision,
            Decision::Finished {
                sequence: i as u64 + 1,
                outcome: if i < applied {
                    Outcome::Applied
                } else {
                    failure.unwrap()
                }
            }
        );
    }
    if matches!(case, Case::InterruptKey(_) | Case::InterruptDrag(_)) {
        assert!(s.deadline().is_none() && !s.pending());
        let (_fresh_indicator, fresh) = owner.approve(request);
        let (next, _stream) = fresh.open(s, admission(3, 6)).unwrap();
        assert_ne!(next.generation, g.generation);
        drop(indicator);
        s.revoke(g);
        s.turn().unwrap();
        assert!(s.commit_next(&desktop.scene()).is_none());
        assert!(s.deadline().is_some() && !s.pending());
        assert_eq!(s.journal().1.count(), expected);
    }
    applied
}

fn verify_mailbox(
    case: Case,
    s: &mut DriverService,
    w: sophia_9p_authority::driver::Window,
    applied: usize,
) {
    use InputEventKind::{Key, PointerButton, PointerMotion};
    let mut keyboard =
        sophia_engine::TextKeyboard::new("", "", "us", "", "", "C.UTF-8".as_ref()).unwrap();
    let mut text = String::new();
    let mut held = false;
    let mut moved = false;
    let mut delivered = 0;
    let mut pulses = 0;
    while let Some(event) = s.next_event(w) {
        if event.repeat {
            assert!(
                matches!(
                    event.kind,
                    Key {
                        keycode: 30,
                        pressed: true
                    }
                ) && delivered == 1
            );
            pulses += 1;
            continue;
        }
        delivered += 1;
        match event.kind {
            Key { keycode, pressed } => {
                assert!(delivered <= 2 && keycode == 30 && pressed == (delivered == 1));
                let key =
                    keyboard.map_text_key(sophia_protocol::DeviceId::from_raw(1), keycode, pressed);
                if pressed {
                    text.push_str(key.text.as_deref().unwrap());
                }
            }
            PointerButton { button, pressed } => {
                assert!(button == 272 && pressed != held);
                assert!((event.x, event.y) == if moved { (-1, 0) } else { (12, 34) });
                held = pressed;
            }
            PointerMotion => {
                assert!(held && !moved && (event.x, event.y) == (-1, 0));
                moved = true;
            }
            _ => panic!("unexpected event class"),
        }
    }
    assert_eq!(
        delivered,
        applied
            + usize::from(matches!(
                case,
                Case::WithdrawKey
                    | Case::LockDrag
                    | Case::DisplayLost
                    | Case::InterruptKey(_)
                    | Case::InterruptDrag(_)
                    | Case::Expire
            ))
    );
    assert!(text == if applied > 0 { "a" } else { "" });
    assert_eq!(pulses, usize::from(case == Case::WithdrawKey));
    assert!(!held && moved == (case == Case::Success));
}

#[test]
fn one_budget_two_grants_and_no_revival_on_reopen() {
    use crate::live_session::x_frontend::xtest::{
        LiveXTestEvidence, LiveXTestInjectionPolicy, LiveXTestPointerScene, startup_switch,
    };
    use sophia_input_authority::{RegistrationError, RequestCompletion};
    use sophia_protocol::{InjectionIssueRefusal, InjectionRefusal};
    use sophia_x_authority::{
        ConnectionNotifier, PrivateRequestBarrier, XServerFrontendInjectionPolicy,
        XServerFrontendRouteBroker,
    };
    use std::sync::Arc;
    let mut s = DriverService::new(SEAT, DEVICE, 1, 2, Duration::from_secs(2)).unwrap();
    s.set_active(true);
    let namespace = admission(1, 4).namespace.id;
    assert!(s.injection_switch(namespace).is_none());
    let mut standalone = None;
    let other = SeatId::from_raw(2);
    let x_only = startup_switch(SEAT, namespace, None, &mut standalone).unwrap();
    assert!(x_only.open());
    drop(standalone.take());
    assert!(!x_only.open());
    assert!(startup_switch(other, namespace, Some(&mut s), &mut standalone).is_none());
    assert!(s.injection_switch(namespace).is_none());
    let switch = startup_switch(SEAT, namespace, Some(&mut s), &mut standalone).unwrap();
    assert!(standalone.is_none());
    s.allow(namespace, true).unwrap();
    let mut broker = XServerFrontendRouteBroker::new(std::num::NonZeroUsize::new(4).unwrap());
    let policy = LiveXTestInjectionPolicy {
        namespace,
        seat: SEAT,
        device: DEVICE,
        sender: broker.routed_input_sender(),
        switch,
        evidence: Arc::new(LiveXTestEvidence::default()),
        scene: Arc::new(LiveXTestPointerScene::default()),
    };
    assert_eq!(
        policy.issue(admission(30, 6), DEVICE).err(),
        Some(InjectionIssueRefusal::Denied)
    );
    let mut clients: Vec<_> = (1..=16)
        .map(|id| policy.issue(admission(id, 4), DEVICE).unwrap())
        .collect();
    let (peer, server) = UnixStream::pair().unwrap();
    let end = Instant::now() + Duration::from_secs(8);
    assert!(
        s.admit(
            admission(30, 6),
            namespace,
            end,
            server.try_clone().unwrap()
        )
        .is_err()
    );
    clients.pop();
    let g = s.admit(admission(30, 6), namespace, end, server).unwrap();
    assert_eq!(
        policy.issue(admission(16, 4), DEVICE).err(),
        Some(InjectionIssueRefusal::Denied)
    );
    let notifier = ConnectionNotifier::new().unwrap();
    let barrier = PrivateRequestBarrier::over(&notifier);
    assert!(clients[0].report_completions_to(barrier.clone()));
    let surface = SurfaceId::new(1, 1);
    policy.sender.set_synthetic_admitted(false);
    assert_eq!(
        clients[0].submit_key(surface, 30, true),
        Err(InjectionRefusal::Denied)
    );
    policy.sender.set_synthetic_admitted(true);
    clients[0].submit_key(surface, 30, true).unwrap();
    assert!(barrier.armed());
    s.allow(namespace, false).unwrap();
    assert!(s.deadline().is_none());
    s.allow(namespace, true).unwrap();
    assert_eq!(
        clients[0].submit_key(surface, 30, true),
        Err(InjectionRefusal::Denied)
    );
    assert_eq!(
        policy.issue(admission(16, 4), DEVICE).err(),
        Some(InjectionIssueRefusal::Denied)
    );
    assert_eq!(broker.route_pending().unwrap(), 0);
    assert_eq!(
        barrier.take(),
        Some(RequestCompletion::Refused(
            RegistrationError::StaleGeneration
        ))
    );
    let (_other, stream) = UnixStream::pair().unwrap();
    let fresh = s.admit(admission(30, 6), namespace, end, stream).unwrap();
    assert_ne!(fresh, g);
    s.revoke(g);
    assert_eq!(s.deadline(), Some(end));
    drop(peer);
}

#[test]
#[ignore = "requires trusted SOPHIA_SEMANTIC_C and SOPHIA_SEMANTIC_RUST test peers"]
fn independent_semantic_peers() {
    let c = std::env::var_os("SOPHIA_SEMANTIC_C").expect("C peer");
    let rust = std::env::var_os("SOPHIA_SEMANTIC_RUST").expect("Rust peer");
    for recipient in [&c, &rust] {
        for producer in [&c, &rust] {
            for replace in [false, true] {
                check_pair(producer, recipient, true, replace);
                check_pair(producer, recipient, false, replace);
            }
        }
    }
}

fn check_pair(
    producer: &std::ffi::OsStr,
    recipient: &std::ffi::OsStr,
    activate: bool,
    replace: bool,
) {
    use std::io::Read;
    use std::sync::mpsc;
    let desktop = Desktop::new(4);
    let mut windows = DriverService::new(SEAT, DEVICE, 1, 2, Duration::from_secs(2)).unwrap();
    windows.set_active(true);
    let w = windows.register(desktop.target).unwrap();
    // No injection switch enabled. The operator has only the signed toggle grant.
    let mut owner = Approval::with_access(if activate {
        op::WindowAccess::ActivateToggle
    } else {
        op::WindowAccess::ReadToggle
    });
    let (_indicator, grant) = owner.approve(scope(w));
    let (p, s) = UnixStream::pair().unwrap();
    let (mut toggle, r) = grant
        .open_toggle(&windows, admission(3, 6), desktop.target, s)
        .unwrap();
    assert_eq!(toggle.lease(), 1);
    let clients = [
        (producer, if activate { "producer" } else { "publish" }, p),
        (recipient, if activate { "recipient" } else { "observe" }, r),
    ];
    let (tx, rx) = mpsc::channel();
    let mut children = Vec::new();
    for (path, mode, stream) in clients {
        let socket = OwnedFd::from(stream);
        let mut child = Command::new(path)
            .env_clear()
            .arg(mode)
            .stdin(Stdio::from(socket))
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut out = child.stdout.take().unwrap();
        let sender = tx.clone();
        std::thread::spawn(move || {
            let expected = format!("semantic_peer {mode} pass\n");
            let mut line = vec![0; expected.len()];
            let ok = out.read_exact(&mut line).is_ok() && line == expected.as_bytes();
            let _ = sender.send(ok);
        });
        children.push(child);
    }
    drop(tx);
    let mut passed = 0;
    let deadline = Instant::now() + Duration::from_secs(12);
    while Instant::now() < deadline && passed < children.len() {
        if !toggle.turn(&windows, Some(&desktop.scene())).unwrap() {
            break;
        }
        match rx.try_recv() {
            Ok(true) => passed += 1,
            Err(mpsc::TryRecvError::Empty) => std::thread::sleep(Duration::from_millis(1)),
            _ => break,
        }
    }
    if replace {
        // Identical application and presentation, but the reviewed window has gone.
        windows.retire(w);
        assert_ne!(windows.register(desktop.target).unwrap(), w);
    } else {
        assert!(owner.seat.stop_current());
    }
    assert!(!toggle.turn(&windows, Some(&desktop.scene())).unwrap());
    owner.seat.observe(&owner.lock, owner.catalog.generation);
    assert!(!owner.seat.needs_notice());
    let mut clean = true;
    for child in &mut children {
        while child.try_wait().unwrap().is_none() {
            if Instant::now() >= deadline {
                let _ = child.kill();
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        clean &= child.wait().unwrap().success();
    }
    assert!(clean);
    assert_eq!(passed, children.len());
}
