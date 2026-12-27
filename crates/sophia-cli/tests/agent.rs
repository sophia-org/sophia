//! `sophia agent` against the real driver files, with a test in Session's place.
use sophia_9p_authority::driver::{DriverService, Launched, Presented, Target};
use sophia_protocol::*;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixListener;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const SEAT: SeatId = SeatId::from_raw(1);

struct Shows(Target);
impl Presented for Shows {
    fn keyboard(&self, _: SeatId) -> Option<Target> {
        Some(self.0)
    }
    fn protected(&self, _: Target, _: InputEventKind) -> bool {
        false
    }
    fn pointer(&self, _: Target, event: &RoutedInputRequest, _: bool) -> Option<Point> {
        Some(event.local_position)
    }
}

fn admission(id: u64, profile: NamespaceProfile) -> ClientAdmissionContext {
    ClientAdmissionContext {
        client_id: ClientAdmissionId::from_raw(id),
        namespace: NamespaceContext {
            id: NamespaceId::from_raw(id),
            profile,
            capabilities: NamespaceCapabilities::NONE,
        },
        auth_provenance: ClientAuthProvenance {
            method: ClientAuthenticationMethod::PeerCredentials,
            session_generation: 1,
        },
    }
}

struct Killed(Child);
impl Drop for Killed {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn each_request_reaches_the_listed_window_and_says_how_it_ended() {
    let socket = std::env::temp_dir().join(format!("sophia-agent-{}", std::process::id()));
    let listener = UnixListener::bind(&socket).unwrap();
    let mut agent = Command::new(env!("CARGO_BIN_EXE_sophia"))
        .args(["agent", "--socket"])
        .arg(&socket)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map(Killed)
        .unwrap();
    let (stream, _) = listener.accept().unwrap();
    std::fs::remove_file(&socket).unwrap();

    let host = admission(6, NamespaceProfile::ClassicShared);
    let limit = Duration::from_secs(2);
    let mut driver = DriverService::new(SEAT, DeviceId::from_raw(9), 1, 1, limit).unwrap();
    driver.set_active(true);
    driver.allow(host.namespace.id, true).unwrap();
    stream.set_nonblocking(true).unwrap();
    let until = Instant::now() + Duration::from_secs(60);
    let grant = driver.admit_host(host, until, stream).unwrap();
    driver.allow_acts(grant).unwrap();
    let target = Target {
        application: admission(7, NamespaceProfile::Confined),
        surface: SurfaceId::new(7, 1),
    };
    let window = driver.register_native(target).unwrap();
    driver.share(grant, window).unwrap();
    driver
        .describe(window, "demo 640 480 focused".into())
        .unwrap();

    let id = window.name();
    let to = |rest: &str| format!(r#"{{"window":"{id}",{rest}}}"#);
    let cases = [
        (
            r#"{"op":"windows"}"#.into(),
            format!(
                r#"{{"ok":true,"windows":[{{"application":"demo","focused":true,"height":480,"id":"{id}","width":640}}]}}"#
            ),
        ),
        (
            r#"{"op":"launch","application":"demo"}"#.into(),
            r#"{"ok":true}"#.into(),
        ),
        (
            r#"{"op":"launch","application":"other"}"#.into(),
            r#"{"error":"not-listed","ok":false}"#.into(),
        ),
        (to(r#""op":"key","key":"space""#), r#"{"ok":true}"#.into()),
        (to(r#""op":"click","x":5,"y":6"#), r#"{"ok":true}"#.into()),
        (
            r#"{"op":"key","key":"space","window":"00000000000000ff"}"#.into(),
            r#"{"error":"no such window","ok":false}"#.into(),
        ),
        (
            "nonsense".into(),
            r#"{"error":"not one JSON value","ok":false}"#.into(),
        ),
        (
            r#"{"op":"policy","action":"focus next"}"#.into(),
            r#"{"ok":true}"#.into(),
        ),
        (
            r#"{"op":"close","window":"00000000000000ff"}"#.into(),
            r#"{"error":"not-listed","ok":false}"#.into(),
        ),
        // The application closes on Escape. The client goes on.
        (
            to(r#""op":"key","key":"escape""#),
            r#"{"error":"window closed, perhaps by this input","ok":false}"#.into(),
        ),
        (
            r#"{"op":"windows"}"#.into(),
            r#"{"ok":true,"windows":[]}"#.into(),
        ),
    ];
    let mut requests = agent.0.stdin.take().unwrap();
    for (request, _) in &cases {
        let request: &String = request;
        writeln!(requests, "{request}").unwrap();
    }
    drop(requests);

    let key = |keycode, pressed| InputEventKind::Key { keycode, pressed };
    let mut sent = Vec::new();
    let end = Instant::now() + Duration::from_secs(20);
    let status = loop {
        // An error is the client's hanging up when it has done all.
        let _ = driver.turn();
        if let Some((grant, name)) = driver.take_launch() {
            let listed = name == "demo";
            let answer = [Launched::NotListed, Launched::Started][usize::from(listed)];
            driver.launched(grant, answer);
        }
        if let Some((grant, asked)) = driver.take_act() {
            let known = asked == "policy focus next";
            let answer = [Launched::NotListed, Launched::Done][usize::from(known)];
            driver.acted(grant, answer);
        }
        driver.commit_native(&Shows(target), window, target, |event| {
            sent.push((event.kind, event.x, event.y));
            Ok(())
        });
        if sent.last().is_some_and(|(kind, ..)| *kind == key(1, true)) {
            driver.retire(window);
        }
        if let Some(status) = agent.0.try_wait().unwrap() {
            break status;
        }
        assert!(Instant::now() < end, "the agent did not end");
        std::thread::sleep(Duration::from_millis(1));
    };
    assert!(status.success());
    let answers = BufReader::new(agent.0.stdout.take().unwrap());
    for ((request, wanted), answer) in cases.iter().zip(answers.lines()) {
        assert_eq!(&answer.unwrap(), wanted, "{request}");
    }
    let button = |pressed| InputEventKind::PointerButton {
        button: 272,
        pressed,
    };
    let kinds: Vec<_> = sent.iter().map(|(kind, ..)| *kind).collect();
    assert_eq!(
        kinds,
        [
            key(57, true),
            key(57, false),
            InputEventKind::PointerMotion,
            button(true),
            button(false),
            key(1, true)
        ]
    );
    assert!(sent[2..5].iter().all(|(_, x, y)| (*x, *y) == (5, 6)));
}

#[test]
fn without_access_it_says_so() {
    let output = Command::new(env!("CARGO_BIN_EXE_sophia"))
        .args(["agent", "--socket", "/nonexistent/agent.9p"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("is it on"));
}
