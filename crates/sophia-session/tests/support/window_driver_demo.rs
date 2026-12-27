//! The approved steps from a driver's own connection to a native window's seat.
use super::*;
use crate::operator::{DemoInput, DemoSteps, RecipeName};
use sophia_9p_authority::driver::{DriverFence, Transition};
use sophia_9p_authority::windows::{WindowCommand, WindowSeat};
use sophia_9p_client::pipeline::{Pipeline, PipelineLimits, Reply};
use sophia_9p_client::records::Fid;
use sophia_protocol::application_files::{WindowInput, WindowModifiers};
use sophia_protocol::{AuthorityRoutedInputMode, NamespaceId, Rect};
use std::sync::{Arc, Mutex};

#[path = "demo_window.rs"]
pub(in crate::live_session) mod owner_loop;

const LIMIT: Duration = Duration::from_secs(10);
const WINDOW: u8 = 1;
const NUM_LOCK: u8 = 1 << 5;
const SHIFT: u8 = 1;

struct Lease(Arc<Mutex<bool>>);

impl DriverFence for Lease {
    fn with_live(&self, action: &mut dyn FnMut()) {
        if *self.0.lock().unwrap() {
            action();
        }
    }
}

struct Run {
    desktop: Desktop,
    service: DriverService,
    demo: DemoInput,
    bound: sophia_9p_authority::driver::Window,
    steps: DemoSteps,
    lease: Arc<Mutex<bool>>,
    pipe: Pipeline,
    file: Fid,
    window: WindowSeat<u8>,
    /// The screen below the notice.
    clear: Rect,
    grab: Option<SurfaceId>,
}

/// One answer of the service, which this same thread turns.
fn answer(pipe: &mut Pipeline, service: &mut DriverService) -> Reply {
    let deadline = Instant::now() + LIMIT;
    loop {
        service.turn().unwrap();
        pipe.poll().unwrap();
        if let Some((_, reply)) = pipe.take_reply() {
            return reply;
        }
        assert!(Instant::now() < deadline, "no answer");
    }
}

impl Run {
    fn new() -> Self {
        Self::at((30, 60))
    }

    fn at(click: (i32, i32)) -> Self {
        let desktop = Desktop::new(4);
        let mut service = DriverService::new(SEAT, DEVICE, 1, 2, LIMIT).unwrap();
        service.set_active(true);
        let namespace = desktop.target.application.namespace.id;
        service.allow(namespace, true).unwrap();
        let bound = service.register_native(desktop.target).unwrap();
        let lease = Arc::new(Mutex::new(true));
        let (server, client) = UnixStream::pair().unwrap();
        let grant = service
            .admit_window(
                admission(7, 9),
                NamespaceId::from_raw(4),
                bound,
                Instant::now() + LIMIT,
                server,
                Box::new(Lease(lease.clone())),
            )
            .unwrap();
        // It negotiates before it returns, and the service is turned here.
        let start = std::thread::spawn(|| Pipeline::over(client, PipelineLimits::default(), LIMIT));
        while !start.is_finished() {
            service.turn().unwrap();
            std::thread::yield_now();
        }
        let mut pipe = start.join().unwrap().unwrap();
        let (_, root) = pipe.attach(b"", b"").unwrap();
        assert!(matches!(answer(&mut pipe, &mut service), Reply::Attach(_)));
        let name = bound.name();
        let path = [&b"inject"[..], name.as_bytes(), b"input"];
        let (_, file) = pipe.walk(root, &path).unwrap();
        assert!(matches!(answer(&mut pipe, &mut service), Reply::Walk(_)));
        pipe.lopen(file, 2).unwrap();
        assert!(matches!(
            answer(&mut pipe, &mut service),
            Reply::Lopen { .. }
        ));
        let steps = DemoSteps {
            recipe: RecipeName::new("demo").unwrap(),
            size: (100, 100),
            click,
        };
        let mut window = WindowSeat::default();
        window.focus(Some(WINDOW));
        window.take();
        Self {
            bound,
            demo: DemoInput::new(grant, bound, desktop.target, SEAT, steps),
            clear: Rect {
                x: 0,
                y: 40,
                width: 400,
                height: 260,
            },
            grab: None,
            desktop,
            service,
            steps,
            lease,
            pipe,
            file,
            window,
        }
    }

    fn write(&mut self, record: [u8; 16]) {
        self.pipe.write(self.file, 0, &record).unwrap();
        let reply = answer(&mut self.pipe, &mut self.service);
        assert!(matches!(reply, Reply::Write(16)));
    }

    /// The outcome and its cause.
    fn result(&mut self) -> [u8; 2] {
        self.pipe.read(self.file, 0, 16).unwrap();
        let Reply::Read(bytes) = answer(&mut self.pipe, &mut self.service) else {
            panic!("no result")
        };
        [bytes[8], bytes[12]]
    }

    fn turn_with(&mut self, seen: bool) -> bool {
        let accepts = self.window.accepts(WINDOW);
        let mut scene = self.desktop.scene();
        scene.pointer_grab = self.grab;
        let window = &mut self.window;
        let surface = self.desktop.target.surface;
        let mut send = |event: Transition| {
            let request = RoutedInputRequest {
                serial: 0,
                seat: SEAT,
                device: DEVICE,
                time_msec: 0,
                target_surface: surface,
                global_position: Point::default(),
                local_position: Point {
                    x: event.x.into(),
                    y: event.y.into(),
                },
                kind: event.kind,
            };
            window.route(WINDOW, &request, AuthorityRoutedInputMode::Deliver);
        };
        let scene = seen.then_some((&scene, self.clear));
        self.demo.turn(&mut self.service, scene, accepts, &mut send)
    }

