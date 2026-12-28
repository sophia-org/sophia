//! An agent with the whole desktop: what comes with it, and what is kept from it.
use super::*;
use crate::live_session::agent_access::{Act, Handed};
use crate::live_session::tests::application_lease_routing::add_surface;
use sophia_protocol::{
    CommittedSurfaceState, ControlCommand, ControlOutcome, ControlOwner, NamespaceId,
};
use sophia_runtime::ControlTicket;

#[path = "agent_picture.rs"]
mod picture;
#[path = "agent_x_windows.rs"]
mod x_windows;

const WHOLE: &str = "agent-access chord=\"Super+F12\" reach=\"desktop\"";
/// Longer than the pace of an agent's requests.
const PACED: Duration = Duration::from_millis(25);

fn settings(
    root: &Root,
    entry: &str,
    policy: &str,
    applications: &[&str],
) -> Result<(AgentSettings, Applications), String> {
    let path = root.0.join("reach.kdl");
    let text = format!("schema 1\nsession {{ {entry}; }}\nshortcut {{ profile test; }}\n");
    std::fs::write(&path, text).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    let generation = sophia_config::ConfigGeneration::from_raw(1);
    let loaded = sophia_config::load_prepared_desktop_profile(Some(&path), generation).unwrap();
    let entry = loaded.candidates.session.agent_access.unwrap()?;
    let core = format!("schema 2\nsession {{ namespace-policy {{\n{policy}\n}}; }}\n");
    let core = sophia_config::parse_core_config(core.as_bytes(), generation).unwrap();
    let spec = |name: &&str| SessionApplicationSpec {
        id: (*name).into(),
        executable: "/usr/bin/true".into(),
        arguments: Vec::new(),
        placement_classification: None,
    };
    let applications = applications.iter().map(|name| ((*name).into(), spec(name)));
    let applications: Applications = applications.collect();
    let policy = &core.session.namespace_policy;
    AgentSettings::resolve(&entry, &loaded.candidates.shortcut, &applications, policy)
        .map(|settings| (settings, applications))
}

/// The same program and window each time. Only the mark is new.
fn policy(mark: &str) -> String {
    format!(
        "recipe \"demo\" profile=\"native\"\n\
         recipe \"other\" profile=\"native\" {mark}\n\
         application \"registered:focus-demo\" recipe=\"demo\"\n\
         application \"registered:prompt\" recipe=\"other\"\n"
    )
}

/// The prompt is an X program with a group of its own.
fn x_policy(mark: &str) -> String {
    policy(mark).replace(
        "\"other\" profile=\"native\"",
        "\"other\" profile=\"confined-x\" group=7",
    )
}

/// The first window has the focus. The other is the prompt's. `shell` has no recipe.
fn whole<'a>(name: &'a str, mark: &str) -> (Login, impl Sized + use<'a>) {
    with_policy(name, &policy(mark))
}

/// The namespace of an X group in these tests.
fn group(id: u32) -> u64 {
    70 + u64::from(id)
}

fn with_policy<'a>(name: &'a str, policy: &str) -> (Login, impl Sized + use<'a>) {
    let (mut login, kept) = login(name, LONG);
    let names = ["focus-demo", "prompt", "shell"];
    let (mut settings, applications) = settings(&login._root, WHOLE, policy, &names).unwrap();
    settings.quiet = QUIET;
    let mut driver = admission(7, 9);
    driver.namespace.profile = NamespaceProfile::ClassicShared;
    let record = login.service.agent_record().unwrap().clone();
    let groups = settings.never_groups.iter();
    let groups = groups.map(|id| NamespaceId::from_raw(group(*id))).collect();
    login.access = AgentAccess::new(settings, groups, Default::default(), driver, record);
    login.applications = applications;
    login.person(vec![InputEventKind::DeviceAdded {
        keyboard: true,
        pointer: false,
        touch: false,
        origin: sophia_protocol::DeviceOrigin::Hardware,
    }]);
    (login, kept)
}

