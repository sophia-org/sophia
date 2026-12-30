//! An agent's access from the person's chord to its end: a real connection to
//! the real socket, and the seat's input path.
use super::*;
use crate::live_session::SessionApplicationSpec;
use crate::live_session::agent_access::x_windows::XWindows;
use crate::live_session::agent_access::{AgentAccess, AgentSettings};
use sophia_config::namespace_policy::{
    NamespacePolicyConfig, NamespaceRecipeConfig, NamespaceRecipeProfile,
};
use sophia_protocol::{InputEventPacket, NamespaceProfile};
use sophia_runtime::ControlService;
use std::collections::BTreeMap;
use std::os::fd::AsFd;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

#[path = "agent_pause.rs"]
mod pause;
#[path = "agent_reach.rs"]
mod reach;

const SUPER: u32 = 125;
const F12: u32 = 88;
const SECRET: u32 = 57;
const KEYBOARD: u64 = 100;

struct Root(PathBuf);

impl Root {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("sag-{name}-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o700)).unwrap();
        Self(root)
    }
}

impl Drop for Root {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// As a login resolves `entry`, beside these bindings and recipes.
fn resolve(
    root: &Root,
    entry: &str,
    shortcuts: &str,
    recipes: &[(&str, &str, NamespaceRecipeProfile)],
) -> Result<AgentSettings, String> {
    resolved(root, entry, shortcuts, recipes).map(|(settings, _)| settings)
}

type Applications = BTreeMap<String, SessionApplicationSpec>;

fn resolved(
    root: &Root,
    entry: &str,
    shortcuts: &str,
    recipes: &[(&str, &str, NamespaceRecipeProfile)],
) -> Result<(AgentSettings, Applications), String> {
    let path = root.0.join("desktop.kdl");
    let text =
        format!("schema 1\nsession {{ {entry}; }}\nshortcut {{ profile test; {shortcuts} }}\n");
    std::fs::write(&path, text).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    let generation = sophia_config::ConfigGeneration::from_raw(1);
    let loaded = sophia_config::load_prepared_desktop_profile(Some(&path), generation).unwrap();
    let entry = loaded.candidates.session.agent_access.unwrap()?;
    let mut policy = NamespacePolicyConfig::default();
    let mut applications = BTreeMap::new();
    for (application, recipe, profile) in recipes {
        let config = NamespaceRecipeConfig {
            name: (*recipe).into(),
            profile: *profile,
            source: None,
            request: Vec::new(),
            publish: Vec::new(),
            developer_launch: *recipe == "developer",
            capture_outputs: Vec::new(),
            services: vec![],
        };
        policy.recipes.insert((*recipe).into(), config);
        let identity = format!("registered:{application}");
        policy.applications.insert(identity, (*recipe).into());
        let spec = SessionApplicationSpec {
            id: (*application).into(),
            executable: "/usr/bin/true".into(),
            arguments: Vec::new(),
            placement_classification: None,
        };
        applications.insert((*application).to_owned(), spec);
    }
    let shortcuts = &loaded.candidates.shortcut;
    AgentSettings::resolve(&entry, shortcuts, &applications, &policy)
        .map(|settings| (settings, applications))
}

const ENTRY: &str = "agent-access chord=\"Super+F12\" { application \"focus-demo\"; }";
const DEMO: (&str, &str, NamespaceRecipeProfile) =
    ("focus-demo", "demo", NamespaceRecipeProfile::Native);

/// X windows from this number on are not the window manager's.
const MENUS: u32 = 900;

struct Login {
    // Before its directory.
    service: ControlService,
    access: AgentAccess,
    applications: Applications,
    windows: NativeWindows,
    desktop: Desktop,
    viewports: Vec<(OutputId, Rect)>,
    leases: ApplicationRouteLeaseState,
    input: Input,
    _root: Root,
}

/// A key event as the agent writes it.
fn press(code: u32, pressed: bool) -> [u8; 16] {
    let mut record = [0; 16];
    (record[0], record[2], record[3]) = (16, 1, pressed.into());
    record[4..8].copy_from_slice(&code.to_le_bytes());
    record
}

struct Agent {
    pipe: Pipeline,
    root: Fid,
}

/// The listed application's window has the focus. One that is not listed is
/// open beside it, in the same namespace.
fn login(name: &str, lasts: Duration) -> (Login, impl Sized) {
    let root = Root::new(name);
    let service = ControlService::bind_files_for_agent(&root.0).unwrap();
    let (mut settings, applications) = resolved(&root, ENTRY, "", &[DEMO]).unwrap();
    (settings.lasts, settings.quiet) = (lasts, QUIET);
    let mut driver = admission(7, 9);
    driver.namespace.profile = NamespaceProfile::ClassicShared;
    let desktop = Desktop::new(4);
    let (target, other) = (desktop.target, desktop.other);
    let (windows, kept) = opened(&[
        ("demo", target.application, target.surface),
        ("other", other.application, other.surface),
    ]);
    let input = Input::default();
    input.accepts.set(true);
    let mut login = Login {
        access: AgentAccess::new(
            settings,
            Default::default(),
            Default::default(),
            driver,
            service.agent_record().unwrap().clone(),
        ),
        service,
        applications,
        windows,
        viewports: vec![(desktop.head.output, SCREEN)],
        desktop,
        leases: ApplicationRouteLeaseState::default(),
        input,
        _root: root,
    };
    let keyboard = InputEventKind::DeviceAdded {
        keyboard: true,
        pointer: false,
        touch: false,
        origin: sophia_protocol::DeviceOrigin::Hardware,
    };
    login.person(vec![keyboard]);
    (login, kept)
}

impl Login {
    /// Input of the person, and how much of it goes on to the desktop.
    fn person(&mut self, kinds: Vec<InputEventKind>) -> usize {
        self.person_while(false, kinds)
    }

