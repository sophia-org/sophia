#![cfg(feature = "native-session-base")]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        // Two tests can read the same clock, so the name also counts.
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let root = std::env::temp_dir().join(format!(
            "sophia-client-resources-{}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).unwrap();
        Self(root)
    }

    fn write(&self, name: &str, contents: &str) -> PathBuf {
        let path = self.0.join(name);
        fs::write(&path, contents).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        path
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A raw X client. `with_file` sends a request and the descriptor it names;
/// `answer` returns the error code of what came before, or zero.
const CLIENT: &str = r#"import os, socket, struct, time

def padded(data):
    return data + b"\0" * (-len(data) % 4)

with open(os.environ["XAUTHORITY"], "rb") as authority:
    authority.read(2)
    fields = [authority.read(struct.unpack(">H", authority.read(2))[0]) for _ in range(4)]
name, cookie = fields[2:]

def connect():
    x = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    x.settimeout(5)
    x.connect("/tmp/.X11-unix/X" + os.environ["DISPLAY"][1:])
    x.sendall(struct.pack("<BBHHHHH", ord("l"), 0, 11, 0, len(name), len(cookie), 0) + padded(name) + padded(cookie))
    setup = receive(x, 8)
    assert setup[0] == 1, "X setup rejected"
    body = receive(x, struct.unpack_from("<H", setup, 6)[0] * 4)
    vendor, formats = struct.unpack_from("<H", body, 16)[0], body[21]
    root = struct.unpack_from("<I", body, 32 + len(padded(b"x" * vendor)) + 8 * formats)[0]
    return x, struct.unpack_from("<I", body, 4)[0], root

def receive(x, length):
    data = b""
    while len(data) < length:
        chunk = x.recv(length - len(data))
        assert chunk, "X connection closed"
        data += chunk
    return data

def answer(x):
    x.sendall(struct.pack("<BBH", 43, 0, 1))
    error = 0
    while True:
        packet = receive(x, 32)
        if packet[0] == 1:
            return error
        if packet[0] == 0:
            error = error or packet[1]

def with_file(x, request, fd):
    socket.send_fds(x, [request], [fd])

def pixmap(name, drawable):
    return struct.pack("<BBHIIIHHHBB", 137, 2, 6, name, drawable, 4096, 32, 32, 128, 24, 32)

def fence(name, drawable):
    return struct.pack("<BBHIIBxxx", 137, 4, 4, drawable, name, 0)

x, base, root = connect()
buffer = os.open("/dev/null", os.O_RDWR)
"#;

/// Runs `script` as a client of a whole session without a display. Answers
/// whether the session ended normally, and all it said.
fn session_with(script: &str) -> (bool, String) {
    let fixture = Fixture::new();
    let core = fixture.write("core.kdl", "schema 2\n");
    let profile = fixture.write(
        "desktop.kdl",
        "schema 1\nshell { enabled #false; }\nsession { startup \"wire\"; }\n",
    );
    let after = "\ntime.sleep(0.5)\nassert answer(x) == 0\nanswer(connect()[0])\nprint('still_served', flush=True)\n";
    let client = fixture.write("wire.py", &format!("{CLIENT}{script}{after}"));
    static DISPLAY: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let display = 50000
        + std::process::id() % 1000 * 10
        + DISPLAY.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let output = Command::new(env!("CARGO_BIN_EXE_sophia"))
        .args([
            "session",
            "run",
            "--session-mode=normal",
            "--no-input",
            "--session-app=wire=/usr/bin/python3",
            "--session-action-app=terminal=wire",
            "--max-runtime-ms=4000",
        ])
        .arg(format!("--session-app-arg=wire={}", client.display()))
        .arg(format!("--config={}", core.display()))
        .arg(format!("--desktop-profile={}", profile.display()))
        .arg(format!("--display=:{display}"))
        .env("XDG_CONFIG_HOME", &fixture.0)
        .env("XDG_RUNTIME_DIR", &fixture.0)
        .env_remove("SOPHIA_DIAGNOSTIC_DIR")
        .env_remove("SOPHIA_DIAGNOSTIC_SESSION")
        .output()
        .unwrap();
    let said = format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    (output.status.success(), said)
}

fn assert_session_goes_on(script: &str) {
    let (success, said) = session_with(script);
    assert!(success && said.contains("still_served"), "{said}");
}

#[test]
fn a_pixmap_name_used_twice_costs_only_that_request() {
    assert_session_goes_on(
        "with_file(x, pixmap(base + 1, root), buffer)\n\
         assert answer(x) == 0\n\
         with_file(x, pixmap(base + 1, root), buffer)\n\
         assert answer(x) != 0\n",
    );
}

/// BadAlloc, for the client that asks for more than the renderer holds.
#[test]
fn more_buffers_than_the_renderer_holds_cost_only_the_last_request() {
    assert_session_goes_on(
        "errors = []\n\
         for n in range(300):\n    with_file(x, pixmap(base + 1 + n, root), buffer)\n    errors.append(answer(x))\n\
         assert errors == [0] * 256 + [11] * 44, errors\n",
    );
}

#[test]
fn more_fences_than_the_renderer_holds_cost_only_the_last_request() {
    assert_session_goes_on(
        "file = os.memfd_create('fence', os.MFD_ALLOW_SEALING)\n\
         os.ftruncate(file, 4096)\n\
         errors = []\n\
         for n in range(300):\n    with_file(x, fence(base + 1 + n, root), file)\n    errors.append(answer(x))\n\
         assert errors == [0] * 256 + [11] * 44, errors\n",
    );
}