fn ticket() -> ControlTicket {
    let command = ControlCommand {
        owner: ControlOwner::Policy,
        name: "focus-next".into(),
    };
    ControlTicket::by_session(1, command).unwrap()
}

impl Login {
    /// A window that came through the X socket of this namespace.
    fn x_window(&mut self, index: u32, namespace: u64) -> SurfaceId {
        let surface = SurfaceId::new(index, 1);
        let client = admission(u64::from(index), namespace);
        let desktop = &mut self.desktop;
        let layer = add_surface(&mut desktop.layout, surface, client, 0);
        let committed = CommittedSurfaceState::from_layer_snapshot(&layer);
        desktop.committed.push(committed);
        surface
    }

    fn focus(&mut self, surface: SurfaceId) {
        let desktop = &mut self.desktop;
        let focus = &mut desktop.focus;
        focus.focus_surface(SEAT, surface, &desktop.committed);
        assert_eq!(focus.focused_surface(SEAT), Some(surface));
        self.turn();
    }

    /// As the owner loop does after each turn. Gives what was handed on.
    fn act(&mut self, answer: impl FnOnce() -> Result<Handed, String>) -> Option<String> {
        let mut handed = None;
        let focused = self.desktop.focus.focused_surface(SEAT);
        let routes = &self.desktop.layout.client_routes;
        self.access.act(focused, &self.windows, routes, |act| {
            handed = Some(match act {
                Act::Policy(name) => format!("policy {name}"),
                Act::Close(surface) => format!("close {surface:?}"),
            });
            answer()
        });
        handed
    }

    fn request(&mut self, agent: &mut Agent, file: Fid, text: &str) {
        agent.pipe.write(file, 0, text.as_bytes()).unwrap();
        assert!(matches!(self.answer(&mut agent.pipe), Reply::Write(_)));
        std::thread::sleep(PACED);
    }

    fn told(&mut self, agent: &mut Agent, file: Fid) -> String {
        agent.pipe.read(file, 0, 64).unwrap();
        let Reply::Read(text) = self.answer(&mut agent.pipe) else {
            panic!("no answer")
        };
        String::from_utf8(text).unwrap()
    }

    /// One request that is answered at once.
    fn ask(
        &mut self,
        agent: &mut Agent,
        file: Fid,
        text: &str,
        answer: Handed,
    ) -> (String, Option<String>) {
        self.request(agent, file, text);
        let handed = self.act(|| Ok(answer));
        (self.told(agent, file), handed)
    }

    fn lines(&mut self, agent: &mut Agent) -> Vec<String> {
        let file = self.open(agent, &[b"windows"], 0).unwrap();
        agent.pipe.read(file, 0, 4096).unwrap();
        let Reply::Read(text) = self.answer(&mut agent.pipe) else {
            panic!("no windows")
        };
        let text = String::from_utf8(text).unwrap();
        text.lines().map(str::to_owned).collect()
    }
}

/// Its picture could show a window that is kept from the agent. The same recipe
/// without that right starts.
#[test]
fn an_agent_does_not_start_what_may_capture_a_screen() {
    let names = ["focus-demo", "camera"];
    for (name, right) in [
        ("reach-camera", "capture-output \"DP-1\";"),
        ("reach-observer", ""),
    ] {
        let root = Root::new(name);
        let policy = format!(
            "recipe \"watch\" profile=\"observer\" {{ {right} }}\n\
             application \"registered:camera\" recipe=\"watch\"\n"
        );
        let (settings, _) = settings(&root, WHOLE, &policy, &names).unwrap();
        // Without any application now, each that may start has changed.
        let programs: Vec<_> = settings.changed(&BTreeMap::new()).collect();
        assert!(programs.contains(&"focus-demo"));
        assert_eq!(programs.contains(&"camera"), right.is_empty());
    }
}