    fn person_while(&mut self, refused: bool, kinds: Vec<InputEventKind>) -> usize {
        let event = |kind| InputEventPacket {
            serial: 1,
            seat: SEAT,
            device: DeviceId::from_raw(KEYBOARD),
            time_msec: 1,
            kind,
            global_position: None,
            target_surface: None,
            local_position: None,
        };
        let mut events = kinds.into_iter().map(event).collect();
        self.access.physical(&mut events, refused, &self.input);
        events.len()
    }

    fn chord(&mut self) {
        let keys = vec![
            key(SUPER, true),
            key(F12, true),
            key(F12, false),
            key(SUPER, false),
        ];
        assert_eq!(self.person(keys), 2);
    }

    fn turn_with(&mut self, ends: Option<&str>) {
        let desktop = DemoDesktop {
            routes: &self.desktop.layout.client_routes,
            focused: &self.desktop.focus,
            committed: &self.desktop.committed,
            heads: std::slice::from_ref(&self.desktop.head),
            viewports: &self.viewports,
            leases: &self.leases,
        };
        let x_windows = XWindows {
            routes: &self.desktop.layout.client_routes,
            managed: &|surface| surface.index() < MENUS,
        };
        let service = Some(&self.service);
        self.access.turn(
            service,
            ends,
            &self.applications,
            &self.windows,
            &x_windows,
            Some(&desktop),
            &self.input,
        );
    }

    fn turn(&mut self) {
        self.turn_with(None);
        std::thread::sleep(Duration::from_millis(1));
    }

    fn status(&self) -> String {
        self.service.agent_record().unwrap().status_text()
    }

    fn log(&self) -> String {
        self.service.agent_record().unwrap().log_text()
    }

    fn until(&mut self, what: &str) {
        let deadline = Instant::now() + LIMIT;
        while !self.log().contains(what) {
            assert!(Instant::now() < deadline, "no {what:?} in {}", self.log());
            self.turn();
        }
    }

    /// None if the socket hangs up before it speaks.
    fn connect(&mut self) -> Option<Agent> {
        let socket = self.service.agent_socket().unwrap().to_path_buf();
        let start = std::thread::spawn(move || {
            Pipeline::connect(&socket, PipelineLimits::default(), LIMIT)
        });
        while !start.is_finished() {
            self.turn();
        }
        let mut pipe = start.join().unwrap().ok()?;
        let (_, root) = pipe.attach(b"", b"").unwrap();
        assert!(matches!(self.answer(&mut pipe), Reply::Attach(_)));
        Some(Agent { pipe, root })
    }

