//! X windows for an agent: which it sees, and what it sends to the focused one.
use super::*;
use crate::live_session::tests::application_lease_routing::bound_lease;
use crate::live_session::wm_update_coordinator_batch;
use sophia_protocol::TransactionId;

const A: u32 = 30;
/// The groups of these tests: ordinary programs share one, another is confined,
/// and the prompt has its own.
const SHARED: u64 = 70;
const CONFINED: u64 = 71;
const PROMPT: u64 = 77;

/// Access is on and the agent has looked. The shared group's window has the focus.
struct Scene<T> {
    login: Login,
    agent: Agent,
    shared: SurfaceId,
    confined: SurfaceId,
    prompt: SurfaceId,
    _windows: T,
}

/// `x11` is whether the config has a prompt that is kept from agents.
fn scene(name: &str, x11: bool) -> Scene<impl Sized> {
    let policy = x_policy("agent-access=\"never\"");
    let (mut login, windows) = with_policy(name, &policy);
    let names = ["focus-demo", "prompt", "shell"];
    let (mut settings, _) = settings(&login._root, WHOLE, &policy, &names).unwrap();
    (settings.quiet, settings.x11) = (QUIET, x11);
    let mut driver = admission(7, 9);
    driver.namespace.profile = NamespaceProfile::ClassicShared;
    let set = |groups: &[u64]| groups.iter().map(|id| NamespaceId::from_raw(*id)).collect();
    let open = if x11 {
        set(&[SHARED, CONFINED])
    } else {
        set(&[])
    };
    let record = login.service.agent_record().unwrap().clone();
    login.access = AgentAccess::new(settings, set(&[PROMPT]), open, driver, record);
    login.person(vec![InputEventKind::DeviceAdded {
        keyboard: true,
        pointer: false,
        touch: false,
        origin: sophia_protocol::DeviceOrigin::Hardware,
    }]);
    let shared = login.shown(201, SHARED, NamespaceProfile::ClassicShared);
    let confined = login.shown(202, CONFINED, NamespaceProfile::Confined);
    let prompt = login.shown(203, PROMPT, NamespaceProfile::Confined);
    login.shown(MENUS, SHARED, NamespaceProfile::ClassicShared);
    // Of a group that nobody told the agent's access about.
    login.shown(204, 78, NamespaceProfile::Confined);
    login.focus(shared);
    login.chord();
    let mut agent = login.connect().unwrap();
    login.rested(&mut agent);
    Scene {
        login,
        agent,
        shared,
        confined,
        prompt,
        _windows: windows,
    }
}

impl Login {
    /// An X window on the screen.
    fn shown(&mut self, index: u32, group: u64, profile: NamespaceProfile) -> SurfaceId {
        let surface = SurfaceId::new(index, 1);
        let mut client = admission(u64::from(index), group);
        client.namespace.profile = profile;
        let desktop = &mut self.desktop;
        let mut layer = add_surface(&mut desktop.layout, surface, client, 0);
        layer.stack_rank = 3 + index;
        let committed = CommittedSurfaceState::from_layer_snapshot(&layer);
        desktop.committed.push(committed);
        desktop.head.layers.push(layer);
        surface
    }

    /// The name of the one X window that has the focus.
    fn focused_x(&mut self, agent: &mut Agent) -> String {
        let lines = self.lines(agent);
        let mut lines = lines.iter().filter(|line| line.contains(" x11 "));
        let line = lines.find(|line| line.ends_with(" focused")).unwrap();
        line[..16].to_owned()
    }

    /// The keys that went into the X server's queue, and those past it.
    fn x_keys(&self) -> [Vec<(SurfaceId, InputEventKind)>; 2] {
        [&self.input.sent, &self.input.released].map(|routes| {
            let routes = routes.take();
            assert!(
                routes
                    .iter()
                    .all(|r| r.origin == AuthorityRoutedInputOrigin::Synthetic)
            );
            let of = |r: &sophia_protocol::AuthorityRoutedInput| {
                (r.request.target_surface, r.request.kind)
            };
            routes.iter().map(of).collect()
        })
    }
}