/// With the mark nothing of the prompt is there. Without it, the same program
/// can be seen, started and closed.
#[test]
fn a_recipe_kept_from_agents_has_no_window_no_launch_and_no_close() {
    for (name, mark) in [("reach-kept", "agent-access=\"never\""), ("reach-open", "")] {
        let kept = !mark.is_empty();
        let (mut login, _windows) = whole(name, mark);
        login.chord();
        let mut agent = login.connect().unwrap();
        login.turn();
        let lines = login.lines(&mut agent);
        assert_eq!(&lines[0][16..], " focus-demo 100 100 focused");
        assert_eq!(lines.len(), if kept { 1 } else { 2 });
        let shown = login.status();
        assert!(shown.starts_with("state on reach desktop\n"), "{shown}");
        let apps = if kept {
            "\napps focus-demo shell\n"
        } else {
            "\napps focus-demo prompt shell\n"
        };
        assert!(shown.contains(apps), "{shown}");

        let act = login.open(&mut agent, &[b"act"], 2).unwrap();
        let launch = login.open(&mut agent, &[b"launch"], 2).unwrap();
        login.rested(&mut agent);
        login.request(&mut agent, launch, "prompt");
        let mut started = Vec::new();
        login.access.launch(|name| {
            started.push(name.to_owned());
            Ok(())
        });
        let told = login.told(&mut agent, launch);
        let other = login.desktop.other.surface;
        if kept {
            assert_eq!((told.as_str(), started.len()), ("not-listed\n", 0));
            // No number close to that of the window it sees is another window,
            // and the answer is that for one which was never there.
            let number = u64::from_str_radix(&lines[0][..16], 16).unwrap();
            for name in [number - 1, number + 1, number + 2, u64::MAX] {
                let close = format!("close {name:016x}");
                let answer = login.ask(&mut agent, act, &close, Handed::Done);
                assert_eq!(answer, ("not-listed\n".into(), None));
            }
            assert!(!login.log().contains("prompt"), "{}", login.log());
        } else {
            assert_eq!(
                (told.as_str(), started),
                ("started\n", vec!["prompt".into()])
            );
            assert!(lines[1][16..].starts_with(" prompt"), "{lines:?}");
            let close = format!("close {}", &lines[1][..16]);
            let answer = login.ask(&mut agent, act, &close, Handed::Done);
            assert_eq!(answer, ("done\n".into(), Some(format!("close {other:?}"))));
        }

        // The prompt gets the focus.
        let (desktop, seat) = (&mut login.desktop, SEAT);
        desktop.focus.focus_surface(seat, other, &desktop.committed);
        login.turn();
        let focused = login.lines(&mut agent);
        assert!(!focused[0].ends_with(" focused"), "{focused:?}");
        let answer = login.ask(&mut agent, act, "policy focus-next", Handed::Done);
        if kept {
            assert_eq!(answer, ("busy\n".into(), None));
            // Nothing takes the focus away from it either.
            login.request(&mut agent, launch, "focus-demo");
            login.access.launch(|_| panic!("started"));
            assert_eq!(login.told(&mut agent, launch), "busy\n");
        } else {
            assert!(focused[1].ends_with(" focused"), "{focused:?}");
            assert_eq!(answer, ("done\n".into(), Some("policy focus-next".into())));
        }
    }
}

