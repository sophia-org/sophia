use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::time::{Duration, Instant};

/// A raw-socket client: GTK's trapped GetGeometry probe of None, an XI1
/// request this server declines, then a round trip so both are answered.
const ERRORS_CLIENT: &str = r#"import os, socket, struct

def padded(data):
    return data + b"\0" * (-len(data) % 4)

with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as connection:
    connection.settimeout(5)
    connection.connect("/tmp/.X11-unix/X" + os.environ["DISPLAY"][1:])

    def receive(length):
        data = b""
        while len(data) < length:
            chunk = connection.recv(length - len(data))
            assert chunk, "X connection closed"
            data += chunk
        return data

    def reply():
        while True:
            packet = receive(32)
            if packet[0] == 1:
                return packet + receive(struct.unpack_from("<I", packet, 4)[0] * 4)

    connection.sendall(struct.pack("<BBHHHHH", ord("l"), 0, 11, 0, 0, 0, 0))
    setup = receive(8)
    assert setup[0] == 1, "X setup rejected"
    receive(struct.unpack_from("<H", setup, 6)[0] * 4)

    name = b"XInputExtension"
    connection.sendall(struct.pack("<BBHHH", 98, 0, 2 + len(padded(name)) // 4, len(name), 0)
                       + padded(name))
    extension = reply()
    assert extension[8] == 1, "XInputExtension absent"
    xi = extension[9]

    connection.sendall(struct.pack("<BBHI", 14, 0, 2, 0))           # GetGeometry(None)
    connection.sendall(struct.pack("<BBHBBH", xi, 5, 2, 2, 0, 0))   # XI1 SetDeviceMode
    connection.sendall(struct.pack("<BBH", 43, 0, 1))               # GetInputFocus
    reply()
"#;

struct PrivateDir(PathBuf);

impl PrivateDir {
    fn new(label: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "sophia-refusal-pass-{label}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&path).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
        Self(path)
    }
}

impl Drop for PrivateDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn refusal_pass<I, S>(args: I) -> Output
where
    I: IntoIterator<Item = S>,
    S: AsRef<std::ffi::OsStr>,
{
    Command::new(env!("CARGO_BIN_EXE_sophia"))
        .arg("x-authority-refusal-pass")
        .args(args)
        .env_remove("WAYLAND_DISPLAY")
        .output()
        .unwrap()
}

fn report_lines(output: &Output) -> Vec<String> {
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success(),
        "{stdout}{}",
        String::from_utf8_lossy(&output.stderr)
    );
    stdout
        .lines()
        .filter(|line| line.starts_with("x-authority-refusal-pass"))
        .map(str::to_owned)
        .collect()
}

/// Every error is counted and the client runs on past them. The words after
/// `--` name other commands and an option, and stay the client's argv.
#[test]
fn refusal_pass_counts_every_error_without_ending_the_client() {
    let output = refusal_pass([
        "--seconds",
        "10",
        "--",
        "python3",
        "-I",
        "-B",
        "-c",
        ERRORS_CLIENT,
        "capture",
        "x-authority-browser-smoke",
        "--seconds",
        "0",
    ]);
    let lines = report_lines(&output);
    let [refused, summary] = lines.as_slice() else {
        panic!("{lines:?}");
    };
    assert_eq!(
        refused,
        "x-authority-refusal-pass error major=135 minor=5 code=17 count=1"
    );
    assert!(
        summary.contains(
            " render_node=false client_status=exit status: 0 unexpected_errors=1 declined=1 expected_errors=1"
        ),
        "{summary}"
    );
}