/// The prompt, a menu and a window of an unknown group are never named, and
/// without a kept prompt in the config no X window is.
#[test]
fn an_agent_sees_the_managed_windows_of_groups_that_are_not_kept() {
    for (name, x11) in [("x-seen", true), ("x-unseen", false)] {
        let Scene {
            mut login,
            mut agent,
            ..
        } = scene(name, x11);
        let lines = login.lines(&mut agent);
        let ends: Vec<_> = lines.iter().map(|line| &line[16..]).collect();
        let x: Vec<_> = ends.iter().filter(|line| line.contains("x11")).collect();
        if x11 {
            assert_eq!(x, [&" x11 100 100 focused", &" x11 100 100"], "{lines:?}");
        } else {
            assert!(x.is_empty(), "{lines:?}");
        }
        assert_eq!(ends.len() - x.len(), 1, "the native window: {lines:?}");
        assert_eq!(login.status().contains("\nx11 not shared, "), !x11);
    }
}

#[test]
fn a_key_goes_to_the_focused_x_window_alone() {
    let Scene {
        mut login,
        mut agent,
        shared,
        confined,
        prompt,
        ..
    } = scene("x-key", true);
    let first = login.focused_x(&mut agent);
    let file = login.input_of(&mut agent, &first).unwrap();
    for pressed in [true, false] {
        login.write(&mut agent, file, A, pressed);
        assert_eq!(login.result(&mut agent, file), 0);
        std::thread::sleep(PACED);
    }
    let through = [(shared, key(A, true)), (shared, key(A, false))];
    assert_eq!(login.x_keys(), [through.to_vec(), vec![]]);
    // The other window has the focus, so the first gets nothing.
    login.focus(confined);
    let second = login.focused_x(&mut agent);
    assert_ne!(first, second);
    login.write(&mut agent, file, A, true);
    assert_ne!(login.result(&mut agent, file), 0);
    std::thread::sleep(PACED);
    let file = login.input_of(&mut agent, &second).unwrap();
    login.write(&mut agent, file, A, true);
    assert_eq!(login.result(&mut agent, file), 0);
    assert_eq!(login.x_keys(), [vec![(confined, key(A, true))], vec![]]);
    // The prompt takes the focus: what is held comes up, and nothing goes in.
    login.focus(prompt);
    login.act(|| panic!("asked nothing"));
    assert_eq!(login.x_keys(), [vec![], vec![(confined, key(A, false))]]);
    assert!(login.status().contains("\npaused\n"));
    agent.pipe.write(file, 0, &press(A, true)).unwrap();
    assert!(matches!(login.answer(&mut agent.pipe), Reply::Error(_)));
    assert_eq!(login.x_keys(), [vec![], vec![]]);
}

/// Nothing stays down, whatever ends the hold and however full the queue is.
#[test]
fn a_full_queue_refuses_the_press_and_never_keeps_a_key_down() {
    type End = fn(&mut Login);
    let ends: [(&str, End); 5] = [
        ("x-person", |login| {
            login.person(vec![key(A + 1, true)]);
        }),
        ("x-lock", |login| login.turn_with(Some("lock"))),
        ("x-logout", |login| login.turn_with(Some("logout"))),
        ("x-chord", |login| login.chord()),
        ("x-focus", |login| {
            let other = login.desktop.target.surface;
            login.focus(other);
        }),
    ];
    for (name, end) in ends {
        let Scene {
            mut login,
            mut agent,
            shared,
            ..
        } = scene(name, true);
        let window = login.focused_x(&mut agent);
        let file = login.input_of(&mut agent, &window).unwrap();
        login.input.full.set(true);
        login.write(&mut agent, file, A, true);
        for _ in 0..40 {
            login.turn();
        }
        assert_eq!(login.x_keys(), [vec![], vec![]], "{name}: the press waits");
        login.input.full.set(false);
        assert_eq!(login.result(&mut agent, file), 0, "{name}");
        assert_eq!(login.x_keys(), [vec![(shared, key(A, true))], vec![]]);
        login.input.full.set(true);
        end(&mut login);
        let up = vec![(shared, key(A, false))];
        assert_eq!(login.x_keys(), [vec![], up], "{name}");
        login.turn();
        assert_eq!(login.x_keys(), [vec![], vec![]], "{name}: only once");
    }
}