/// To the agent, a window that is kept from it and a person who types look alike.
#[test]
fn a_kept_window_with_the_focus_and_a_typing_person_give_the_same_answers() {
    let seen = |name: &str, typing: bool| {
        let (mut login, _windows) = whole(name, "agent-access=\"never\"");
        login.chord();
        let mut agent = login.connect().unwrap();
        login.rested(&mut agent);
        let id = login.lines(&mut agent).remove(0)[..16].to_owned();
        let input = login.input_of(&mut agent, &id).unwrap();
        let act = login.open(&mut agent, &[b"act"], 2).unwrap();
        let launch = login.open(&mut agent, &[b"launch"], 2).unwrap();
        let first = login.desktop.target.surface;
        if typing {
            login.person(vec![key(30, true)]);
        } else {
            login.focus(login.desktop.other.surface);
            login.act(|| panic!("asked nothing"));
        }
        let mut told = Vec::new();
        for round in 0..3 {
            if round == 1 && typing {
                login.person(vec![key(30, false)]);
            } else if round == 1 {
                login.focus(first);
                login.act(|| panic!("asked nothing"));
            } else if round == 2 {
                std::thread::sleep(QUIET_AND_MORE);
                login.turn();
            }
            agent.pipe.write(input, 0, &press(SECRET, true)).unwrap();
            told.push(format!("{:?}", login.answer(&mut agent.pipe)));
            for (file, text) in [(launch, "shell"), (act, "policy focus-next")] {
                login.request(&mut agent, file, text);
                told.push(login.told(&mut agent, file));
            }
            told.push(login.status().contains("\npaused\n").to_string());
        }
        told
    };
    let typing = seen("reach-typing", true);
    assert_eq!(typing, seen("reach-prompt", false));
    let paused: Vec<_> = typing.iter().skip(3).step_by(4).collect();
    assert_eq!(paused, ["true", "true", "false"]);
}

/// An X window is known by its group alone. The same window without the mark, or
/// one of another group, holds nothing back.
#[test]
fn an_x_group_kept_from_agents_holds_actions_and_starts_while_it_has_the_focus() {
    for (name, mark) in [
        ("reach-x-kept", "agent-access=\"never\""),
        ("reach-x-open", ""),
    ] {
        let kept = !mark.is_empty();
        let (mut login, _windows) = with_policy(name, &x_policy(mark));
        let first = login.x_window(201, group(7));
        // Such as a popup, or a window of a second connection.
        let second = login.x_window(202, group(7));
        let stranger = login.x_window(203, group(8));
        login.chord();
        let mut agent = login.connect().unwrap();
        login.turn();
        assert_eq!(login.status().contains(" prompt "), !kept);
        let act = login.open(&mut agent, &[b"act"], 2).unwrap();
        let launch = login.open(&mut agent, &[b"launch"], 2).unwrap();
        for (window, held) in [(first, kept), (second, kept), (stranger, false)] {
            login.focus(window);
            login.act(|| panic!("asked nothing"));
            if !held {
                login.rested(&mut agent);
            }
            let (told, handed) = login.ask(&mut agent, act, "policy focus-next", Handed::Done);
            let wanted = if held { "busy\n" } else { "done\n" };
            assert_eq!((told.as_str(), handed.is_none()), (wanted, held));
            login.request(&mut agent, launch, "shell");
            let mut started = false;
            login.access.launch(|_| {
                started = true;
                Ok(())
            });
            let wanted = if held { "busy\n" } else { "started\n" };
            assert_eq!(login.told(&mut agent, launch), wanted);
            assert_eq!(started, !held);
        }
        login.request(&mut agent, launch, "prompt");
        login.access.launch(|_| Ok(()));
        let wanted = if kept { "not-listed\n" } else { "started\n" };
        assert_eq!(login.told(&mut agent, launch), wanted);
        assert!(!kept || !login.log().contains("prompt"), "{}", login.log());
    }
}

