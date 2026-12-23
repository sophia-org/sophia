//! The example scripts in `examples/scripting` against the real admin and
//! inspection services. Each case runs for Python and for Go.
//!
//! The test stands in for Session: it publishes the catalog and snapshots and
//! settles the requests. It therefore shows how the scripts behave and that the
//! two services stay available. It does not show that a real Session or window
//! manager stays responsive.

#[allow(dead_code)]
#[path = "support/shell_files_oracle/process.rs"]
mod process;
#[path = "support/admin_files.rs"]
mod support;

use process::{ChildGuard, Scratch};
use rustix::process::{Pid, Signal, kill_process};
use serde_json::Value;
use sophia_protocol::inspection::*;
use sophia_runtime::inspection::{InspectionService, PublishOutcome};
use std::ffi::OsString;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use support::*;

const DEADLINE: Duration = Duration::from_secs(10);
const COMMAND: &str = "focus next";

type Verdict = Result<(), String>;
type Case = fn(&Program) -> Verdict;

fn need(ok: bool, what: impl Into<String>) -> Verdict {
    if ok { Ok(()) } else { Err(what.into()) }
}

/// The stand-in owner. `control` is absent when the session grants no control.
struct Owner {
    control: Option<Fixture>,
    inspection: InspectionService,
    _directory: Scratch,
}

impl Owner {
    fn new(control: bool) -> Self {
        let directory = scratch("owner");
        let mut inspection = InspectionService::bind(&directory.0).unwrap();
        inspection.fence(7, None).unwrap();
        let owner = Self {
            control: control.then(Fixture::new),
            inspection,
            _directory: directory,
        };
        owner.publish(1);
        owner
    }

    fn control(&self) -> &Fixture {
        self.control.as_ref().unwrap()
    }

    fn publish(&self, scene: u64) {
        let publisher = self.inspection.publisher();
        // A reader can make one publication report loss. The owner tries again.
        until(|| {
            matches!(
                publisher.publish(view(scene), None).unwrap(),
                PublishOutcome::Published { .. } | PublishOutcome::Unchanged
            )
        });
    }

    fn start(&self, program: &Program, arguments: &[&str]) -> Script {
        let control = self.control.as_ref().map(|f| f.service.socket_path());
        self.start_with(program, arguments, control)
    }

    fn start_with(&self, program: &Program, arguments: &[&str], control: Option<&Path>) -> Script {
        let mut command = Command::new(&program.0[0]);
        command
            .args(&program.0[1..])
            .args(arguments)
            .env(
                "SOPHIA_WM_INSPECT_SOCKET",
                self.inspection.socket_path().unwrap(),
            )
            .env_remove("SOPHIA_CONTROL_SOCKET")
            .stdin(Stdio::null())
            .stdout(Stdio::piped());
        if let Some(control) = control {
            command.env("SOPHIA_CONTROL_SOCKET", control);
        }
        let mut child = command.spawn().unwrap();
        let stdout = child.stdout.take().unwrap();
        let (sender, records) = channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                let record = serde_json::from_str(&line).unwrap_or(Value::Null);
                if sender.send(record).is_err() {
                    break;
                }
            }
        });
        Script {
            child: ChildGuard(child),
            records,
        }
    }
}

fn view(scene: u64) -> InspectionSnapshot {
    let rect = InspectionRect {
        x: 0,
        y: 0,
        width: 800,
        height: 600,
    };
    InspectionSnapshot {
        session_generation: 3,
        wm_epoch: 7,
        scene_generation: scene,
        selected_capabilities: 0,
        wire: InspectionWire::Files,
        state: InspectionState::Ready,
        outputs: vec![InspectionOutput {
            id: 1,
            generation: 2,
            geometry: rect,
            work_area: rect,
            focus: None,
        }],
        surfaces: Vec::new(),
    }
}

struct Script {
    child: ChildGuard,
    records: Receiver<Value>,
}

impl Script {
    fn signal(&self, signal: Signal) {
        kill_process(Pid::from_child(&self.child.0), signal).unwrap();
    }

    /// The next record, which must have this type.
    fn next(&self, kind: &str) -> Result<Value, String> {
        let record = self
            .records
            .recv_timeout(DEADLINE)
            .map_err(|_| format!("no {kind} record"))?;
        need(
            record["type"] == kind,
            format!("expected {kind}, found {record}"),
        )?;
        Ok(record)
    }

