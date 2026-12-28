//! `sophia agent` against the real driver files, with a test in Session's place.
//! A picture goes as sealed memory, which only Linux has here.
#![cfg(target_os = "linux")]
use sophia_9p_authority::driver::{DriverService, Launched, Presented, Target};
use sophia_protocol::*;
use std::io::{BufRead, BufReader, IoSlice, Write};
use std::os::fd::AsFd;
use std::os::unix::net::{UnixListener, UnixStream};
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

const PICTURE: &str = "a picture";
/// Three by two pixels, whose fourth byte means nothing.
const PIXELS: [u8; 24] = [
    1, 2, 3, 0, 4, 5, 6, 0, 7, 8, 9, 0, 10, 11, 12, 0, 13, 14, 15, 0, 16, 17, 18, 0,
];

/// As Session hands a picture over.
fn hand_over(taker: &UnixStream) {
    use rustix::net::{SendAncillaryBuffer, SendAncillaryMessage, SendFlags, sendmsg};
    let file = sophia_linux_peer::sealed_file(&PIXELS).unwrap();
    let mut record = Vec::from(7_u64.to_le_bytes());
    for number in [3_u32, 2, 12] {
        record.extend(number.to_le_bytes());
    }
    record.extend(b"RGBA");
    record.extend(24_u64.to_le_bytes());
    let rights = [file.as_fd()];
    let mut space = [std::mem::MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
    let mut control = SendAncillaryBuffer::new(&mut space);
    assert!(control.push(SendAncillaryMessage::ScmRights(&rights)));
    let flags = SendFlags::NOSIGNAL;
    let sent = sendmsg(taker, &[IoSlice::new(&record)], &mut control, flags);
    assert_eq!(sent, Ok(record.len()));
}

fn decoded(base64: &str) -> Vec<u8> {
    let value = |letter: u8| match letter {
        b'A'..=b'Z' => letter - b'A',
        b'a'..=b'z' => letter - b'a' + 26,
        b'0'..=b'9' => letter - b'0' + 52,
        b'+' => 62,
        b'/' => 63,
        other => panic!("{other}"),
    };
    assert_eq!(base64.len() % 4, 0);
    let (mut bytes, mut bits, mut held) = (Vec::new(), 0_u32, 0);
    for letter in base64.trim_end_matches('=').bytes() {
        bits = bits << 6 | u32::from(value(letter));
        held += 6;
        if held >= 8 {
            held -= 8;
            bytes.push((bits >> held) as u8);
        }
    }
    bytes
}

fn assert_picture(png: &[u8]) {
    let (start, rest) = png.split_at(33);
    assert_eq!(&start[..16], b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR");
    assert_eq!(&start[16..29], [0, 0, 0, 3, 0, 0, 0, 2, 8, 2, 0, 0, 0]);
    // The checksum that every picture ends with.
    assert!(png.ends_with(b"IEND\xae\x42\x60\x82"));
    let length = u32::from_be_bytes(rest[..4].try_into().unwrap()) as usize;
    assert_eq!(&rest[4..8], b"IDAT");
    let rows = miniz_oxide::inflate::decompress_to_vec_zlib(&rest[8..8 + length]).unwrap();
    let wanted = [
        0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 0, 10, 11, 12, 13, 14, 15, 16, 17, 18,
    ];
    assert_eq!(rows, wanted);
}

#[test]
fn each_request_reaches_the_listed_window_and_says_how_it_ended() {
    let root = std::env::temp_dir().join(format!("sophia-agent-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let socket = root.join("agent.9p");
    let listener = UnixListener::bind(&socket).unwrap();
    let pictures = UnixListener::bind(root.join("agent-picture")).unwrap();
    let saved = root.join("screen.png");
    let save = format!(r#"{{"op":"capture","screen":"DP-1","file":{saved:?}}}"#);
    let mut agent = Command::new(env!("CARGO_BIN_EXE_sophia"))
        .args(["agent", "--socket"])
        .arg(&socket)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map(Killed)
        .unwrap();
    let (stream, _) = listener.accept().unwrap();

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
    let listed = format!(
        r#"{{"ok":true,"windows":[{{"application":"demo","focused":true,"height":480,"id":"{id}","width":640}}]}}"#
    );
    let cases = [
        (r#"{"op":"windows"}"#.into(), listed.clone()),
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
        (
            save.clone(),
            format!(r#"{{"file":{saved:?},"height":2,"ok":true,"width":3}}"#),
        ),
        // It is there now.
        (
            save,
            r#"{"error":"file: File exists (os error 17)","ok":false}"#.into(),
        ),
        (r#"{"op":"capture"}"#.into(), PICTURE.into()),
        (
            r#"{"op":"capture","screen":"DP-2"}"#.into(),
            r#"{"error":"busy","ok":false}"#.into(),
        ),
        // Access ended between the answer and the hand-over.
        (
            r#"{"op":"capture","screen":"DP-3"}"#.into(),
            r#"{"error":"the picture was not handed over","ok":false}"#.into(),
        ),
        // DP-4 begins a pause of the person's input, and DP-5 ends it.
        (
            r#"{"op":"capture","screen":"DP-4"}"#.into(),
            r#"{"error":"busy","ok":false}"#.into(),
        ),
        (
            to(r#""op":"key","key":"space""#),
            r#"{"error":"paused","ok":false}"#.into(),
        ),
        (
            r#"{"op":"launch","application":"demo"}"#.into(),
            r#"{"error":"busy","ok":false,"reason":"paused: ask for windows, then try again"}"#
                .into(),
        ),
        (
            r#"{"op":"capture","screen":"DP-5"}"#.into(),
            r#"{"error":"busy","ok":false}"#.into(),
        ),
        (
            to(r#""op":"click","x":5,"y":6"#),
            r#"{"error":"look at windows first","ok":false}"#.into(),
        ),
        (r#"{"op":"windows"}"#.into(), listed),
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
        if let Some((grant, screen)) = driver.take_capture() {
            let pictures = pictures.try_clone().unwrap();
            let answer = match &*screen {
                "DP-2" => Launched::Busy,
                "DP-4" | "DP-5" => {
                    driver.pause(screen == "DP-4");
                    Launched::Busy
                }
                "DP-3" => {
                    std::thread::spawn(move || drop(pictures.accept().unwrap()));
                    Launched::Ready(7)
                }
                _ => {
                    std::thread::spawn(move || hand_over(&pictures.accept().unwrap().0));
                    Launched::Ready(7)
                }
            };
            driver.captured(grant, answer);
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
        let answer = answer.unwrap();
        if wanted != PICTURE {
            assert_eq!(&answer, wanted, "{request}");
            continue;
        }
        let answer: serde_json::Value = serde_json::from_str(&answer).unwrap();
        let png = std::fs::read(&saved).unwrap();
        assert_eq!(decoded(answer["png"].as_str().unwrap()), png);
        assert_picture(&png);
    }
    std::fs::remove_dir_all(&root).unwrap();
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