#[test]
fn an_action_waits_for_the_person_and_for_the_window_manager() {
    let (mut login, _windows) = whole("reach-actions", "");
    login.chord();
    let mut agent = login.connect().unwrap();
    let act = login.open(&mut agent, &[b"act"], 2).unwrap();
    let busy = login.ask(&mut agent, act, "policy focus-next", Handed::Done);
    assert_eq!(busy, ("busy\n".into(), None));
    login.rested(&mut agent);
    for unknown in ["policy", "logout", "close x", "policy logout"] {
        let (told, handed) = login.ask(&mut agent, act, unknown, Handed::Unknown);
        assert_eq!(told, "not-listed\n", "{unknown}");
        assert_eq!(handed.is_some(), unknown == "policy logout");
    }
    for (outcome, told) in [
        (ControlOutcome::Committed, "done\n"),
        (ControlOutcome::Rejected, "failed\n"),
        (ControlOutcome::Overloaded, "busy\n"),
    ] {
        let sent = ticket();
        let handed = sent.clone();
        login.request(&mut agent, act, "policy focus-next");
        assert!(login.act(|| Ok(Handed::Waits(handed))).is_some());
        assert!(sent.claim());
        std::thread::sleep(PACED);
        assert!(login.act(|| panic!("asked nothing")).is_none());
        sent.finish(outcome);
        login.act(|| panic!("asked nothing"));
        assert_eq!(login.told(&mut agent, act), told);
    }
    // The window manager has it, and says nothing. It can still happen.
    let sent = ticket();
    let handed = sent.clone();
    login.request(&mut agent, act, "policy focus-next");
    login.act(|| Ok(Handed::Waits(handed)));
    assert!(sent.claim());
    std::thread::sleep(LATE);
    login.act(|| panic!("asked nothing"));
    assert_eq!(login.told(&mut agent, act), "failed\n");
    assert!(sent.outcome().is_none());
    let log = login.log();
    assert!(log.contains(" action name=focus-next\n"), "{log}");
    assert!(!log.contains("logout"), "{log}");
}

/// An action that still waits for the window manager never reaches it.
#[test]
fn every_end_cancels_an_action_that_waits() {
    std::thread::scope(|scope| {
        for reason in [
            "person",
            "kept",
            "lock",
            "seat",
            "pause",
            "chord",
            "disconnected",
        ] {
            scope.spawn(move || {
                let name = format!("reach-{reason}-ends");
                let (mut login, _windows) = whole(&name, "agent-access=\"never\"");
                login.chord();
                let mut agent = login.connect().unwrap();
                let act = login.open(&mut agent, &[b"act"], 2).unwrap();
                login.rested(&mut agent);
                login.request(&mut agent, act, "policy focus-next");
                let sent = ticket();
                let handed = sent.clone();
                assert!(login.act(|| Ok(Handed::Waits(handed))).is_some());
                match reason {
                    "person" => assert_eq!(login.person(vec![key(SECRET, true)]), 1),
                    "kept" => {
                        let desktop = &mut login.desktop;
                        let other = desktop.other.surface;
                        desktop.focus.focus_surface(SEAT, other, &desktop.committed);
                    }
                    "lock" => login.turn_with(Some("lock")),
                    "seat" => login.access.interrupt(),
                    "pause" => assert_eq!(login.person(vec![key(119, true)]), 0),
                    "chord" => login.chord(),
                    _ => {
                        drop(agent);
                        login.until("disconnected");
                    }
                }
                login.turn();
                login.act(|| panic!("asked nothing"));
                assert!(sent.cancelled() && !sent.claim(), "{reason}");
                let stays = ["person", "kept", "disconnected"].contains(&reason);
                assert_eq!(login.access.is_on(), stays, "{reason}");
            });
        }
    });
}

/// Nothing new is handed on either, once access is about to end.
#[test]
fn nothing_is_handed_on_once_access_is_about_to_end() {
    for reason in ["none", "seat", "pause"] {
        let name = format!("reach-new-{reason}");
        let (mut login, _windows) = whole(&name, "");
        login.chord();
        let mut agent = login.connect().unwrap();
        let act = login.open(&mut agent, &[b"act"], 2).unwrap();
        login.rested(&mut agent);
        login.request(&mut agent, act, "policy focus-next");
        match reason {
            "seat" => login.access.interrupt(),
            "pause" => assert_eq!(login.person(vec![key(119, true)]), 0),
            _ => {}
        }
        let handed = login.act(|| Ok(Handed::Done));
        assert_eq!(handed.is_some(), reason == "none", "{reason}");
    }
}

