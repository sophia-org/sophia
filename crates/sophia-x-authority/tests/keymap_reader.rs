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
        Self::with_options(name, layout, "")
    }

    fn with_options(name: &str, layout: &str, options: &str) -> Self {
        let directory =
            std::env::temp_dir().join(format!("sophia-keymap-{}-{name}", std::process::id()));
        std::fs::create_dir(&directory).unwrap();
        compile(&directory.join("probe"));
        let socket = directory.join("x");
        let keymap = XkbRmlvoConfig {
            layout: layout.to_owned(),
            options: options.to_owned(),
            ..XkbRmlvoConfig::default()
        };
        let (ack, _) = mpsc::sync_channel(1);
        let (delivered, _) = mpsc::channel();
        let broker =
            XServerFrontendRouteBroker::with_control_and_input_delivery_senders_and_xkb_config(
                NonZeroUsize::new(16).unwrap(),
                ack,
                delivered,
                keymap.clone(),
            )
            .unwrap();
        let input = broker.routed_input_sender();
        let (transactions, observed) = mpsc::sync_channel(128);
        let (stop, stopped) = mpsc::sync_channel(1);
        let config = XServerFrontendConfig::new(&socket, NamespaceId::from_raw(386))
            .unwrap()
            .with_xkb_config(keymap)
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
    fn watch(&mut self, arguments: &[&str]) -> Watcher {
        let mut client = self
            .probe(arguments)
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
        .args([
            "--cflags",
            "--libs",
            "x11",
            "x11-xcb",
            "xkbcommon-x11",
            "xi",
        ])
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
    let client = desktop.watch(&["watch"]);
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
    // A row too narrow for its repeated group is not read as new groups, which
    // every key of one group would repeat.
    let desktop = Desktop::new("unchanged", "us");
    let row = "less greater less greater bar brokenbar bar";
    let mut arguments = vec!["core", "94"];
    arguments.extend(row.split(' '));
    assert_eq!(desktop.reads(&arguments), row);
    assert_eq!(desktop.reads(&["core", "9"]), "Escape NoSymbol Escape");
}

/// The layout is the seat's: chosen in the launcher, or while another client
/// had the focus, it is told before the key that needs it.
#[test]
fn a_layout_chosen_elsewhere_is_announced_before_the_key() {
    let mut desktop = Desktop::new("elsewhere", "us,de");
    let client = desktop.watch(&["watch"]);
    desktop.key(&client, 13, true, 1);
    assert_eq!(client.hears(), notify("90", 0, 1, 0, 0));
    assert_eq!(client.hears(), "press key=21 state=2000");
    desktop.key(&client, 13, false, 1);
    // Told once: the next key comes alone.
    desktop.key(&client, 13, true, 1);
    assert_eq!(client.hears(), "press key=21 state=2000");
    desktop.key(&client, 13, false, 0);
    assert_eq!(client.hears(), notify("90", 0, 0, 0, 0));
}

/// A key that changes only the group is told after that key, which still
/// belongs to the old one.
#[test]
fn a_layout_key_is_announced_after_itself() {
    let mut desktop = Desktop::with_options("toggle", "us,de", "grp:toggle");
    let client = desktop.watch(&["watch"]);
    desktop.key(&client, 100, true, 0);
    assert_eq!(client.hears(), "press key=108 state=0");
    assert_eq!(client.hears(), notify("90", 0, 1, 108, 2));
}

/// The XI2 copy of a key is written in the old state too, and carries it.
#[test]
fn an_xi2_client_reads_the_group_and_the_same_order() {
    let mut desktop = Desktop::with_options("xi", "us,de", "grp:toggle");
    let client = desktop.watch(&["watch", "xi"]);
    desktop.key(&client, 100, true, 0);
    assert_eq!(
        client.hears(),
        "xi press key=108 mods=0 group=0 locked_group=0"
    );
    assert_eq!(client.hears(), notify("90", 0, 1, 108, 2));
    desktop.key(&client, 100, false, 1);
    desktop.key(&client, 30, true, 1);
    assert_eq!(
        client.hears(),
        "xi press key=38 mods=0 group=1 locked_group=1"
    );
}

#[test]
fn every_state_query_names_the_group_and_no_client_changes_it() {
    let mut desktop = Desktop::new("queries", "us,de");
    let client = desktop.watch(&["watch"]);
    let state = |mods, group| {
        format!(
            "xkb mods={mods} group={group} base_group=0 latched_group=0 locked_group={group} \
             lookup={mods} core={}{mods:0>3} xi mods={mods} group={group} locked_group={group}",
            group * 2
        )
    };
    assert_eq!(
        desktop.reads(&["state"]),
        state(0, 0).replace("core=0000", "core=0")
    );
    desktop.key(&client, 42, true, 1);
    assert_eq!(client.hears(), notify("90", 0, 1, 0, 0));
    assert_eq!(client.hears(), "press key=50 state=2000");
    assert_eq!(client.hears(), notify("1", 1, 1, 50, 2));
    assert_eq!(desktop.reads(&["state"]), state(1, 1));
    // The group the seat is on is satisfied, the other one is refused, and one
    // the keymap has not got is out of range.
    assert_eq!(desktop.reads(&["lock", "1"]), "");
    assert_eq!(desktop.reads(&["lock", "0"]), "error 17");
    assert_eq!(desktop.reads(&["lock", "2"]), "error 2");
    assert_eq!(desktop.reads(&["state"]), state(1, 1));
}

fn notify(changed: &str, mods: u8, group: u8, key: u8, event: u8) -> String {
    format!(
        "notify changed={changed} mods={mods} group={group} base_group=0 latched_group=0 \
         locked_group={group} buttons=0 key={key} event={event}"
    )
}

/// Who hears a key: each line is what Xvfb 21.1 sends for the same windows,
/// selections and grab. The second round shows that nothing else was sent, and
/// that no key a client did not select holds up the next one.
#[test]
fn a_key_reaches_a_client_once_and_as_a_real_server_sends_it() {
    let mut wrong = Vec::new();
    for (parent, child, grab, press, release) in [
        (
            "-",
            "pr",
            "",
            "core press 38 on child",
            "core release 38 on child",
        ),
        (
            "-",
            "PR",
            "",
            "xi press 38 on child",
            "xi release 38 on child",
        ),
        (
            "-",
            "PRpr",
            "",
            "xi press 38 on child",
            "xi release 38 on child",
        ),
        ("-", "P", "", "xi press 38 on child", ""),
        ("-", "R", "", "", "xi release 38 on child"),
        (
            "-",
            "Pr",
            "",
            "xi press 38 on child",
            "core release 38 on child",
        ),
        (
            "-",
            "pR",
            "",
            "core press 38 on child",
            "xi release 38 on child",
        ),
        (
            "PR",
            "pr",
            "",
            "core press 38 on child",
            "core release 38 on child",
        ),
        (
            "pr",
            "PR",
            "",
            "xi press 38 on child",
            "xi release 38 on child",
        ),
        (
            "-",
            "-",
            "K",
            "core press 38 on child",
            "core release 38 on child",
        ),
        (
            "-",
            "PR",
            "K",
            "core press 38 on child",
            "core release 38 on child",
        ),
        (
            "-",
            "PR",
            "B",
            "core press 38 on child",
            "core release 38 on child",
        ),
        (
            "-",
            "PR",
            "Ko",
            "core press 38 on child",
            "xi release 38 on child",
        ),
        (
            "-",
            "PR",
            "Bo",
            "xi press 38 on child",
            "xi release 38 on child",
        ),
        (
            "-",
            "P",
            "Bo",
            "xi press 38 on child",
            "core release 38 on child",
        ),
        ("pr", "-", "", "", ""),
        ("PR", "-", "", "", ""),
        ("-", "-", "DP", "xi press 38 on child", ""),
        ("-", "-", "DR", "", "xi release 38 on child"),
        ("-", "PR", "D", "", ""),
        ("-", "PR", "DP", "xi press 38 on child", ""),
        (
            "-",
            "pr",
            "DPR",
            "xi press 38 on child",
            "xi release 38 on child",
        ),
        (
            "-",
            "pr",
            "DoP",
            "core press 38 on child",
            "core release 38 on child",
        ),
        (
            "-",
            "P",
            "DoPR",
            "xi press 38 on child",
            "xi release 38 on child",
        ),
        (
            "-",
            "R",
            "DoP",
            "xi press 38 on child",
            "xi release 38 on child",
        ),
        ("-", "PR", "G", "xi press 38 on child", ""),
        (
            "-",
            "pr",
            "GR",
            "xi press 38 on child",
            "xi release 38 on child",
        ),
        (
            "-",
            "pr",
            "Go",
            "xi press 38 on child",
            "core release 38 on child",
        ),
        ("-", "-", "GoP", "xi press 38 on child", ""),
    ] {
        let mut desktop = Desktop::new("keys", "us");
        let client = desktop.watch(&["keys", parent, child, grab]);
        assert_eq!(client.hears(), "ready");
        // Twice, so that whatever came of the first round is seen.
        let wanted: Vec<_> = [press, release, press, release]
            .into_iter()
            .filter(|line| !line.is_empty())
            .collect();
        for _ in 0..2 {
            desktop.key(&client, 30, true, 0);
            desktop.key(&client, 30, false, 0);
        }
        let mut heard = Vec::new();
        while heard.len() < wanted.len() {
            let Ok(line) = client.lines.recv_timeout(Duration::from_secs(1)) else {
                break;
            };
            heard.push(line);
        }
        heard.extend(client.lines.recv_timeout(Duration::from_millis(100)));
        if heard != wanted {
            wrong.push(format!("{parent} {child} {grab}: {heard:?}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