    fn turn(&mut self) -> bool {
        self.turn_with(true)
    }

    /// Writes and applies the first `count` steps.
    fn after(count: usize) -> Self {
        let mut run = Self::new();
        for record in &run.steps.records()[..count] {
            run.write(*record);
            assert!(run.turn());
            assert_eq!(run.result(), [1, 0]);
        }
        run
    }

    fn heard(&mut self) -> Vec<(u32, bool)> {
        let kept = |(_, command)| match command {
            WindowCommand::Input(
                WindowInput::Key { code, pressed, .. } | WindowInput::Button { code, pressed, .. },
            ) => Some((code, pressed)),
            _ => None,
        };
        self.window.take().into_iter().filter_map(kept).collect()
    }

    /// The next step is refused, and so is all that follows.
    fn ends(&mut self) {
        assert!(!self.turn());
        assert!(!self.turn(), "final");
        assert!(self.service.deadline().is_none());
    }
}

const ALL: [(u32, bool); 6] = [
    (57, true),
    (57, false),
    (14, true),
    (14, false),
    (272, true),
    (272, false),
];

#[test]
fn the_window_hears_the_approved_steps_once_and_nothing_after_them() {
    let mut run = Run::after(6);
    let click = |pressed| {
        WindowCommand::Input(WindowInput::Button {
            code: 272,
            pressed,
            modifiers: WindowModifiers::NONE,
            x: 30,
            y: 60,
        })
    };
    let heard = run.window.take();
    assert!(heard.ends_with(&[(WINDOW, click(true)), (WINDOW, click(false))]));
    let first = run.steps.records()[0];
    run.write(first);
    run.ends();
    assert_eq!(run.heard(), []);
    assert_eq!(Run::after(6).heard(), ALL);
}

#[test]
fn another_step_than_the_next_one_ends_the_grant() {
    let [press, _, other, .., click, _] = Run::new().steps.records();
    let mut elsewhere = click;
    elsewhere[8] += 1;
    for (done, record) in [(0, other), (1, press), (4, elsewhere)] {
        let mut run = Run::after(done);
        run.heard();
        run.write(record);
        run.ends();
        // At most what was still down comes up.
        let owed = if done == 1 { &[(57, false)][..] } else { &[] };
        assert_eq!(run.heard(), owed);
    }
}

#[test]
fn a_press_waits_for_a_held_modifier_but_not_for_num_lock() {
    let mut run = Run::new();
    let [press, release, ..] = run.steps.records();
    run.window
        .keyboard(WindowModifiers::new(SHIFT | NUM_LOCK), 0);
    run.write(press);
    assert!(run.turn() && run.turn());
    assert_eq!(run.heard(), []);
    run.window.keyboard(WindowModifiers::new(NUM_LOCK), 0);
    assert!(run.turn());
    assert_eq!(run.heard(), [(57, true)]);
    assert_eq!(run.result(), [1, 0]);
    // The release does not wait for the driver's own key, nor for Shift.
    run.window.keyboard(WindowModifiers::new(SHIFT), 0);
    run.write(release);
    assert!(run.turn());
    assert_eq!(run.heard(), [(57, false)]);
}

#[test]
fn what_is_down_when_the_grant_ends_comes_up_in_the_same_turn() {
    type End = fn(&mut Run) -> bool;
    let ends: [(&str, End); 4] = [
        ("physical input or a lock", |run| run.turn_with(false)),
        ("the owner's stop", |run| {
            *run.lease.lock().unwrap() = false;
            run.turn()
        }),
        ("another size", |run| {
            run.desktop.head.layers[0].geometry.width += 1;
            run.turn()
        }),
        ("another focus", |run| {
            let desktop = &mut run.desktop;
            let other = desktop.other.surface;
            desktop.focus.focus_surface(SEAT, other, &desktop.committed);
            run.turn()
        }),
    ];
    for (what, end) in ends {
        for (done, code) in [(1, 57), (5, 272)] {
            let mut run = Run::after(done);
            run.heard();
            assert!(!end(&mut run), "{what}");
            assert_eq!(run.heard(), [(code, false)], "{what}");
            run.ends();
            assert_eq!(run.heard(), [], "{what}");
        }
        let mut waiting = Run::new();
        waiting.write(waiting.steps.records()[0]);
        assert!(!end(&mut waiting), "{what}");
        assert_eq!(waiting.heard(), [], "{what}");
    }
}

#[test]
fn a_click_under_the_notice_or_against_a_grab_is_refused() {
    type Change = fn(&mut Run);
    let changes: [Change; 3] = [
        |run| run.clear.y = 61,
        |run| run.clear.width = 130,
        |run| run.grab = Some(run.desktop.other.surface),
    ];
    for change in changes {
        let mut run = Run::after(4);
        run.heard();
        change(&mut run);
        run.write(run.steps.records()[4]);
        run.ends();
        assert_eq!(run.heard(), []);
    }
}

#[test]
fn the_grant_ends_one_second_after_the_last_step() {
    let mut run = Run::after(5);
    run.write(run.steps.records()[5]);
    let before = Instant::now();
    assert!(run.turn());
    let after = Instant::now();
    let second = Duration::from_secs(1);
    assert_eq!(run.result(), [1, 0], "the last result can be read");
    std::thread::sleep(Duration::from_millis(700));
    let live = run.turn();
    assert!(live || before.elapsed() >= second, "too early");
    std::thread::sleep((after + second).saturating_duration_since(Instant::now()));
    run.ends();
}