    /// Wait for the exit, then require this status and no further record.
    fn exits(&mut self, code: i32) -> Verdict {
        let deadline = Instant::now() + DEADLINE;
        let status = loop {
            if let Some(status) = self.child.0.try_wait().unwrap() {
                break status;
            }
            need(Instant::now() < deadline, "script did not exit")?;
            std::thread::sleep(Duration::from_millis(2));
        };
        need(status.code() == Some(code), format!("exit {status}"))?;
        // The channel disconnects at end of output.
        match self.records.recv_timeout(DEADLINE) {
            Ok(record) => Err(format!("unexpected record {record}")),
            Err(RecvTimeoutError::Disconnected) => Ok(()),
            Err(RecvTimeoutError::Timeout) => Err("output did not end".into()),
        }
    }
}

fn sequence(record: &Value) -> u64 {
    record["sequence"].as_str().unwrap().parse().unwrap()
}

/// Settle one request, publish one newer scene, and require that no second
/// request ever reaches the owner.
fn workflow(program: &Program, owner: &Owner, scene: u64) -> Verdict {
    let control = owner.control();
    let mut script = owner.start(program, &["run", COMMAND]);
    let ticket = control.ticket();
    need(
        ticket.command == action() && (ticket.request, ticket.generation) == (1, 7),
        "wrong request",
    )?;
    claim(&ticket);
    owner.publish(scene);
    ticket.finish(ControlOutcome::Committed);
    let deadline = Instant::now() + DEADLINE;
    while script.child.0.try_wait().unwrap().is_none() {
        need(
            control.service.try_request().is_none(),
            "a second request reached the owner",
        )?;
        need(Instant::now() < deadline, "script did not exit")?;
        std::thread::sleep(Duration::from_millis(1));
    }
    let outcome = script.next("outcome")?;
    need(outcome["outcome"] == "committed", "wrong outcome")?;
    let observation = script.next("observation")?;
    need(observation["newer"] == true, "no newer snapshot")?;
    need(
        observation["changed"] == serde_json::json!(["scene_generation"]),
        format!("wrong difference {observation}"),
    )?;
    script.exits(0)
}

/// Without the control grant a script can look, and nothing else.
fn read_only(program: &Program) -> Verdict {
    let owner = Owner::new(false);
    let mut looking = owner.start(program, &["watch"]);
    looking.next("snapshot")?;
    looking.child.0.kill().unwrap();
    looking.child.0.wait().unwrap();
    let mut script = owner.start(program, &["run", COMMAND]);
    script.next("failed")?;
    script.exits(2)?;
    // Naming the inspection socket as the control socket gains nothing.
    let inspection = owner.inspection.socket_path().unwrap();
    let mut script = owner.start_with(program, &["run", COMMAND], Some(inspection));
    script.next("failed")?;
    script.exits(2)?;
    // Nor does a client that ignores the scripts' own checks.
    let mut raw = connect(inspection);
    need(
        errno(&call(&mut raw, &walk(2, 1, b"ctl"))) == 2,
        "inspection has a ctl file",
    )?;
    for (fid, name) in (2..).zip([b"snapshot".as_slice(), b"events", b"status", b"api"]) {
        call(&mut raw, &walk(3, fid, name));
        need(
            errno(&call(&mut raw, &open(4, fid, 1))) == 13,
            "inspection opened for writing",
        )?;
    }
    Ok(())
}

fn unlisted(program: &Program) -> Verdict {
    let owner = Owner::new(true);
    let mut script = owner.start(program, &["run", "focus previous"]);
    script.next("refused")?;
    script.exits(1)?;
    need(
        owner.control().service.try_request().is_none(),
        "an unlisted command reached the owner",
    )?;
    let mut script = owner.start(program, &["list"]);
    let command = script.next("command")?;
    need(command["name"] == COMMAND, "wrong catalog")?;
    script.exits(0)
}

fn refused(program: &Program) -> Verdict {
    let owner = Owner::new(true);
    let mut script = owner.start(program, &["run", COMMAND]);
    let ticket = owner.control().ticket();
    claim(&ticket);
    ticket.finish(ControlOutcome::Rejected);
    need(
        script.next("outcome")?["outcome"] == "rejected",
        "wrong outcome",
    )?;
    script.exits(1)
}

/// Policy settles with `committed`. Any other success is a protocol mismatch,
/// which leaves the request uncertain.
fn wrong_owner_success(program: &Program) -> Verdict {
    let owner = Owner::new(true);
    let mut script = owner.start(program, &["run", COMMAND]);
    let ticket = owner.control().ticket();
    claim(&ticket);
    ticket.finish(ControlOutcome::Completed);
    let record = script.next("uncertain")?;
    need(
        record["reason"] == "policy cannot settle a command as completed",
        format!("wrong reason {record}"),
    )?;
    script.exits(2)?;
    need(
        owner.control().service.try_request().is_none(),
        "the request was repeated",
    )
}

