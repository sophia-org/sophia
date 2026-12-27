//! The demo permission through the real login manager, signer and agent.
use super::*;
use crate::live_session::tests::application_lease_routing::window_driver::demo::owner_loop::Stage;
use sophia_protocol::InputEventKind;

const fn key(keycode: u32, pressed: bool) -> InputEventKind {
    InputEventKind::Key { keycode, pressed }
}

struct Login {
    f: Fixture,
    seat: AuthenticatedSeat,
    agent: RegisteredAgent,
    lock: SessionLockState,
    catalog: ControlCatalog,
    display: TrialDisplay,
    reviews: Vec<String>,
    /// Session runs one in every login with an agent. These steps get none of it.
    inspection: sophia_runtime::inspection::InspectionService,
}

impl Login {
    /// One turn of the owner. True while a review waits for its answer.
    fn turn(&mut self, stage: &Stage) -> bool {
        self.seat.observe(&self.lock, self.catalog.generation);
        let shown = if self.seat.needs_notice() {
            self.seat.present_on(&mut self.display).unwrap()
        } else {
            None
        };
        let lines = shown
            .as_ref()
            .map(|shown| shown.presented_lines().join("\n"));
        let source = self.inspection.operator_source();
        assert!(source.is_some());
        self.agent
            .turn(&mut self.seat, &self.lock, &self.catalog, shown, source)
            .unwrap();
        let visible = self.seat.needs_notice();
        stage.turn(&mut self.agent, &mut self.seat, visible);
        self.f.tick();
        let waits = self.seat.reviewing_locally();
        if waits && let Some(lines) = lines {
            self.reviews.push(lines);
        }
        waits
    }

    fn until(&mut self, stage: &Stage, what: &str, mut done: impl FnMut(&Self) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(8);
        while !done(self) {
            assert!(Instant::now() < deadline, "{what}");
            self.turn(stage);
        }
    }

    /// The request key, then the owner's answer to the review.
    fn approve(&mut self, stage: &Stage) -> String {
        owner::review::local_request(&mut self.seat);
        let before = self.reviews.len();
        self.until(stage, "review", |login| login.reviews.len() > before);
        assert!(!self.turn(stage) || stage.sent().is_empty());
        owner::review::confirm(&mut self.seat);
        self.reviews.pop().unwrap()
    }
}

pub(super) fn session(restored: bool) {
    let handoff = presenter::handoff();
    assert_eq!(handoff.resumed(), restored);
    let mut f = Fixture::new();
    let wake = sophia_wake::Wake::new().unwrap();
    let bubblewrap = std::path::Path::new("/usr/bin/bwrap");
    let (mut seat, mut agent) =
        RegisteredAgent::connect(handoff, &mut f.coordinator, 2, wake.notifier(), bubblewrap)
            .unwrap();
    owner::review::pin_handoff(&mut seat);
    seat.set_request_key(RequestKey::ScrollLock).unwrap();
    agent.demo = Some(Stage::driver(agent.program.demo().unwrap().recipe));
    let (mut stage, _kept) = Stage::new();
    let mut login = Login {
        f,
        seat,
        agent,
        lock: SessionLockState::new(),
        catalog: restart::catalog(),
        display: TrialDisplay::new(),
        reviews: Vec::new(),
        inspection: inspection_service(),
    };
    for _ in 0..50 {
        assert!(!login.turn(&stage), "nothing starts by itself");
    }
    assert!(!login.seat.needs_notice() && stage.sent().is_empty());
    if !restored {
        let review = login.approve(&stage);
        assert!(
            review.contains("Only an application launched as demo"),
            "{review}"
        );
        login.until(&stage, "enrollment", |login| {
            !login.seat.admission_pending() && !login.seat.needs_notice()
        });
        assert!(stage.sent().is_empty(), "an enrollment is no use");
    }
    let review = login.approve(&stage);
    for part in [
        "Launched as demo",
        "left click at 30,60",
        "Window size 100 x 100",
        "Up to 10000 ms",
    ] {
        assert!(review.contains(part), "{part}: {review}");
    }
    let expected = [
        key(57, true),
        key(57, false),
        key(14, true),
        key(14, false),
        InputEventKind::PointerButton {
            button: 272,
            pressed: true,
        },
        InputEventKind::PointerButton {
            button: 272,
            pressed: false,
        },
    ];
    if restored {
        // The owner takes over while the agent holds Space.
        login.until(&stage, "a press", |_| !stage.sent().is_empty());
        assert_eq!(stage.sent(), expected[..1]);
        stage.turn(&mut login.agent, &mut login.seat, false);
        assert_eq!(stage.sent(), expected[..2]);
        assert!(!login.seat.needs_notice());
        for _ in 0..50 {
            login.turn(&stage);
        }
        assert_eq!(stage.sent(), expected[..2], "nothing after the end");
    } else {
        login.until(&stage, "the steps", |_| stage.sent().len() == 6);
        assert_eq!(stage.sent(), expected);
        assert!(login.seat.needs_notice(), "a second for the last result");
        login.until(&stage, "the end", |login| !login.seat.needs_notice());
        // Its window has gone. The owner is not asked at all.
        stage.windows = Default::default();
        login.turn(&stage);
        owner::review::local_request(&mut login.seat);
        for _ in 0..200 {
            assert!(!login.turn(&stage) && !login.seat.admission_pending());
        }
        assert!(!login.seat.button_pending() && stage.sent().len() == 6);
    }
    assert!(login.agent.supervisor.poll().unwrap().is_none());
    login.seat.finish_session().unwrap();
}