    fn try_answer(&mut self, pipe: &mut Pipeline) -> Option<Reply> {
        let deadline = Instant::now() + LIMIT;
        loop {
            self.turn();
            pipe.poll().ok()?;
            if let Some((_, reply)) = pipe.take_reply() {
                return Some(reply);
            }
            assert!(Instant::now() < deadline, "no answer: {}", self.log());
        }
    }

    fn answer(&mut self, pipe: &mut Pipeline) -> Reply {
        self.try_answer(pipe).expect("the agent is connected")
    }

    fn open(&mut self, agent: &mut Agent, path: &[&[u8]], flags: u32) -> Option<Fid> {
        let (_, file) = agent.pipe.walk(agent.root, path).unwrap();
        match self.answer(&mut agent.pipe) {
            Reply::Walk(qids) if qids.len() == path.len() => {}
            _ => return None,
        }
        agent.pipe.lopen(file, flags).unwrap();
        matches!(self.answer(&mut agent.pipe), Reply::Lopen { .. }).then_some(file)
    }

    fn input_of(&mut self, agent: &mut Agent, window: &str) -> Option<Fid> {
        self.open(agent, &[b"inject", window.as_bytes(), b"input"], 2)
    }

    /// The names of the windows that the agent sees.
    fn windows(&mut self, agent: &mut Agent) -> Vec<String> {
        let file = self.open(agent, &[b"windows"], 0).unwrap();
        agent.pipe.read(file, 0, 4096).unwrap();
        let Reply::Read(text) = self.answer(&mut agent.pipe) else {
            panic!("no windows")
        };
        let text = String::from_utf8(text).unwrap();
        let named = |line: &str| {
            assert_eq!(&line[16..], " focus-demo 100 100");
            line[..16].to_owned()
        };
        text.lines().map(named).collect()
    }

    /// The person has paused, and the agent has looked anew.
    fn rested(&mut self, agent: &mut Agent) {
        std::thread::sleep(QUIET_AND_MORE);
        self.turn();
        let file = self.open(agent, &[b"windows"], 0).unwrap();
        agent.pipe.read(file, 0, 4096).unwrap();
        assert!(matches!(self.answer(&mut agent.pipe), Reply::Read(_)));
    }

    fn write(&mut self, agent: &mut Agent, file: Fid, code: u32, pressed: bool) {
        agent.pipe.write(file, 0, &press(code, pressed)).unwrap();
        assert!(matches!(self.answer(&mut agent.pipe), Reply::Write(16)));
    }

    /// The cause of the result, 0 for applied.
    fn result(&mut self, agent: &mut Agent, file: Fid) -> u8 {
        agent.pipe.read(file, 0, 16).unwrap();
        let Reply::Read(bytes) = self.answer(&mut agent.pipe) else {
            panic!("no result")
        };
        bytes[12]
    }

    fn sent(&self) -> Vec<InputEventKind> {
        let sent = self.input.sent.take();
        assert!(sent.iter().all(|route| {
            route.origin == AuthorityRoutedInputOrigin::Synthetic
                && route.request.target_surface == self.desktop.target.surface
        }));
        sent.iter().map(|route| route.request.kind).collect()
    }