/// The agent's own release does not wait for room either.
#[test]
fn a_full_queue_does_not_hold_the_agents_release_back() {
    let Scene {
        mut login,
        mut agent,
        shared,
        ..
    } = scene("x-release", true);
    let window = login.focused_x(&mut agent);
    let file = login.input_of(&mut agent, &window).unwrap();
    login.write(&mut agent, file, A, true);
    assert_eq!(login.result(&mut agent, file), 0);
    std::thread::sleep(PACED);
    login.input.full.set(true);
    login.write(&mut agent, file, A, false);
    assert_eq!(login.result(&mut agent, file), 0);
    let [down, up] = [true, false].map(|pressed| vec![(shared, key(A, pressed))]);
    assert_eq!(login.x_keys(), [down, up]);
}

/// Motion, press and release of the left button at (12, 34) in the window.
fn click() -> [[u8; 16]; 3] {
    [(3, 0, false), (2, LEFT, true), (2, LEFT, false)].map(|(kind, code, pressed)| {
        let mut record = press(code, pressed);
        record[2] = kind;
        record[8..12].copy_from_slice(&12_i32.to_le_bytes());
        record[12..].copy_from_slice(&34_i32.to_le_bytes());
        record
    })
}

const LEFT: u32 = 272;
const DOWN: InputEventKind = InputEventKind::PointerButton {
    button: LEFT,
    pressed: true,
};
const UP: InputEventKind = InputEventKind::PointerButton {
    button: LEFT,
    pressed: false,
};

impl Login {
    /// This X window lies above all others, 40 from the left.
    fn on_top(&mut self, surface: SurfaceId) {
        let layers = &mut self.desktop.head.layers;
        let layer = layers.iter_mut().find(|l| l.surface == surface).unwrap();
        (layer.stack_rank, layer.geometry.x) = (2000, 40);
    }

    fn event(&mut self, agent: &mut Agent, file: Fid, record: &[u8]) -> u8 {
        agent.pipe.write(file, 0, record).unwrap();
        assert!(matches!(self.answer(&mut agent.pipe), Reply::Write(16)));
        let result = self.result(agent, file);
        std::thread::sleep(PACED);
        result
    }
}

/// The X server hears the place in the window and on the screen. Under another
/// window there is no click.
#[test]
fn a_click_goes_to_its_place_in_the_shown_x_window() {
    let Scene {
        mut login,
        mut agent,
        shared,
        confined,
        ..
    } = scene("x-click", true);
    login.on_top(shared);
    let window = login.focused_x(&mut agent);
    let file = login.input_of(&mut agent, &window).unwrap();
    for record in click() {
        assert_eq!(login.event(&mut agent, file, &record), 0);
    }
    let sent = login.input.sent.take();
    let kinds: Vec<_> = sent.iter().map(|route| route.request.kind).collect();
    assert_eq!(kinds, [InputEventKind::PointerMotion, DOWN, UP]);
    let here = |route: &AuthorityRoutedInput| {
        let request = &route.request;
        request.target_surface == shared
            && request.local_position == Point { x: 12.0, y: 34.0 }
            && request.global_position == Point { x: 52.0, y: 34.0 }
    };
    assert!(sent.iter().all(here), "{sent:?}");
    // The other window covers it, and the focus stays.
    login.on_top(confined);
    let layers = &mut login.desktop.head.layers;
    let below = layers.iter_mut().find(|l| l.surface == shared).unwrap();
    below.stack_rank = 1;
    for record in &click()[..2] {
        assert_ne!(login.event(&mut agent, file, record), 0);
    }
    assert_eq!(login.x_keys(), [vec![], vec![]]);
}

#[test]
fn a_button_comes_up_past_a_full_queue_where_it_went_down() {
    let Scene {
        mut login,
        mut agent,
        shared,
        ..
    } = scene("x-button", true);
    login.on_top(shared);
    let window = login.focused_x(&mut agent);
    let file = login.input_of(&mut agent, &window).unwrap();
    assert_eq!(login.event(&mut agent, file, &click()[1]), 0);
    login.input.full.set(true);
    login.turn_with(Some("lock"));
    let released = login.input.released.borrow();
    assert_eq!(released.len(), 1);
    let request = &released[0].request;
    assert_eq!((request.target_surface, request.kind), (shared, UP));
    assert_eq!(request.local_position, Point { x: 12.0, y: 34.0 });
    assert_eq!(request.global_position, Point { x: 52.0, y: 34.0 });
}

