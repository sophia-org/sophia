//! What an X client makes of the served keyboard.
//!
//! `tools/probes/x11_keymap.c` runs as its own process and reads the server
//! with libX11 and xkbcommon, never with this crate's decoder. The test plays the Engine and
//! sends the keys.
#![cfg(unix)]

use sophia_protocol::{
    DeviceId, InputEventKind, NamespaceId, RoutedInputRequest, SeatId, SurfaceId, authority::*,
};
use sophia_x_authority::*;
use std::io::{BufRead, BufReader};
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

const STEP: Duration = Duration::from_secs(5);

struct Desktop {
    directory: PathBuf,
    input: XAuthorityRoutedInputSender,
    observed: mpsc::Receiver<AuthorityObservedTransactionBatch>,
    stop: mpsc::SyncSender<XServerFrontendServiceCommand>,
    server: Option<std::thread::JoinHandle<()>>,
    clients: Vec<Child>,
}

impl Desktop {
    fn new(name: &str, layout: &str) -> Self {
        let directory =
            std::env::temp_dir().join(format!("sophia-keymap-{}-{name}", std::process::id()));
        std::fs::create_dir(&directory).unwrap();
        compile(&directory.join("probe"));
        let socket = directory.join("x");
        let broker = XServerFrontendRouteBroker::new(NonZeroUsize::new(16).unwrap());
        let input = broker.routed_input_sender();
        let (transactions, observed) = mpsc::sync_channel(128);
        let (stop, stopped) = mpsc::sync_channel(1);
        let config = XServerFrontendConfig::new(&socket, NamespaceId::from_raw(386))
            .unwrap()
            .with_xkb_config(XkbRmlvoConfig {
                layout: layout.to_owned(),
                ..XkbRmlvoConfig::default()
            })
            .unwrap();
        let server = std::thread::spawn(move || {
            run_x_server_frontend_routed_until_stopped(config, transactions, broker, stopped)
                .unwrap()
        });
        let deadline = Instant::now() + STEP;
        while !socket.exists() {
            assert!(
                Instant::now() < deadline,
                "the X server never bound its socket"
            );
            std::thread::sleep(Duration::from_millis(2));
        }
        Self {
            directory,
            input,
            observed,
            stop,
            server: Some(server),
            clients: Vec::new(),
        }
    }

    fn probe(&self, arguments: &[&str]) -> Command {
        let mut probe = Command::new(self.directory.join("probe"));
        probe
            .args(arguments)
            .env_clear()
            .env("DISPLAY", self.directory.join("x"))
            .stdin(Stdio::null());
        probe
    }

    /// What a client that runs to its end printed.
    fn reads(&self, arguments: &[&str]) -> String {
        let output = self.probe(arguments).output().unwrap();
        let text = String::from_utf8(output.stdout).unwrap();
        assert!(
            output.status.success(),
            "{arguments:?}: {text}{}",
            String::from_utf8_lossy(&output.stderr)
        );
        text.trim_end().to_owned()
    }

    /// Starts a client that prints what it hears, and waits for its window.
    fn watch(&mut self) -> Watcher {
        let mut client = self
            .probe(&["watch"])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let output = client.stdout.take().unwrap();
        self.clients.push(client);
        let (heard, lines) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(output).lines().map_while(Result::ok) {
                let _ = heard.send(line);
            }
        });
        let deadline = Instant::now() + STEP;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let batch = self
                .observed
                .recv_timeout(left)
                .expect("the client's window");
            if let Some(transaction) = batch.transactions.first() {
                return Watcher {
                    surface: transaction.surface,
                    lines,
                };
            }
        }
    }

    fn key(&self, client: &Watcher, keycode: u32, pressed: bool, layout: u32) {
        self.input
            .send(AuthorityRoutedInput {
                request: RoutedInputRequest {
                    seat: SeatId::from_raw(1),
                    device: DeviceId::from_raw(1),
                    time_msec: 1,
                    target_surface: client.surface,
                    serial: 1,
                    global_position: Default::default(),
                    local_position: Default::default(),
                    kind: InputEventKind::Key { keycode, pressed },
                },
                seat_layout: Some(layout),
                route_lease: None,
                delivery: None,
                mode: AuthorityRoutedInputMode::Deliver,
                origin: AuthorityRoutedInputOrigin::Physical,
            })
            .unwrap();
    }
}

impl Drop for Desktop {
    fn drop(&mut self) {
        for client in &mut self.clients {
            let _ = client.kill();
            let _ = client.wait();
        }
        let _ = self
            .stop
            .send(XServerFrontendServiceCommand::StopAndDisconnect);
        // The server may still be publishing; a full queue would hold it.
        while self
            .server
            .as_ref()
            .is_some_and(|server| !server.is_finished())
        {
            let _ = self.observed.recv_timeout(Duration::from_millis(5));
        }
        let _ = self.server.take().map(std::thread::JoinHandle::join);
        let _ = std::fs::remove_dir_all(&self.directory);
    }
}