    fn holding(&mut self) -> (Agent, Fid) {
        self.chord();
        let mut agent = self.connect().unwrap();
        self.rested(&mut agent);
        let [window] = &self.windows(&mut agent)[..] else {
            panic!("one window")
        };
        let file = self.input_of(&mut agent, window).unwrap();
        self.write(&mut agent, file, SECRET, true);
        assert_eq!(self.result(&mut agent, file), 0);
        assert_eq!(self.sent(), [key(SECRET, true)]);
        (agent, file)
    }
}

const LONG: Duration = Duration::from_secs(600);
/// Shorter than any config allows, for the tests' sake.
const QUIET: Duration = Duration::from_millis(300);
const QUIET_AND_MORE: Duration = Duration::from_millis(350);
/// Longer than an event, an action or a picture may wait.
const LATE: Duration = Duration::from_millis(2100);

#[test]
fn an_entry_that_cannot_work_says_why() {
    use NamespaceRecipeProfile::{Native, Observer};
    let root = Root::new("resolve");
    let bind = |chord| format!("bind {chord:?} \"session:logout\";");
    let other = ("other", "demo", Native);
    for (shortcuts, recipes, reason) in [
        (String::new(), vec![], "is not registered"),
        (
            String::new(),
            vec![("focus-demo", "x", Observer)],
            "has no native recipe",
        ),
        (
            String::new(),
            vec![DEMO, other],
            "also starts what is not listed",
        ),
        (
            String::new(),
            vec![("focus-demo", "developer", Native)],
            "also starts",
        ),
        (bind("Super+F12"), vec![DEMO], "is bound already"),
        (bind("Super"), vec![DEMO], "bound alone"),
    ] {
        let told = resolve(&root, ENTRY, &shortcuts, &recipes).unwrap_err();
        assert!(told.contains(reason), "{told}");
    }
    let shortcuts = bind("Super+F11");
    let settings = resolve(&root, ENTRY, &shortcuts, &[DEMO]).unwrap();
    assert_eq!(settings.lasts, Duration::from_secs(15 * 60));
}

#[test]
fn every_way_to_end_lets_go_first_and_is_final() {
    type End = fn(&mut Login);
    let ends: [(&str, End); 7] = [
        ("chord", Login::chord),
        ("pause", |login| {
            assert_eq!(login.person(vec![key(119, true)]), 0)
        }),
        ("lock", |login| login.turn_with(Some("lock"))),
        ("logout", |login| login.turn_with(Some("logout"))),
        ("seat", |login| {
            login.access.interrupt();
            login.turn();
        }),
        ("time", |login| {
            std::thread::sleep(Duration::from_secs(3));
            login.turn();
        }),
        ("disconnected", |_| ()),
    ];
    for (reason, end) in ends {
        let lasts = if reason == "time" {
            Duration::from_secs(3)
        } else {
            LONG
        };
        let (mut login, _kept) = login(reason, lasts);
        assert!(
            login
                .status()
                .starts_with("state off\napps focus-demo\nclient none\n")
        );
        let (agent, file) = login.holding();
        let status = login.status();
        assert!(status.starts_with("state on\nsince 2"), "{status}");
        assert!(
            status.contains(&format!("\nclient {} /", std::process::id())),
            "{status}"
        );
        end(&mut login);
        if reason == "disconnected" {
            drop(agent);
            login.until("Z disconnected\n");
            assert_eq!(login.sent(), [key(SECRET, false)]);
            assert!(login.status().starts_with("state on\n"), "another may come");
            assert!(login.status().contains("\nclient none\n"));
            assert!(login.connect().is_some());
            continue;
        }
        let mut agent = agent;
        assert_eq!(login.sent(), [key(SECRET, false)], "{reason}");
        let status = login.status();
        assert!(status.starts_with("state off\nended 2"), "{status}");
        assert!(status.contains(&format!("Z {reason}\napps ")), "{status}");
        assert!(status.contains("\nclient none\n"), "{status}");
        // The connection is dead, and time alone brings nothing back.
        let written = agent.pipe.write(file, 0, &[0; 16]).is_ok();
        assert!(
            !written || login.try_answer(&mut agent.pipe).is_none(),
            "{reason}"
        );
        for _ in 0..30 {
            login.turn();
        }
        assert!(!login.access.is_on() && login.sent().is_empty(), "{reason}");
        assert!(login.connect().is_none(), "{reason}");
        login.until("reason=off-or-taken");
        let log = login.log();
        let inputs: Vec<_> = log
            .lines()
            .filter(|line| line.contains(" input "))
            .collect();
        let [input] = inputs[..] else { panic!("{log}") };
        assert!(input.ends_with(" kind=key applied"), "{input}");
        assert_eq!(input.split(' ').count(), 5, "{input}");
    }
}

#[test]
fn a_second_agent_is_refused_and_nobody_gets_in_while_it_is_off() {
    let (mut login, _kept) = login("second", LONG);
    assert!(login.connect().is_none());
    let (first, _) = login.holding();
    assert!(login.connect().is_none());
    assert!(login.access.is_on());
    drop(first);
    login.until("Z disconnected\n");
    assert!(login.connect().is_some());
}

#[test]
fn the_chord_starts_nothing_once_a_logout_was_requested() {
    let (mut login, _kept) = login("leaving", LIMIT);
    let chord = || {
        vec![
            key(SUPER, true),
            key(F12, true),
            key(F12, false),
            key(SUPER, false),
        ]
    };
    let (before, off) = (login.log(), login.status());
    assert_eq!(
        login.person_while(true, chord()),
        4,
        "it goes to the desktop"
    );
    assert_eq!((login.log(), login.status()), (before, off.clone()));
    login.chord();
    login.turn();
    assert_ne!(login.status(), off);
}

#[test]
fn only_the_listed_applications_windows_exist_and_a_reopened_one_is_another() {
    let (mut login, _kept) = login("scope", LONG);
    login.chord();
    let mut agent = login.connect().unwrap();
    let names = login.windows(&mut agent);
    let [old] = &names[..] else {
        panic!("{names:?}")
    };
    let file = login.input_of(&mut agent, old).unwrap();
    let number = u64::from_str_radix(old, 16).unwrap();
    for other in (1..number + 16).filter(|n| *n != number) {
        let path = format!("{other:016x}");
        assert!(login.input_of(&mut agent, &path).is_none(), "{path}");
    }
    let target = login.desktop.target;
    let demo = ("demo", target.application, target.surface);
    login.windows = NativeWindows::default();
    assert!(login.windows(&mut agent).is_empty());
    let (windows, _again) = opened(&[demo]);
    login.windows = windows;
    let names = login.windows(&mut agent);
    assert!(names.len() == 1 && names[0] != *old);
    agent.pipe.write(file, 0, &[0; 16]).unwrap();
    assert!(matches!(login.answer(&mut agent.pipe), Reply::Error(_)));
    assert!(login.input_of(&mut agent, old).is_none());
    assert!(login.input_of(&mut agent, &names[0]).is_some());
}

#[test]
fn the_persons_input_lets_go_and_holds_presses_back_but_ends_nothing() {
    let (mut login, _kept) = login("person", LONG);
    let (mut agent, file) = login.holding();
    assert_eq!(
        login.person(vec![InputEventKind::PointerMotion, key(30, true)]),
        2
    );
    assert_eq!(login.sent(), [key(SECRET, false)]);
    login.person(vec![key(30, false)]);
    login.rested(&mut agent);
    // The window says that the person holds a key there.
    login.input.accepts.set(false);
    login.write(&mut agent, file, SECRET, true);
    for _ in 0..50 {
        login.turn();
    }
    assert!(login.sent().is_empty());
    login.input.accepts.set(true);
    assert_eq!(login.result(&mut agent, file), 0);
    assert_eq!(login.sent(), [key(SECRET, true)]);
    assert!(login.access.is_on());
}

#[test]
fn an_application_starts_only_if_listed_and_while_the_person_rests() {
    let (mut login, _kept) = login("launch", LONG);
    login.chord();
    let mut agent = login.connect().unwrap();
    let file = login.open(&mut agent, &[b"launch"], 2).unwrap();
    let ask = |login: &mut Login, agent: &mut Agent, name: &str, starts: Result<(), String>| {
        agent.pipe.write(file, 0, name.as_bytes()).unwrap();
        assert!(matches!(login.answer(&mut agent.pipe), Reply::Write(_)));
        let mut started = Vec::new();
        login.access.launch(|name| {
            started.push(name.to_owned());
            starts
        });
        agent.pipe.read(file, 0, 64).unwrap();
        let Reply::Read(text) = login.answer(&mut agent.pipe) else {
            panic!("no answer")
        };
        (String::from_utf8(text).unwrap(), started)
    };
    let none = Vec::<String>::new;
    assert_eq!(
        ask(&mut login, &mut agent, "focus-demo", Ok(())),
        ("busy\n".into(), none())
    );
    login.rested(&mut agent);
    assert_eq!(
        ask(&mut login, &mut agent, "other", Ok(())),
        ("not-listed\n".into(), none())
    );
    std::thread::sleep(Duration::from_secs(1));
    let demo = || vec!["focus-demo".to_owned()];
    assert_eq!(
        ask(&mut login, &mut agent, "focus-demo", Ok(())),
        ("started\n".into(), demo())
    );
    let failed = ask(&mut login, &mut agent, "focus-demo", Err("gone".into()));
    assert_eq!(failed, ("failed\n".into(), demo()));
    let log = login.log();
    for line in [
        "launch refused reason=not-listed\n",
        "launch started app=focus-demo\n",
        "launch failed app=focus-demo error=gone\n",
    ] {
        assert_eq!(log.matches(line).count(), 1, "{line}");
    }
}

/// Session starts launches earlier in a pass than it ends access, so each end
/// has to count at once. Lock and logout are checked where Session calls this.
#[test]
fn nothing_starts_once_access_is_about_to_end() {
    let lasts = Duration::from_secs(4);
    let ends = ["none", "seat", "pause", "time", "disconnected"];
    std::thread::scope(|scope| {
        for reason in ends {
            scope.spawn(move || {
                let time = if reason == "time" { lasts } else { LONG };
                let name = format!("late-{reason}");
                let (mut login, _kept) = login(&name, time);
                login.chord();
                let begun = Instant::now();
                let mut agent = login.connect().unwrap();
                let file = login.open(&mut agent, &[b"launch"], 2).unwrap();
                login.rested(&mut agent);
                agent.pipe.write(file, 0, b"focus-demo").unwrap();
                assert!(matches!(login.answer(&mut agent.pipe), Reply::Write(_)));
                // No turn from here on: only the launch looks at the end.
                match reason {
                    "seat" => login.access.interrupt(),
                    "pause" => assert_eq!(login.person(vec![key(119, true)]), 0),
                    // The grant itself ends with the time, without a turn.
                    "time" => std::thread::sleep(
                        (lasts + Duration::from_millis(50)).saturating_sub(begun.elapsed()),
                    ),
                    "disconnected" => {
                        // A parallel test can fork with a copy of the descriptor before exec.
                        let copy = agent.pipe.as_fd().try_clone_to_owned().unwrap();
                        let copy = std::os::unix::net::UnixStream::from(copy);
                        copy.shutdown(std::net::Shutdown::Both).unwrap();
                    }
                    _ => {}
                }
                let mut started = 0;
                login.access.launch(|_| {
                    started += 1;
                    Ok(())
                });
                assert_eq!(started, u32::from(reason == "none"), "{reason}");
            });
        }
    });
}

/// A reload can put another program behind a listed name. Its windows have the
/// listed recipe, also when the person starts it.
#[test]
fn a_listed_program_that_a_reload_changes_ends_access_until_the_next_login() {
    for on in [true, false] {
        let (mut login, _kept) = login(if on { "changed-on" } else { "changed-off" }, LONG);
        let held = on.then(|| login.holding());
        let as_before = login.applications.clone();
        let program = login.applications.get_mut("focus-demo").unwrap();
        program.arguments.push("--other".into());
        login.turn();
        if held.is_some() {
            assert_eq!(login.sent(), [key(SECRET, false)]);
            assert!(login.status().contains("Z changed\n"));
        }
        // Taking it back does not help, nor does the chord.
        login.applications = as_before;
        login.turn();
        login.chord();
        assert!(!login.access.is_on());
        let status = login.status();
        assert!(status.starts_with("state off\n"), "{status}");
        let barred = "\nbarred until the next login, focus-demo has changed\n";
        assert!(status.contains(barred), "{status}");
        // The window of whoever started it is open all the time, and shared with nobody.
        assert!(login.connect().is_none());
        assert_eq!(
            login.log().matches(" opened window=").count(),
            usize::from(on)
        );
    }
}

#[test]
fn refusals_take_one_line_a_second_and_the_others_are_counted() {
    let (mut login, _kept) = login("flood", LONG);
    for _ in 0..20 {
        assert!(login.connect().is_none());
    }
    login.until("reason=off-or-taken");
    login.until(" refused more=");
    login.chord();
    let mut agent = login.connect().unwrap();
    let window = login.windows(&mut agent).remove(0);
    let file = login.input_of(&mut agent, &window).unwrap();
    let begun = Instant::now();
    for _ in 0..600 {
        agent.pipe.write(file, 0, &[0; 16]).unwrap();
        assert!(matches!(login.answer(&mut agent.pipe), Reply::Error(_)));
    }
    let seconds = begun.elapsed().as_secs() as usize;
    login.chord();
    let log = login.log();
    assert!(log.starts_with("older 0\n") && log.contains(" on minutes="));
    let lines = log.matches(" refused").count();
    assert!(lines <= 6 + 2 * seconds, "{lines} in {seconds} s: {log}");
    let number = |line: &str| {
        line.split(['=', ' '])
            .filter_map(|n| n.parse::<usize>().ok())
            .sum::<usize>()
    };
    let more: usize = log
        .lines()
        .filter(|l| l.contains(" refused more="))
        .map(number)
        .sum();
    let told = log
        .lines()
        .filter(|l| l.contains(" refused ") && !l.contains("more="))
        .count();
    assert_eq!(more + told, 620, "{log}");
}

#[test]
fn a_motion_waits_while_the_person_holds_something_unless_the_agent_does() {
    let (mut login, _kept) = login("motion", LONG);
    let (mut agent, file) = login.holding();
    let motion = |login: &mut Login, agent: &mut Agent| {
        let mut record = [0; 16];
        (record[0], record[2], record[8], record[12]) = (16, 3, 5, 6);
        agent.pipe.write(file, 0, &record).unwrap();
        assert!(matches!(login.answer(&mut agent.pipe), Reply::Write(16)));
        for _ in 0..50 {
            login.turn();
        }
        login.sent()
    };
    // What is down is the agent's own.
    login.input.accepts.set(false);
    assert_eq!(
        motion(&mut login, &mut agent),
        [InputEventKind::PointerMotion]
    );
    assert_eq!(login.result(&mut agent, file), 0);
    // Now it is the person's, in another window.
    login.person(vec![InputEventKind::PointerMotion]);
    assert_eq!(login.sent(), [key(SECRET, false)]);
    login.rested(&mut agent);
    assert!(motion(&mut login, &mut agent).is_empty());
    login.input.accepts.set(true);
    assert_eq!(login.result(&mut agent, file), 0);
    assert_eq!(login.sent(), [InputEventKind::PointerMotion]);
}

#[test]
fn a_release_that_comes_to_nothing_and_a_lost_focus_leave_no_key_down() {
    let (mut login, _kept) = login("expired", LONG);
    let (mut agent, file) = login.holding();
    // The window is shown nowhere, so that the release waits until it expires.
    let shown = std::mem::take(&mut login.viewports);
    login.write(&mut agent, file, SECRET, false);
    assert_eq!(login.result(&mut agent, file), 6);
    login.turn();
    assert_eq!(login.sent(), [key(SECRET, false)]);
    login.viewports = shown;
    login.write(&mut agent, file, SECRET, true);
    assert_eq!(login.result(&mut agent, file), 0);
    assert_eq!(login.sent(), [key(SECRET, true)]);
    login.desktop.focus = Default::default();
    login.turn();
    assert_eq!(login.sent(), [key(SECRET, false)]);
    assert!(login.access.is_on());
}

/// As an application that closes on Escape: its key is still down then.
#[test]
fn a_window_that_closes_with_a_key_down_does_not_hold_the_next_press_back() {
    let (mut login, _kept) = login("closes", LONG);
    let (mut agent, _) = login.holding();
    let target = login.desktop.target;
    login.windows = NativeWindows::default();
    assert!(login.windows(&mut agent).is_empty());
    let (windows, _again) = opened(&[("demo", target.application, target.surface)]);
    login.windows = windows;
    let window = login.windows(&mut agent).remove(0);
    let file = login.input_of(&mut agent, &window).unwrap();
    login.write(&mut agent, file, SECRET, true);
    assert_eq!(login.result(&mut agent, file), 0);
    assert_eq!(login.sent(), [key(SECRET, true)]);
}