/// A leader that exits early ends the pass, and the helper it left running
/// in its process group is ended with it.
#[test]
fn an_early_exit_leader_does_not_leave_its_helper_running() {
    let dir = PrivateDir::new("helper");
    let pid_file = dir.0.join("helper.pid");
    let started = Instant::now();
    let output = refusal_pass([
        "--seconds".as_ref(),
        "60".as_ref(),
        "--".as_ref(),
        "python3".as_ref(),
        "-I".as_ref(),
        "-B".as_ref(),
        "-c".as_ref(),
        std::ffi::OsStr::new(
            "import subprocess, sys\n\
             helper = subprocess.Popen(['sleep', '300'])\n\
             open(sys.argv[1], 'w').write(str(helper.pid))\n",
        ),
        pid_file.as_os_str(),
    ]);
    let lines = report_lines(&output);
    assert!(started.elapsed() < Duration::from_secs(30), "{lines:?}");
    assert!(
        lines
            .last()
            .is_some_and(|summary| summary.contains(" client_status=exit status: 0 ")),
        "{lines:?}"
    );
    let helper = std::fs::read_to_string(&pid_file).unwrap();
    let stat = PathBuf::from(format!("/proc/{}/stat", helper.trim()));
    // Reparented, a killed helper may wait briefly as a zombie to be reaped.
    let gone_by = Instant::now() + Duration::from_secs(2);
    let alive = loop {
        let alive = std::fs::read_to_string(&stat).is_ok_and(|stat| {
            stat.rsplit_once(") ")
                .is_some_and(|(_, rest)| !rest.starts_with('Z'))
        });
        if !alive || Instant::now() >= gone_by {
            break alive;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    assert!(!alive, "helper {} outlived the pass", helper.trim());
}

/// A run length with no deadline is refused before any client starts.
#[test]
fn an_unrepresentable_run_length_is_refused_before_spawning() {
    let dir = PrivateDir::new("seconds");
    let marker = dir.0.join("spawned");
    for seconds in ["0", "18446744073709551615"] {
        let output = refusal_pass([
            "--seconds".as_ref(),
            seconds.as_ref(),
            "--".as_ref(),
            "python3".as_ref(),
            "-I".as_ref(),
            "-c".as_ref(),
            std::ffi::OsStr::new("import sys; open(sys.argv[1], 'w')"),
            marker.as_os_str(),
        ]);
        assert!(!output.status.success(), "--seconds {seconds} was accepted");
        assert!(!marker.exists(), "--seconds {seconds} spawned the client");
    }
}

/// A display number whose socket path does not exist yet.
struct FreeDisplay {
    display: String,
    path: PathBuf,
}

impl FreeDisplay {
    fn new(salt: u32) -> Self {
        std::fs::create_dir_all("/tmp/.X11-unix").unwrap();
        let mut number = 20_000 + (std::process::id() % 5_000) * 4 + salt;
        loop {
            let path = PathBuf::from(format!("/tmp/.X11-unix/X{number}"));
            if std::fs::symlink_metadata(&path).is_err() {
                return Self {
                    display: format!(":{number}"),
                    path,
                };
            }
            number += 20_000;
        }
    }
}

/// A path this test created, removed again when the test ends.
struct CreatedPath<'a>(&'a std::path::Path);

impl Drop for CreatedPath<'_> {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(self.0);
    }
}

/// Runs the pass on `display` with a client that would leave a marker.
fn pass_on(display: &FreeDisplay, marker: &std::path::Path) -> Output {
    refusal_pass([
        "--seconds".as_ref(),
        "10".as_ref(),
        "--display".as_ref(),
        display.display.as_ref(),
        "--".as_ref(),
        "python3".as_ref(),
        "-I".as_ref(),
        "-c".as_ref(),
        std::ffi::OsStr::new("import sys; open(sys.argv[1], 'w')"),
        marker.as_os_str(),
    ])
}

/// The pass owns its socket or does nothing: a regular file at the path and
/// a live listener's socket are both refused before any client starts, and
/// both are left as they were.
#[test]
fn an_occupied_display_path_is_left_alone_and_no_client_starts() {
    let dir = PrivateDir::new("collision");
    let marker = dir.0.join("spawned");

    let file = FreeDisplay::new(1);
    std::io::Write::write_all(
        &mut std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&file.path)
            .unwrap(),
        b"sentinel",
    )
    .unwrap();
    let _sentinel = CreatedPath(&file.path);
    let output = pass_on(&file, &marker);
    assert!(
        !output.status.success(),
        "a regular file at {:?} was taken",
        file.path
    );
    assert!(!marker.exists(), "a client started over a regular file");
    assert_eq!(std::fs::read(&file.path).unwrap(), b"sentinel");

    let live = FreeDisplay::new(2);
    let listener = std::os::unix::net::UnixListener::bind(&live.path).unwrap();
    let _listener_path = CreatedPath(&live.path);
    let output = pass_on(&live, &marker);
    assert!(
        !output.status.success(),
        "a live listener at {:?} was displaced",
        live.path
    );
    assert!(!marker.exists(), "a client started over a live listener");
    let _connection = std::os::unix::net::UnixStream::connect(&live.path).unwrap();
    listener.set_nonblocking(true).unwrap();
    assert!(listener.accept().is_ok(), "the live listener lost its path");
}

/// A client that cannot start ends the pass with an error, and the socket the
/// pass owned is gone afterwards.
#[test]
fn a_missing_client_leaves_no_socket() {
    let display = FreeDisplay::new(3);
    let output = refusal_pass([
        "--seconds",
        "10",
        "--display",
        &display.display,
        "--",
        "/nonexistent/sophia-refusal-pass-client",
    ]);
    assert!(!output.status.success());
    assert!(
        std::fs::symlink_metadata(&display.path).is_err(),
        "{:?} was left behind",
        display.path
    );
}