#[test]
fn a_program_that_a_reload_changes_is_named_and_access_goes_on() {
    let (mut login, _windows) = whole("reach-reloaded", "");
    let names = ["focus-demo", "prompt", "shell"];
    let (settings, mut applications) = settings(&login._root, WHOLE, &policy(""), &names).unwrap();
    login.chord();
    login.applications.get_mut("shell").unwrap().arguments = vec!["--other".into()];
    login.turn();
    assert!(login.access.is_on());
    assert!(!login.status().contains("barred"));
    assert_eq!(settings.changed(&applications).count(), 0);
    // One that is new was not there at login, and has no name here.
    let new = applications["shell"].clone();
    applications.insert("new".into(), new);
    applications.remove("prompt");
    applications.get_mut("shell").unwrap().executable = "/usr/bin/false".into();
    let changed: Vec<_> = settings.changed(&applications).collect();
    assert_eq!(changed, ["prompt", "shell"]);
}

/// Listed applications have what they had: no `act`, no focus, the same status.
#[test]
fn a_list_brings_nothing_of_the_whole_desktop() {
    let (mut login, _windows) = login("reach-listed", LONG);
    login.chord();
    let mut agent = login.connect().unwrap();
    assert!(login.open(&mut agent, &[b"act"], 2).is_none());
    assert!(login.open(&mut agent, &[b"capture"], 2).is_none());
    assert_eq!(login.lines(&mut agent).len(), 1);
    assert_eq!(login.windows(&mut agent).len(), 1);
    assert!(login.status().starts_with("state on\n"));
    let root = Root::new("marked");
    let marked = policy("agent-access=\"never\"").replace("registered:prompt", "registered:x");
    let entry = "agent-access chord=\"Super+F12\" { application \"x\"; }";
    let refused = settings(&root, entry, &marked, &["x"]).unwrap_err();
    assert!(refused.starts_with("recipe-never"), "{refused}");
}

/// The desktop shows another window beside it all the while.
#[test]
fn a_press_and_a_motion_need_the_focus_and_a_release_does_not() {
    let (mut login, _kept) = login("pointer-focus", LONG);
    login.chord();
    let mut agent = login.connect().unwrap();
    login.rested(&mut agent);
    let window = login.windows(&mut agent).remove(0);
    let file = login.input_of(&mut agent, &window).unwrap();
    let send = |login: &mut Login, agent: &mut Agent, kind, pressed| {
        let mut record = press(if kind == 2 { 272 } else { 0 }, pressed);
        (record[2], record[8], record[12]) = (kind, 5, 6);
        agent.pipe.write(file, 0, &record).unwrap();
        assert!(matches!(login.answer(&mut agent.pipe), Reply::Write(16)));
        let result = login.result(agent, file);
        std::thread::sleep(PACED);
        (result == 0, login.sent())
    };
    let motion = InputEventKind::PointerMotion;
    let [down, up] = [true, false].map(|pressed| InputEventKind::PointerButton {
        button: 272,
        pressed,
    });
    let target = login.desktop.target.surface;
    for _ in 0..2 {
        login.focus(target);
        assert_eq!(send(&mut login, &mut agent, 3, false), (true, vec![motion]));
        assert_eq!(send(&mut login, &mut agent, 2, true), (true, vec![down]));
        assert_eq!(send(&mut login, &mut agent, 2, false), (true, vec![up]));
        // A drag that loses the focus: the button comes up and stays up.
        assert_eq!(send(&mut login, &mut agent, 2, true), (true, vec![down]));
        login.focus(login.desktop.other.surface);
        login.turn();
        assert_eq!(login.sent(), [up]);
        assert_eq!(send(&mut login, &mut agent, 3, false), (false, vec![]));
        assert_eq!(send(&mut login, &mut agent, 2, true), (false, vec![]));
        assert_eq!(send(&mut login, &mut agent, 2, false).1, []);
    }
}
