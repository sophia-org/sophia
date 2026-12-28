//! The owner loop's side: the same driver connection, through the shared input.
use super::*;
use crate::live_session::RoutedInputIngress;
use crate::live_session::demo_window::{DemoDesktop, DemoWindow};
use crate::live_session::window_images::tests::opened;
use crate::namespace_launch::native_windows::NativeWindows;
use sophia_engine::ApplicationRouteLeaseState;
use sophia_protocol::{AuthorityRoutedInput, AuthorityRoutedInputOrigin, OutputId};
use std::cell::{Cell, RefCell};

#[path = "agent_access.rs"]
mod agent_access;

const SCREEN: Rect = Rect {
    x: 0,
    y: 0,
    width: 400,
    height: 300,
};

/// Stands for the one input path of Session.
#[derive(Default)]
struct Input {
    accepts: Cell<bool>,
    sent: RefCell<Vec<AuthorityRoutedInput>>,
    /// The X server's queue takes nothing more.
    full: Cell<bool>,
    /// Brought up past that queue.
    released: RefCell<Vec<AuthorityRoutedInput>>,
}

impl RoutedInputIngress for Input {
    fn try_send(
        &self,
        route: AuthorityRoutedInput,
    ) -> Result<(), std::sync::mpsc::TrySendError<AuthorityRoutedInput>> {
        if self.full.get() {
            return Err(std::sync::mpsc::TrySendError::Full(route));
        }
        self.sent.borrow_mut().push(route);
        Ok(())
    }

    fn capacity(&self) -> usize {
        1
    }

    fn accepts(&self, _: SurfaceId) -> bool {
        self.accepts.get()
    }

    fn release_synthetic(&self, route: &AuthorityRoutedInput) {
        self.released.borrow_mut().push(route.clone());
    }
}

struct Loop {
    owner: DemoWindow,
    windows: NativeWindows,
    desktop: Desktop,
    viewports: Vec<(OutputId, Rect)>,
    leases: ApplicationRouteLeaseState,
    input: Input,
    pipe: Pipeline,
    file: Fid,
    steps: DemoSteps,
}

/// An application's window on a desktop, for a login's own agent.
pub(in crate::live_session) struct Stage {
    pub(in crate::live_session) windows: NativeWindows,
    desktop: Desktop,
    viewports: Vec<(OutputId, Rect)>,
    leases: ApplicationRouteLeaseState,
    input: Input,
}

impl Stage {
    pub(in crate::live_session) fn new() -> (Self, impl Sized) {
        let desktop = Desktop::new(4);
        let (windows, kept) =
            opened(&[("demo", desktop.target.application, desktop.target.surface)]);
        let input = Input::default();
        input.accepts.set(true);
        let this = Self {
            windows,
            viewports: vec![(desktop.head.output, SCREEN)],
            desktop,
            leases: ApplicationRouteLeaseState::default(),
            input,
        };
        (this, kept)
    }

    /// The agent's own admission, in the namespace of its launch.
    pub(in crate::live_session) fn driver(recipe: RecipeName) -> DemoWindow {
        DemoWindow::new(SEAT, admission(7, 2), recipe).unwrap()
    }

    pub(in crate::live_session) fn turn(
        &self,
        agent: &mut crate::live_session::assistant::Agent,
        seat: &mut crate::operator::AuthenticatedSeat,
        shown: bool,
    ) {
        let desktop = DemoDesktop {
            routes: &self.desktop.layout.client_routes,
            focused: &self.desktop.focus,
            committed: &self.desktop.committed,
            heads: std::slice::from_ref(&self.desktop.head),
            viewports: &self.viewports,
            leases: &self.leases,
        };
        agent.demo_turn(seat, &self.windows, shown.then_some(&desktop), &self.input);
    }

    pub(in crate::live_session) fn sent(&self) -> Vec<InputEventKind> {
        let sent = self.input.sent.borrow();
        sent.iter().map(|route| route.request.kind).collect()
    }
}

/// `opened` keeps the applications' ends, which the caller has to hold.
fn started(click: (i32, i32)) -> (Loop, impl Sized) {
    let run = Run::at(click);
    let target = run.desktop.target;
    let (windows, kept) = opened(&[("demo", target.application, target.surface)]);
    let mut owner = DemoWindow::new(SEAT, admission(7, 9), run.steps.recipe).unwrap();
    owner.service = run.service;
    owner.offered = Some((run.bound, target));
    owner.running = Some(run.demo);
    let input = Input::default();
    input.accepts.set(true);
    let this = Loop {
        owner,
        windows,
        viewports: vec![(run.desktop.head.output, SCREEN)],
        desktop: run.desktop,
        leases: ApplicationRouteLeaseState::default(),
        input,
        pipe: run.pipe,
        file: run.file,
        steps: run.steps,
    };
    (this, kept)
}

impl Loop {
    fn write(&mut self, step: usize) {
        let record = self.steps.records()[step];
        self.pipe.write(self.file, 0, &record).unwrap();
        let reply = answer(&mut self.pipe, &mut self.owner.service);
        assert!(matches!(reply, Reply::Write(16)));
    }

    fn turn(&mut self) -> bool {
        let desktop = DemoDesktop {
            routes: &self.desktop.layout.client_routes,
            focused: &self.desktop.focus,
            committed: &self.desktop.committed,
            heads: std::slice::from_ref(&self.desktop.head),
            viewports: &self.viewports,
            leases: &self.leases,
        };
        self.owner.turn(&self.windows, Some(&desktop), &self.input)
    }