/// Withdraw access while a request waits, then while a watch waits.
fn revoked(program: &Program) -> Verdict {
    let mut owner = Owner::new(true);
    let control = owner.control();
    let mut script = owner.start(program, &["run", COMMAND]);
    let ticket = control.ticket();
    control.publish(8, &[script.child.0.id()]);
    script.next("uncertain")?;
    script.exits(2)?;
    until(|| ticket.cancelled());
    need(!ticket.claim(), "a revoked request can still run")?;
    need(
        control.service.try_request().is_none(),
        "the request was repeated",
    )?;

    let mut script = owner.start(program, &["watch"]);
    script.next("snapshot")?;
    owner.inspection.fence(8, None).unwrap();
    // The fence can end the read as lost history just before the connection
    // closes. Either way the script gets no new snapshot.
    let record = script.records.recv_timeout(DEADLINE).unwrap_or_default();
    if record["type"] == "gap" {
        script.next("failed")?;
    } else {
        need(
            record["type"] == "failed",
            format!("the watch went on: {record}"),
        )?;
    }
    script.exits(2)
}

/// Pause a watch until its history is gone.
fn missed_events(program: &Program) -> Verdict {
    let owner = Owner::new(true);
    let script = owner.start(program, &["watch"]);
    let first = script.next("snapshot")?;
    script.signal(Signal::STOP);
    for scene in 2..=(INSPECTION_MAX_EVENTS as u64 * 2) {
        owner.publish(scene);
    }
    script.signal(Signal::CONT);
    let mut last = sequence(&first);
    loop {
        let record = script
            .records
            .recv_timeout(DEADLINE)
            .map_err(|_| "no gap record")?;
        if record["type"] == "gap" {
            need(
                record["last_sequence"].as_str() == Some(last.to_string().as_str()),
                "gap names the wrong event",
            )?;
            break;
        }
        need(
            record["type"] == "event",
            format!("lost events were not reported: {record}"),
        )?;
        last += 1;
        need(sequence(&record) == last, "events are not contiguous")?;
    }
    let fresh = script.next("snapshot")?;
    need(
        sequence(&fresh) > last + 1,
        "the new snapshot skipped nothing",
    )?;
    owner.publish(1000);
    // The reader can make this publication report a loss of its own.
    let after = script
        .records
        .recv_timeout(DEADLINE)
        .map_err(|_| "no record after the gap")?;
    match after["type"].as_str() {
        Some("event") => need(
            sequence(&after) == sequence(&fresh) + 1,
            "the watch did not resume at the snapshot",
        ),
        Some("gap") => script.next("snapshot").map(|_| ()),
        _ => Err(format!("unexpected record {after}")),
    }
}

/// A paused reader and a killed requester leave the services to others.
fn stuck_or_killed(program: &Program) -> Verdict {
    let owner = Owner::new(true);
    let stuck = owner.start(program, &["watch"]);
    stuck.next("snapshot")?;
    stuck.signal(Signal::STOP);
    let started = Instant::now();
    for scene in 2..500 {
        owner.publish(scene);
    }
    need(
        started.elapsed() < Duration::from_secs(3),
        "a paused reader delayed the owner",
    )?;
    workflow(program, &owner, 1000)?;
    drop(stuck);

    let killed = owner.start(program, &["run", COMMAND]);
    let ticket = owner.control().ticket();
    drop(killed);
    until(|| ticket.cancelled());
    workflow(program, &owner, 1001)
}

