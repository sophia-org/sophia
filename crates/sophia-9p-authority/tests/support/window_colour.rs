//! One SDK test app, one test-only window. The real 9P core handles all
//! application traffic. The test supplies admission, input and keymap bytes.
//! Stdout is a separate, bounded readback of software images for this test.
//! No image channel, login, live desktop or GPU is involved.
//!
//! Build a peer in a matching SDK checkout. Use `make build/application_colour_peer`
//! for C or `cargo build --locked -p sophia-application-client --example
//! application_colour_peer` for Rust. Run once per executable from Sophia.
//!
//! ```sh
//! SOPHIA_COLOUR_PEER=/absolute/path/to/application_colour_peer \
//!   cargo test --locked -p sophia-9p-authority --lib one_window_through_the_sdk -- --ignored
//! ```
//!
//! Expect four BGRA images in order. The first three are 32 by 24, on
//! Configure, key press and button press. The last is 40 by 30 after resize.
//! Only the control records travel over 9P.
use super::*;
use std::{
    io::{Read, Write},
    os::{fd::OwnedFd, unix::net::UnixStream},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

const TOTAL: usize = (3 * 32 * 24 + 40 * 30) * 4;

fn correct(bytes: &[u8]) -> bool {
    if bytes.len() != TOTAL {
        return false;
    }
    let mut pixels = bytes.chunks_exact(4);
    [
        (32 * 24, [0x21, 0x48, 0xa5, 255]),
        (32 * 24, [0xce, 0x85, 0x17, 255]),
        (32 * 24, [0x91, 0xbf, 0x38, 255]),
        (40 * 30, [0x91, 0xbf, 0x38, 255]),
    ]
    .into_iter()
    .all(|(count, colour)| pixels.by_ref().take(count).all(|p| p == colour))
}

fn sequence(files: &mut WindowExport, id: ConnectionId, w: WindowName) {
    let modifiers = WindowModifiers::NONE;
    assert!(files.configure(id, w, (32, 24), 120));
    assert!(files.publish_keymap(id, Arc::from(&b"map"[..])));
    files.focus(id, w, modifiers, 0).unwrap();
    for pressed in [true, false] {
        files
            .input(
                id,
                w,
                WindowInput::Key {
                    code: 57,
                    pressed,
                    repeat: false,
                    modifiers,
                },
            )
            .unwrap();
    }
    files
        .input(id, w, WindowInput::Enter { x: 4, y: 7 })
        .unwrap();
    for pressed in [true, false] {
        files
            .input(
                id,
                w,
                WindowInput::Button {
                    code: 272,
                    pressed,
                    modifiers,
                    x: 4,
                    y: 7,
                },
            )
            .unwrap();
    }
}

fn serve(mut socket: UnixStream) {
    let id = ConnectionId(1);
    let mut files = WindowExport::new();
    files
        .admit(id, admission(1), ImagePath::TestProducer)
        .unwrap();
    let mut wire = Connection::new(id, None, Limits::default());
    let mut label = None;
    let mut resized = false;
    let mut window = None;
    let start = Instant::now();
    let limit = Duration::from_secs(15);
    socket.set_read_timeout(Some(limit)).unwrap();
    socket.set_write_timeout(Some(limit)).unwrap();
    let mut buf = [0; 8192];
    loop {
        let n = socket.read(&mut buf).unwrap();
        if n == 0 {
            break;
        }
        assert!(start.elapsed() < limit);
        files.set_time(start.elapsed().as_micros() as u64);
        files.expire();
        assert_eq!(wire.receive(&mut files, &buf[..n]).unwrap(), n);
        let client = &files.clients[&id];
        if window.is_none()
            && let Some(&w) = client.windows.keys().next()
        {
            sequence(&mut files, id, w);
            window = Some(w);
        }
        if let Some(w) = window {
            if label.is_none() {
                label = files.take_label(id, w)
            }
            // Focus has been delivered when the peer pins its map.
            // An earlier resize would replace the still-unread Configure.
            if !resized && files.clients[&id].keymap_pin.is_some() {
                assert!(files.configure(id, w, (40, 30), 120));
                assert!(files.request_close(id, w));
                resized = true;
            }
        }
        wire.retry_waiting(&mut files).unwrap();
        let bytes = wire.output();
        socket.write_all(bytes).unwrap();
        wire.sent(bytes.len());
    }
    let label = label.expect("application label");
    assert_eq!(
        (label.class.as_str(), label.title.as_str()),
        ("colour", "DEMO")
    );
    assert!(resized);
    let client = &files.clients[&id];
    assert_eq!(client.places(), 0);
    assert_eq!(client.app_serial, 2);
    assert!(client.ended[&window.unwrap()].is_none());
    wire.close(&mut files);
}

#[test]
#[ignore = "set SOPHIA_COLOUR_PEER to either SDK's application_colour_peer"]
fn one_window_through_the_sdk() {
    let path = std::env::var_os("SOPHIA_COLOUR_PEER").expect("SDK peer path");
    let (host, peer) = UnixStream::pair().unwrap();
    let mut child = Command::new(path)
        .env_clear()
        .stdin(Stdio::from(OwnedFd::from(peer)))
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let stdout = child.stdout.take().unwrap();
    let reader = std::thread::spawn(move || {
        let mut bytes = Vec::with_capacity(TOTAL);
        stdout
            .take((TOTAL + 1) as u64)
            .read_to_end(&mut bytes)
            .unwrap();
        bytes
    });
    serve(host);
    assert!(child.wait().unwrap().success());
    let mut bytes = reader.join().unwrap();
    assert!(correct(&bytes));
    // The same oracle must reject one wrong byte in each of the four images.
    for start in [0, 32 * 24 * 4, 2 * 32 * 24 * 4, 3 * 32 * 24 * 4] {
        bytes[start] ^= 1;
        assert!(!correct(&bytes));
        bytes[start] ^= 1;
    }
}
