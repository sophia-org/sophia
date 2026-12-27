//! One picture of a screen: who gets it, and when nobody does.
use super::*;
use crate::live_session::agent_access::picture::{Screens, Shot};
use sophia_linux_peer::{SealedMapping, receive_rights, sealed_file};
use std::collections::BTreeSet;
use std::io::{BufRead, Write};
use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;
use std::process::{Command, Stdio};

const MARK: &str = "agent-access=\"never\"";
const LEFT: OutputId = OutputId::from_raw(1);
const RIGHT: OutputId = OutputId::from_raw(2);
const PIXELS: [u8; 16] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];
const SOCKET: &str = "SOPHIA_TEST_PICTURE_SOCKET";

/// Two screens, and what the test lets them show.
struct Fake {
    left: Vec<SurfaceId>,
    right: Vec<SurfaceId>,
    known: bool,
    composed: u64,
    /// The composed frame is on the screen.
    arrives: bool,
    /// Another frame has taken its place.
    replaced: bool,
}

impl Fake {
    fn showing(left: &[SurfaceId]) -> Self {
        Self {
            left: left.into(),
            right: Vec::new(),
            known: true,
            composed: 0,
            arrives: true,
            replaced: false,
        }
    }
}

impl Screens for Fake {
    fn named(&self, name: &str) -> Option<OutputId> {
        match name {
            "focused" | "DP-1" => Some(LEFT),
            "DP-2" => Some(RIGHT),
            _ => None,
        }
    }
    fn shown(&self) -> Option<BTreeMap<OutputId, BTreeSet<SurfaceId>>> {
        let set = |surfaces: &[SurfaceId]| surfaces.iter().copied().collect();
        let shown = [(LEFT, set(&self.left)), (RIGHT, set(&self.right))];
        self.known.then(|| shown.into())
    }
    fn compose(&mut self, output: OutputId) -> Result<Option<u64>, String> {
        assert_eq!(output, LEFT);
        self.composed += 1;
        Ok(Some(self.composed))
    }
    fn holds(&self, _: OutputId, frame: u64) -> bool {
        assert_eq!(frame, self.composed);
        !self.replaced
    }
    fn presented(&self, _: OutputId, frame: u64) -> Option<Shot> {
        assert_eq!(frame, self.composed);
        self.arrives.then(|| Shot {
            width: 2,
            height: 2,
            file: Box::new(|| sealed_file(&PIXELS)),
        })
    }
}

impl Login {
    fn pass(&mut self, screens: &mut Fake) {
        let service = Some(&self.service);
        let routes = &self.desktop.layout.client_routes;
        self.access
            .picture(&self.windows, routes, service, Some(screens));
    }