    fn step(&mut self, step: usize) {
        self.write(step);
        assert!(self.turn());
        self.pipe.read(self.file, 0, 16).unwrap();
        let reply = answer(&mut self.pipe, &mut self.owner.service);
        assert!(matches!(reply, Reply::Read(bytes) if bytes[8] == 1));
    }

    fn sent(&self) -> Vec<InputEventKind> {
        let sent = self.input.sent.take();
        sent.iter().map(|route| route.request.kind).collect()
    }
}

const fn key(keycode: u32, pressed: bool) -> InputEventKind {
    InputEventKind::Key { keycode, pressed }
}

const fn button(pressed: bool) -> InputEventKind {
    InputEventKind::PointerButton {
        button: 272,
        pressed,
    }
}

#[test]
fn the_steps_take_the_seats_input_path_and_say_who_made_them() {
    let (mut run, _kept) = started((30, 60));
    let surface = run.desktop.target.surface;
    for step in 0..6 {
        run.step(step);
    }
    let sent = run.input.sent.take();
    assert!(sent.iter().all(|route| {
        route.origin == AuthorityRoutedInputOrigin::Synthetic
            && route.request.serial == 0
            && route.request.target_surface == surface
            && ![1, 2, 3].contains(&route.request.device.raw())
    }));
    let kinds: Vec<_> = sent.iter().map(|route| route.request.kind).collect();
    let keys = [key(57, true), key(57, false), key(14, true), key(14, false)];
    assert_eq!(kinds, [&keys[..], &[button(true), button(false)]].concat());
    assert_eq!(sent[4].request.local_position, Point { x: 30.0, y: 60.0 });
}

#[test]
fn a_press_waits_until_the_window_accepts_and_the_owner_knows_when_to_look() {
    let (mut run, _kept) = started((30, 60));
    run.input.accepts.set(false);
    run.write(0);
    assert!(run.turn() && run.sent().is_empty());
    run.input.accepts.set(true);
    assert!(run.turn());
    assert_eq!(run.sent(), [key(57, true)]);
}

#[test]
fn without_a_desktop_it_ends_and_what_is_down_comes_up_first() {
    for (steps, up) in [(1, key(57, false)), (5, button(false))] {
        let (mut run, _kept) = started((30, 60));
        for step in 0..steps {
            run.step(step);
        }
        run.sent();
        let (window, _) = run.owner.offered.unwrap();
        assert!(!run.owner.turn(&run.windows, None, &run.input));
        assert_eq!(run.sent(), [up]);
        assert!(run.owner.service.active_target(window).is_none(), "void");
        assert!(!run.turn(), "it does not come back");
        assert!(run.sent().is_empty() && run.owner.running.is_none());
    }
}

#[test]
fn a_window_that_has_gone_is_sent_nothing() {
    let (mut run, _kept) = started((30, 60));
    run.step(0);
    run.sent();
    run.windows = NativeWindows::default();
    assert!(!run.turn());
    assert!(run.sent().is_empty() && run.owner.running.is_none());
}

#[test]
fn a_click_needs_the_pointer_and_a_place_below_the_notice() {
    let at = |click, holder: Option<fn(&Desktop) -> Target>| {
        let (mut run, _kept) = started(click);
        for step in 0..4 {
            run.step(step);
        }
        run.sent();
        if let Some(target) = holder.map(|holder| holder(&run.desktop)) {
            super::super::super::bound_lease(&mut run.leases, target.surface, target.application);
        }
        run.write(4);
        let live = run.turn();
        assert_eq!(run.sent(), if live { vec![button(true)] } else { vec![] });
        live
    };
    assert!(at((30, 40), None));
    assert!(!at((30, 39), None), "under the notice");
    assert!(at((30, 60), Some(|desktop| desktop.target)));
    assert!(!at((30, 60), Some(|desktop| desktop.other)), "a grab");
}

#[test]
fn only_the_one_window_of_the_one_application_is_offered() {
    let app = |id, surface| (admission(id, 4), SurfaceId::new(surface, 1));
    let [(a, one), (b, two)] = [app(1, 101), app(2, 102)];
    let recipe = RecipeName::new("demo").unwrap();
    let mut owner = DemoWindow::new(SEAT, admission(7, 9), recipe).unwrap();
    let mut offer = |windows: &NativeWindows| {
        assert!(!owner.turn(windows, None, &Input::default()));
        let offer = owner.offer()?;
        assert!(owner.service.active_target(offer.window).is_some());
        let before = owner.offer()?;
        assert!(owner.service.active_target(offer.window).is_none(), "void");
        Some(before)
    };
    assert!(offer(&NativeWindows::default()).is_none());
    for (what, windows) in [
        ("another recipe", vec![("other", a, one)]),
        ("two applications", vec![("demo", a, one), ("demo", b, two)]),
    ] {
        let (windows, _kept) = opened(&windows);
        assert!(offer(&windows).is_none(), "{what}");
    }
    let (windows, _kept) = opened(&[("other", b, two), ("demo", a, one)]);
    let facts = offer(&windows).unwrap();
    assert_eq!(facts.demo, Some(a.client_id));
    assert_eq!(facts.namespace, a.namespace.id);
    assert_eq!(
        (facts.driver, facts.seat),
        (admission(7, 9).client_id, SEAT)
    );
}