struct Watcher {
    surface: SurfaceId,
    lines: mpsc::Receiver<String>,
}

impl Watcher {
    fn hears(&self) -> String {
        self.lines
            .recv_timeout(STEP)
            .expect("a line from the client")
    }
}

fn compile(program: &Path) {
    let flags = Command::new("pkg-config")
        .args(["--cflags", "--libs", "x11", "x11-xcb", "xkbcommon-x11"])
        .output()
        .expect("pkg-config");
    assert!(
        flags.status.success(),
        "libX11, xkbcommon-x11 and their headers are required"
    );
    let output = Command::new(std::env::var_os("CC").unwrap_or_else(|| "cc".into()))
        .args(["-std=c11", "-Wall", "-Wextra", "-Werror"])
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tools/probes/x11_keymap.c"
        ))
        .args(String::from_utf8(flags.stdout).unwrap().split_whitespace())
        .arg("-o")
        .arg(program)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// Every field of a StateNotify lands where the protocol puts it: a modifier
/// is no layout group, and the key that changed it is named.
#[test]
fn a_modifier_change_is_announced_in_the_fields_the_protocol_names() {
    let mut desktop = Desktop::new("modifier", "us");
    let client = desktop.watch();
    desktop.key(&client, 42, true, 0);
    assert_eq!(client.hears(), "press key=50 state=0");
    assert_eq!(
        client.hears(),
        "notify changed=1 mods=1 group=0 base_group=0 latched_group=0 locked_group=0 \
         buttons=0 key=50 event=2"
    );
    desktop.key(&client, 42, false, 0);
    assert_eq!(
        client.hears(),
        "notify changed=1 mods=0 group=0 base_group=0 latched_group=0 locked_group=0 \
         buttons=0 key=50 event=3"
    );
}

/// Every key, group and modifier set gives a client the symbol xkbcommon
/// compiles for the layout, and every reply describes that one map.
fn a_client_reads_the_whole_layout(layout: &str, groups: u32) -> Desktop {
    let desktop = Desktop::new(&layout.replace(',', "-"), layout);
    let checked = groups * 256 * 248;
    assert_eq!(
        desktop.reads(&["map", layout]),
        format!("groups {groups} checked {checked} faults 0")
    );
    desktop
}

#[test]
fn a_client_reads_the_us_layout() {
    let desktop = a_client_reads_the_whole_layout("us", 1);
    assert_eq!(desktop.reads(&["key", "21", "0", "0"]), "equal");
    assert_eq!(desktop.reads(&["key", "108", "0", "0"]), "Alt_R");
}

#[test]
fn a_client_reads_level_three_of_the_german_layout() {
    let desktop = a_client_reads_the_whole_layout("de", 1);
    assert_eq!(desktop.reads(&["key", "21", "0", "0"]), "dead_acute");
    assert_eq!(desktop.reads(&["key", "24", "0x80", "0"]), "at");
    assert_eq!(desktop.reads(&["key", "108", "0", "0"]), "ISO_Level3_Shift");
}

#[test]
fn a_client_reads_both_groups_of_two_layouts() {
    let german = a_client_reads_the_whole_layout("us,de", 2);
    assert_eq!(german.reads(&["key", "21", "0", "0"]), "equal");
    assert_eq!(german.reads(&["key", "21", "0", "1"]), "dead_acute");
    assert_eq!(german.reads(&["key", "24", "0x80", "1"]), "at");
    let russian = a_client_reads_the_whole_layout("us,ru", 2);
    assert_eq!(russian.reads(&["key", "24", "0", "0"]), "q");
    assert_eq!(russian.reads(&["key", "24", "0", "1"]), "Cyrillic_shorti");
}

#[test]
fn a_client_reads_four_layouts() {
    a_client_reads_the_whole_layout("us,de,ru,fr", 4);
}

/// Rows a real X server turns into the same groups (Xvfb 21.1, key 38).
#[test]
fn a_rewritten_key_reads_the_same_through_core_and_xkb() {
    let desktop = Desktop::new("rewrite", "us");
    for (written, read) in [
        ("a", "a A a A"),
        ("a A ae", "a A ae AE"),
        ("a A a A", "a A a A"),
        ("1 exclam", "1 exclam 1 exclam"),
        ("Escape", "Escape NoSymbol Escape"),
        ("a A ae AE b B", "a A ae AE b B"),
    ] {
        let mut arguments = vec!["core", "38"];
        arguments.extend(written.split(' '));
        assert_eq!(desktop.reads(&arguments), read, "{written}");
    }
    // A row too narrow for its repeated group is not read as new groups.
    let row = "less greater less greater bar brokenbar bar";
    let mut arguments = vec!["core", "94"];
    arguments.extend(row.split(' '));
    assert_eq!(desktop.reads(&arguments), row);
}