/// While a client has the person's pointer, a click waits and ends unsent. A
/// key goes on, so that Escape can close the menu.
#[test]
fn a_click_waits_while_a_client_has_the_pointer_and_a_key_does_not() {
    let Scene {
        mut login,
        mut agent,
        shared,
        ..
    } = scene("x-lease", true);
    login.on_top(shared);
    let window = login.focused_x(&mut agent);
    let file = login.input_of(&mut agent, &window).unwrap();
    let routes = &login.desktop.layout.client_routes;
    let client = routes.admission_for_surface(shared).unwrap();
    bound_lease(&mut login.leases, shared, client);
    for record in &click()[..2] {
        assert_ne!(login.event(&mut agent, file, record), 0);
    }
    assert_eq!(login.event(&mut agent, file, &press(A, true)), 0);
    assert_eq!(login.x_keys(), [vec![(shared, key(A, true))], vec![]]);
}

/// One that has gone gives its name to none.
#[test]
fn an_x_window_is_closed_by_name_and_the_name_is_not_used_again() {
    let Scene {
        mut login,
        mut agent,
        shared,
        ..
    } = scene("x-gone", true);
    let window = login.focused_x(&mut agent);
    let act = login.open(&mut agent, &[b"act"], 2).unwrap();
    let close = format!("close {window}");
    let (told, handed) = login.ask(&mut agent, act, &close, Handed::Done);
    let asked = Some(format!("close {shared:?}"));
    assert_eq!((told.as_str(), handed), ("done\n", asked));
    let mut gone = wm_update_coordinator_batch(TransactionId::from_raw(8));
    gone.removed_surfaces.push(shared);
    login.desktop.layout.client_routes.observe(&gone).unwrap();
    login.shown(205, SHARED, NamespaceProfile::ClassicShared);
    login.turn();
    assert!(login.input_of(&mut agent, &window).is_none());
    let lines = login.lines(&mut agent);
    let x = lines.iter().filter(|line| line.contains(" x11 ")).count();
    assert_eq!(x, 2, "the other one and the new one: {lines:?}");
    assert!(
        !lines.iter().any(|line| line.starts_with(&window)),
        "{lines:?}"
    );
}

/// Two X windows side by side, both shown whole.
#[test]
fn a_click_needs_the_focus_and_a_drag_that_loses_it_ends() {
    let Scene {
        mut login,
        mut agent,
        shared,
        confined,
        ..
    } = scene("x-beside", true);
    for (surface, x) in [(shared, 200), (confined, 300)] {
        login.on_top(surface);
        let layers = &mut login.desktop.head.layers;
        let layer = layers.iter_mut().find(|l| l.surface == surface).unwrap();
        layer.geometry.x = x;
    }
    let first = login.focused_x(&mut agent);
    login.focus(confined);
    let second = login.focused_x(&mut agent);
    let [first, second] = [first, second].map(|w| login.input_of(&mut agent, &w).unwrap());
    let motion = InputEventKind::PointerMotion;
    for (surface, file, other, beside) in [
        (shared, first, confined, second),
        (confined, second, shared, first),
    ] {
        login.focus(surface);
        for record in &click()[..2] {
            assert_ne!(login.event(&mut agent, beside, record), 0);
        }
        assert_eq!(login.x_keys(), [vec![], vec![]]);
        for record in click() {
            assert_eq!(login.event(&mut agent, file, &record), 0);
        }
        let through = [motion, DOWN, UP].map(|kind| (surface, kind));
        assert_eq!(login.x_keys(), [through.to_vec(), vec![]]);
        // The button is down when the focus goes.
        assert_eq!(login.event(&mut agent, file, &click()[1]), 0);
        login.focus(other);
        let [down, up] = [DOWN, UP].map(|kind| vec![(surface, kind)]);
        assert_eq!(login.x_keys(), [down, up]);
        assert_ne!(login.event(&mut agent, file, &click()[0]), 0);
        login.turn();
        assert_eq!(login.x_keys(), [vec![], vec![]]);
    }
}