struct Program(Vec<OsString>);

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn scratch(name: &str) -> Scratch {
    use std::os::unix::fs::DirBuilderExt;
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let path = std::env::temp_dir().join(format!(
        "sophia-scripting-{name}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&path)
        .unwrap();
    Scratch(path)
}

/// Apply one edit to a copy of a script. It must match exactly once.
fn edited(source: &str, edit: Option<(&str, &str)>) -> String {
    let Some((from, to)) = edit else {
        return source.to_owned();
    };
    assert_eq!(source.matches(from).count(), 1, "mutation target {from:?}");
    source.replace(from, to)
}

fn python(directory: &Path, name: &str, edit: Option<(&str, &str)>) -> Program {
    let source = std::fs::read_to_string(repo().join("examples/scripting/sophia_script.py"));
    let path = directory.join(format!("{name}.py"));
    std::fs::write(&path, edited(&source.unwrap(), edit)).unwrap();
    Program(vec!["python3".into(), "-B".into(), path.into()])
}

fn go(directory: &Path, name: &str, edit: Option<(&str, &str)>) -> Program {
    let module = repo().join("examples/scripting/go");
    // One reviewed pin serves the oracle and the example.
    let pin = |path: &Path| std::fs::read_to_string(path.join("go.sum")).unwrap();
    assert_eq!(pin(&module), pin(&repo().join("tools/9p-oracle")));
    let copy = directory.join(name);
    std::fs::create_dir(&copy).unwrap();
    for file in ["go.mod", "go.sum"] {
        std::fs::copy(module.join(file), copy.join(file)).unwrap();
    }
    let source = std::fs::read_to_string(module.join("main.go")).unwrap();
    std::fs::write(copy.join("main.go"), edited(&source, edit)).unwrap();
    let log = copy.join("build.log");
    let mut build = ChildGuard(
        Command::new("go")
            .args(["build", "-o", "script", "."])
            .current_dir(&copy)
            .env("GOFLAGS", "-mod=readonly")
            .env("GOPROXY", "off")
            .env("GOTOOLCHAIN", "local")
            .env("GOWORK", "off")
            // Cargo keeps this directory, so later runs reuse the Go library.
            .env(
                "GOCACHE",
                std::env::var_os("GOCACHE").unwrap_or_else(|| {
                    Path::new(env!("CARGO_TARGET_TMPDIR"))
                        .join("go-cache")
                        .into()
                }),
            )
            .stdout(Stdio::null())
            .stderr(std::fs::File::create(&log).unwrap())
            .spawn()
            .unwrap(),
    );
    let deadline = Instant::now() + Duration::from_secs(120);
    let status = loop {
        if let Some(status) = build.0.try_wait().unwrap() {
            break status;
        }
        assert!(Instant::now() < deadline, "Go build deadline");
        std::thread::sleep(Duration::from_millis(10));
    };
    let errors = std::fs::read_to_string(&log).unwrap();
    assert!(status.success(), "Go offline build failed: {errors}");
    Program(vec![copy.join("script").into()])
}

type Build = fn(&Path, &str, Option<(&str, &str)>) -> Program;

/// Run every case, then require two broken scripts to fail for their own reason.
fn check(build: Build, repeats: (&str, &str), omits_gap: (&str, &str)) {
    let directory = scratch("programs");
    let program = build(&directory.0, "script", None);
    let cases: [(&str, Case); 8] = [
        ("workflow", |p| workflow(p, &Owner::new(true), 2)),
        ("read-only", read_only),
        ("unlisted", unlisted),
        ("refused", refused),
        ("wrong owner", wrong_owner_success),
        ("revoked", revoked),
        ("missed events", missed_events),
        ("stuck or killed", stuck_or_killed),
    ];
    for (name, case) in cases {
        if let Err(reason) = case(&program) {
            panic!("{name}: {reason}");
        }
    }
    let broken = build(&directory.0, "repeats", Some(repeats));
    assert_eq!(
        workflow(&broken, &Owner::new(true), 2),
        Err("a second request reached the owner".into())
    );
    let broken = build(&directory.0, "omits-gap", Some(omits_gap));
    let reason = missed_events(&broken).unwrap_err();
    assert!(
        reason.starts_with("lost events were not reported"),
        "wrong negative: {reason}"
    );
}

#[test]
fn python_script_watches_and_acts_once() {
    check(
        python,
        (
            "        (outcome, detail) = invoke(control, ctl, connection, 1, generation, matches[0], milliseconds)\n",
            "        invoke(control, ctl, connection, 1, generation, matches[0], milliseconds)\n        (outcome, detail) = invoke(control, ctl, connection, 2, generation, matches[0], milliseconds)\n",
        ),
        ("        emit(\"gap\", last_sequence=sequence)\n", ""),
    );
}

#[test]
fn go_script_watches_and_acts_once() {
    check(
        go,
        (
            "\toutcome, detail, err := invoke(control, ctl, c, 1, matches[0])\n",
            "\tinvoke(control, ctl, c, 1, matches[0])\n\toutcome, detail, err := invoke(control, ctl, c, 2, matches[0])\n",
        ),
        (
            "\t\temit(\"gap\", object{\"last_sequence\": sequence})\n",
            "\t\t_ = sequence\n",
        ),
    );
}