    /// Passes of the owner until the log says this.
    fn pass_until(&mut self, screens: &mut Fake, what: &str) {
        let deadline = Instant::now() + LIMIT;
        while !self.log().contains(what) {
            assert!(Instant::now() < deadline, "no {what:?} in {}", self.log());
            self.pass(screens);
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// What the X server says of a window: that it is there with no known owner, or that it has gone.
    fn route(&mut self, surface: SurfaceId, gone: bool) {
        let transaction = sophia_protocol::TransactionId::from_raw(8);
        let mut batch = crate::live_session::wm_update_coordinator_batch(transaction);
        if gone {
            batch.removed_surfaces.push(surface);
        } else {
            let route = sophia_protocol::AuthoritySurfaceRouteObservation {
                surface,
                client: sophia_protocol::AuthorityClientId::from_raw(9),
                admission: None,
            };
            batch.surface_routes.push(route);
        }
        let routes = &mut self.desktop.layout.client_routes;
        routes.observe(&batch).unwrap();
    }

    fn camera(&mut self) -> (Agent, Fid) {
        self.chord();
        let mut agent = self.connect().unwrap();
        self.turn();
        let file = self.open(&mut agent, &[b"capture"], 2).unwrap();
        (agent, file)
    }

    fn socket(&self) -> PathBuf {
        let agent = self.service.agent_socket().unwrap();
        agent.with_file_name("agent-picture")
    }

    /// Comes for the picture as the agent, whose process is this one.
    fn come(&mut self, screens: &mut Fake) -> Option<(Vec<u8>, Vec<u8>)> {
        let stream = UnixStream::connect(self.socket()).unwrap();
        let deadline = Instant::now() + LIMIT;
        let mut record = [0; 64];
        loop {
            self.pass(screens);
            match receive_rights(stream.as_fd(), &mut record) {
                Ok(message) if message.bytes == 0 => return None,
                Ok(message) => {
                    let [file, None, None, None] = message.descriptors else {
                        panic!("one file")
                    };
                    let pixels = SealedMapping::map(file.unwrap(), PIXELS.len()).unwrap();
                    return Some((record[..message.bytes].into(), pixels.bytes().into()));
                }
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {}
                Err(_) => return None,
            }
            assert!(Instant::now() < deadline, "neither a picture nor an end");
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}

#[test]
fn the_agent_gets_one_picture_that_nobody_can_change() {
    let (mut login, _windows) = whole("picture-one", MARK);
    let mut screens = Fake::showing(&[login.desktop.target.surface]);
    let (mut agent, file) = login.camera();
    // Right after the person's chord: a picture does not wait for a pause.
    login.request(&mut agent, file, "focused");
    login.pass_until(&mut screens, "picture ready");
    assert_eq!(login.told(&mut agent, file), "ready 1\n");
    let (record, pixels) = login.come(&mut screens).unwrap();
    let mut wanted = vec![1, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 2, 0, 0, 0, 8, 0, 0, 0];
    wanted.extend(b"RGBA");
    wanted.extend([16, 0, 0, 0, 0, 0, 0, 0]);
    assert_eq!((record, pixels), (wanted, PIXELS.to_vec()));
    assert!(login.log().contains("picture taken width=2 height=2"));
    assert_eq!(login.come(&mut screens), None);
    assert_eq!(screens.composed, 1);
}

/// The same windows and screens each time. Only the mark is new.
#[test]
fn no_picture_while_a_window_kept_from_agents_is_on_any_screen() {
    for (mark, told) in [(MARK, "busy\n"), ("", "ready 1\n")] {
        for place in ["same", "other", "closed", "meanwhile"] {
            let name = format!("picture-{place}-{}", mark.len());
            let (mut login, _windows) = whole(&name, mark);
            let (target, other) = (login.desktop.target, login.desktop.other);
            let mut screens = Fake::showing(&[target.surface]);
            let (mut agent, file) = login.camera();
            login.pass(&mut screens);
            let _left;
            match place {
                "same" => screens.left.push(other.surface),
                "other" => screens.right.push(other.surface),
                "closed" => {
                    // Session has no such window any more. The screen still does.
                    let only = [("demo", target.application, target.surface)];
                    (login.windows, _left) = opened(&only);
                    screens.right.push(other.surface);
                }
                _ => screens.arrives = false,
            }
            login.request(&mut agent, file, "DP-1");
            login.pass(&mut screens);
            if place == "meanwhile" {
                assert_eq!(screens.composed, 1);
                screens.left.push(other.surface);
                screens.arrives = true;
            }
            let end = if mark.is_empty() {
                "picture ready"
            } else {
                "reason=busy"
            };
            login.pass_until(&mut screens, end);
            assert_eq!(login.told(&mut agent, file), told, "{place}");
            let got = login.come(&mut screens);
            assert_eq!(got.is_some(), mark.is_empty(), "{place}");
        }
    }
}

/// The same for an X window, whose group alone tells whose it is.
#[test]
fn no_picture_while_a_window_of_a_kept_x_group_is_on_any_screen() {
    for (mark, namespace) in [(MARK, group(7)), ("", group(7)), (MARK, group(8))] {
        let kept = !mark.is_empty() && namespace == group(7);
        for place in ["same", "other", "closed", "meanwhile"] {
            let name = format!("picture-x-{place}-{}-{namespace}", mark.len());
            let (mut login, _windows) = with_policy(&name, &x_policy(mark));
            let window = login.x_window(201, namespace);
            let mut screens = Fake::showing(&[login.desktop.target.surface]);
            let (mut agent, file) = login.camera();
            login.pass(&mut screens);
            match place {
                "same" => screens.left.push(window),
                "other" => screens.right.push(window),
                "closed" => {
                    // The X server has no such window any more. The screen still does.
                    login.route(window, true);
                    let routes = &login.desktop.layout.client_routes;
                    assert!(routes.client_for_surface(window).is_none());
                    screens.right.push(window);
                }
                _ => screens.arrives = false,
            }
            login.request(&mut agent, file, "DP-1");
            login.pass(&mut screens);
            if place == "meanwhile" {
                assert_eq!(screens.composed, 1);
                screens.left.push(window);
                screens.arrives = true;
            }
            let end = if kept { "reason=busy" } else { "picture ready" };
            login.pass_until(&mut screens, end);
            assert_eq!(login.come(&mut screens).is_some(), !kept, "{name}");
        }
    }
}

/// A kept group holds back its own windows only. A panel is drawn by Session's
/// shell: it is on the screen and has no client, which is not an unknown client.
#[test]
fn a_kept_x_group_leaves_native_windows_and_the_panel_in_the_picture() {
    let (mut login, _windows) = with_policy("picture-panel", &x_policy(MARK));
    login.x_window(201, group(7));
    let (target, other) = (login.desktop.target, login.desktop.other);
    // Neither has the marked recipe.
    let _native;
    (login.windows, _native) = opened(&[
        ("demo", target.application, target.surface),
        ("open", other.application, other.surface),
    ]);
    let panel = SurfaceId::new(301, 1);
    let routes = &login.desktop.layout.client_routes;
    assert!(routes.admissions().all(|(surface, _)| surface != panel));
    let mut screens = Fake::showing(&[target.surface, other.surface, panel]);
    let (mut agent, file) = login.camera();
    login.request(&mut agent, file, "DP-1");
    login.pass_until(&mut screens, "picture ready");
    assert!(login.come(&mut screens).is_some());
}

/// With a kept group, a window that nobody vouches for counts as one of it.
#[test]
fn an_x_window_of_an_unknown_group_gives_no_picture() {
    for (mark, end) in [(MARK, "reason=busy"), ("", "picture ready")] {
        let name = format!("picture-nobody-{}", mark.len());
        let (mut login, _windows) = with_policy(&name, &x_policy(mark));
        let window = SurfaceId::new(201, 1);
        login.route(window, false);
        let mut screens = Fake::showing(&[window]);
        let (mut agent, file) = login.camera();
        login.request(&mut agent, file, "DP-1");
        login.pass_until(&mut screens, end);
    }
}

#[test]
fn what_is_not_known_gives_no_picture() {
    let (mut login, _windows) = whole("picture-unknown", MARK);
    let mut screens = Fake::showing(&[]);
    let (mut agent, file) = login.camera();
    screens.known = false;
    for (name, told) in [("DP-1", "busy\n"), ("HDMI-A-1", "not-listed\n")] {
        login.request(&mut agent, file, name);
        login.pass(&mut screens);
        assert_eq!(login.told(&mut agent, file), told);
    }
    assert!(!login.log().contains("HDMI"));
    // Without any screens, such as while they are set up anew.
    login.request(&mut agent, file, "DP-1");
    let service = Some(&login.service);
    let routes = &login.desktop.layout.client_routes;
    login
        .access
        .picture(&login.windows, routes, service, None::<&mut Fake>);
    assert_eq!(login.told(&mut agent, file), "failed\n");
    assert_eq!(screens.composed, 0);
}

/// A frame that another one replaces is composed again. One that never comes to
/// the screen ends the wait.
#[test]
fn a_frame_that_is_never_shown_ends_in_failed() {
    let (mut login, _windows) = whole("picture-never", MARK);
    let mut screens = Fake::showing(&[]);
    let (mut agent, file) = login.camera();
    (screens.arrives, screens.replaced) = (false, true);
    login.request(&mut agent, file, "focused");
    for _ in 0..4 {
        login.pass(&mut screens);
    }
    assert_eq!(screens.composed, 2);
    screens.replaced = false;
    std::thread::sleep(QUIET_AND_MORE);
    login.pass(&mut screens);
    assert_eq!(login.told(&mut agent, file), "failed\n");
    assert!(login.log().contains("picture failed reason=late"));
    assert_eq!(login.come(&mut screens), None);
}

/// A picture that is ready goes with the access, however that ends.
#[test]
fn a_picture_that_is_ready_when_access_ends_is_gone() {
    std::thread::scope(|scope| {
        for end in [
            "none",
            "lock",
            "seat",
            "pause",
            "chord",
            "disconnected",
            "late",
        ] {
            scope.spawn(move || {
                let name = format!("picture-{end}");
                let (mut login, _windows) = whole(&name, MARK);
                let mut screens = Fake::showing(&[]);
                let (mut agent, file) = login.camera();
                login.request(&mut agent, file, "focused");
                login.pass_until(&mut screens, "picture ready");
                let mut agent = Some(agent);
                match end {
                    "lock" => login.turn_with(Some("lock")),
                    "seat" => login.access.interrupt(),
                    "pause" => assert_eq!(login.person(vec![key(119, true)]), 0),
                    "chord" => login.chord(),
                    "disconnected" => {
                        agent = None;
                        login.until("disconnected");
                    }
                    "late" => std::thread::sleep(QUIET_AND_MORE),
                    _ => {}
                }
                // Before any other turn, as the seat's end waits for one.
                let got = login.come(&mut screens);
                assert_eq!(got.is_some(), end == "none", "{end}");
                login.turn();
                let stays = ["none", "disconnected", "late"].contains(&end);
                assert_eq!(login.access.is_on(), stays, "{end}");
                drop(agent);
            });
        }
    });
}

/// The rule at the hand-over: what is in the picture counts, and not what the
/// screens show by then.
#[test]
fn a_ready_picture_goes_only_if_no_kept_window_is_in_it() {
    for (name, inside) in [("picture-outside", false), ("picture-inside", true)] {
        let (mut login, _windows) = whole(name, MARK);
        let (target, other) = (login.desktop.target, login.desktop.other);
        let (only, _kept) = opened(&[("demo", target.application, target.surface)]);
        let all = std::mem::replace(&mut login.windows, only);
        let mut screens = Fake::showing(&[target.surface]);
        if inside {
            screens.left.push(other.surface);
        }
        let (mut agent, file) = login.camera();
        login.request(&mut agent, file, "focused");
        login.pass_until(&mut screens, "picture ready");
        // Session hears only now that this window has the mark.
        login.windows = all;
        screens.left.push(other.surface);
        assert_eq!(login.come(&mut screens).is_some(), !inside, "{name}");
        let dropped = login.log().contains("picture dropped reason=busy");
        assert_eq!(dropped, inside);
    }
}

/// Another program of the same user gets nothing, and does not use up the
/// picture.
#[test]
fn another_program_leaves_the_picture_for_the_agent() {
    let (mut login, _windows) = whole("picture-other", MARK);
    let mut screens = Fake::showing(&[]);
    let (mut agent, file) = login.camera();
    let own = module_path!().split_once("::").unwrap().1;
    // Started before, so that its start does not take from the picture's time.
    let mut other = Command::new(std::env::current_exe().unwrap())
        .args([&format!("{own}::another_program"), "--exact", "--nocapture"])
        .env(SOCKET, login.socket())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut said = std::io::BufReader::new(other.stdout.take().unwrap()).lines();
    let mut hears = |what: &str| said.any(|line| line.unwrap().contains(what));
    assert!(hears("OTHER waits"));
    login.request(&mut agent, file, "focused");
    login.pass_until(&mut screens, "picture ready");
    other.stdin.take().unwrap().write_all(b"now\n").unwrap();
    assert!(hears("OTHER got nothing"));
    assert!(login.come(&mut screens).is_some());
    login.until(&format!("refused client={} reason=no-picture", other.id()));
    assert!(other.wait().unwrap().success());
}

/// The other program of the test above. Alone it does nothing.
#[test]
fn another_program() {
    let Some(socket) = std::env::var_os(SOCKET) else {
        return;
    };
    println!("\nOTHER waits");
    std::io::stdin()
        .lock()
        .read_line(&mut String::new())
        .unwrap();
    let stream = UnixStream::connect(socket).unwrap();
    let deadline = Instant::now() + LIMIT;
    loop {
        match receive_rights(stream.as_fd(), &mut [0; 64]) {
            Ok(message) if message.bytes == 0 && message.count == 0 => break,
            Ok(_) => panic!("it got something"),
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {}
            Err(_) => break,
        }
        assert!(Instant::now() < deadline, "neither a picture nor an end");
        std::thread::sleep(Duration::from_millis(1));
    }
    println!("\nOTHER got nothing");
}
