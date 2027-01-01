//! Build the disposable agent and its witnesses together. Never replace an installation.
use crate::check::command;
use serde::Deserialize;
use sophia_protocol::inspection::{
    INSPECTION_MAX_SNAPSHOT_BYTES, InspectionSnapshotRecord, InspectionState, InspectionWire,
    encode_inspection_snapshot,
};
use std::fs;
use std::io::{Read, Write};
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

mod bar_matrix;
mod guest;

const USAGE: &str =
    "agent-kit [--compare INSTALLED] [-- PROGRAM [ARG ...]] | agent-kit --build NEW_DIR
For the default inspection set SOPHIA_OPERATOR_WM to a trusted absolute executable
path and SOPHIA_OPERATOR_LAYOUT to its layout name. Only inspect is granted.

Disposable Linux KVM checks with trusted absolute client paths:
  agent-kit --bar CLIENT WIDTHxHEIGHT WIDTHxHEIGHT horizontal|vertical
  agent-kit --bar-matrix fixed|layout|change|loss|move|lock|mirror|pressure|capacity|unplug PROFILE CLIENT_C CLIENT_RUST WIDTHxHEIGHT WIDTHxHEIGHT horizontal|vertical
  agent-kit --native-windows COLOUR_C COLOUR_RS
At revision 22, use base or pointer for any scenario except loss.
At revision 20, use legacy, legacy-off or legacy-host for fixed or loss. Loss needs even dimensions for output 2.
For layout, change and unplug, give even dimensions for output 2. Layout and unplug need at least 400x288 there.
For move, give two different output sizes.";

enum Probe<'a> {
    Inspect { wm: PathBuf, layout: String },
    Custom(&'a [String]),
}

fn probe(args: &[String]) -> Result<Probe<'_>, String> {
    match args {
        [] => {
            let wm = std::env::var_os("SOPHIA_OPERATOR_WM")
                .map(PathBuf::from)
                .filter(|p| p.is_absolute() && p.is_file())
                .ok_or_else(|| format!("missing or invalid SOPHIA_OPERATOR_WM\n{USAGE}"))?;
            let layout = std::env::var("SOPHIA_OPERATOR_LAYOUT")
                .ok()
                .filter(|s| {
                    (1..=64).contains(&s.len())
                        && s.bytes()
                            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
                })
                .ok_or_else(|| format!("missing or invalid SOPHIA_OPERATOR_LAYOUT\n{USAGE}"))?;
            Ok(Probe::Inspect { wm, layout })
        }
        [sep, program @ ..] if sep == "--" && !program.is_empty() => Ok(Probe::Custom(program)),
        _ => Err(USAGE.into()),
    }
}

pub fn run(
    repo: &Path,
    args: &[String],
    mut report: impl FnMut(&str),
) -> Result<Vec<String>, String> {
    let (baseline, rest) = match args {
        [flag, ..] if matches!(flag.as_str(), "--bar" | "--bar-matrix" | "--native-windows") => {
            return guest::run(repo, args, report).map(|receipt| vec![receipt]);
        }
        [help] if help == "--help" => {
            report(USAGE);
            return Ok(Vec::new());
        }
        [build, path] if build == "--build" => {
            build_kit(repo, Path::new(path))?;
            return Ok(Vec::new());
        }
        [compare, kit, rest @ ..] if compare == "--compare" => {
            let path = Path::new(kit)
                .canonicalize()
                .map_err(|e| format!("{kit}: {e}"))?;
            if !path.join("disposable_agent.py").is_file() {
                return Err("missing installed disposable_agent.py".into());
            }
            (Some(path), rest)
        }
        _ => (None, args),
    };
    let probe = probe(rest)?;
    let dir = std::env::temp_dir().join(format!("sophia-agent-{}", std::process::id()));
    build_kit(repo, &dir)?;
    let result = compare(baseline.as_deref(), &dir, &probe, report);
    remove(&dir)?;
    result.map(|()| Vec::new())
}

fn remove(dir: &Path) -> Result<(), String> {
    fs::remove_dir_all(dir).map_err(|e| format!("remove {}: {e}", dir.display()))
}

fn build_kit(repo: &Path, dir: &Path) -> Result<(), String> {
    let target = std::env::var_os("CARGO_TARGET_DIR").ok_or("run under cargo-slot sophia")?;
    fs::DirBuilder::new()
        .mode(0o700)
        .create(dir)
        .map_err(|e| format!("create {}: {e}", dir.display()))?;
    let result = install(repo, dir, &PathBuf::from(target).join("debug"));
    if result.is_err() {
        remove(dir)?;
    }
    result
}

fn install(repo: &Path, dir: &Path, debug: &Path) -> Result<(), String> {
    // Build the ordinary CLI separately so it never acquires operator-trial.
    command(
        repo,
        "cargo",
        &[
            "build",
            "--offline",
            "--locked",
            "--features",
            "sophia-cli/native-session",
            "-p",
            "sophia-cli",
            "-p",
            "sophia-factotum",
            "-p",
            "sophia-factotum-pam",
        ],
    )?;
    command(
        repo,
        "cargo",
        &[
            "build",
            "--offline",
            "--locked",
            "-p",
            "sophia-session",
            "--features",
            "operator-trial",
            "--bin",
            "sophia-operator-trial",
            "--example",
            "sophia-operator-agent",
            "--example",
            "sophia-operator-native",
        ],
    )?;
    for (src, names, strip) in [
        (
            debug,
            &[
                "sophia",
                "sophia-factotum",
                "sophia-factotum-pam",
                "sophia-operator-trial",
                "examples/sophia-operator-agent",
                "examples/sophia-operator-native",
            ][..],
            true,
        ),
        (
            repo,
            &[
                "tools/disposable_agent.py",
                "tools/disposable_hold.py",
                "tools/check_operator_desktop.py",
                "tools/operator_enrollment.py",
            ][..],
            false,
        ),
    ] {
        let mut install = Command::new("install");
        if strip {
            install.arg("-s");
        }
        let status = install
            .args(["-m755", "--"])
            .args(names.iter().map(|name| src.join(name)))
            .arg(dir)
            .status()
            .map_err(|e| format!("install: {e}"))?;
        if !status.success() {
            return Err(format!("install exited with {status}"));
        }
    }
    for name in ["frame", "launch", "focus", "window"] {
        let mut cc = Command::new("cc");
        cc.args(["-std=c11", "-Wall", "-Wextra", "-Werror"])
            .arg(repo.join(format!("tools/probes/operator_{name}.c")))
            .arg("-lX11");
        if name == "window" {
            cc.arg("-lcrypto");
        }
        let status = cc
            .arg("-o")
            .arg(dir.join(format!("sophia-operator-{name}")))
            .status()
            .map_err(|e| format!("compile {name}: {e}"))?;
        if !status.success() {
            return Err(format!("compile {name} exited with {status}"));
        }
    }
    Ok(())
}

fn compare(
    baseline: Option<&Path>,
    checkout: &Path,
    probe: &Probe<'_>,
    mut report: impl FnMut(&str),
) -> Result<(), String> {
    let mut passed = true;
    for (name, kit) in [("installed", baseline), ("checkout", Some(checkout))] {
        let Some(kit) = kit else { continue };
        report(&format!("agent-kit {name} {}", kit.display()));
        let mut command = Command::new("timeout");
        disposable(&mut command)
            .args(["-k", "3s", "180s"])
            .env("SOPHIA_OPERATOR_KIT", kit)
            .env("SOPHIA_OPERATOR_BUILD", name);
        match probe {
            Probe::Custom(args) => {
                let status = command
                    .args(*args)
                    .stdin(Stdio::null())
                    .status()
                    .map_err(|e| format!("start {name} probe: {e}"))?;
                report(&format!("agent-kit {name} {status}"));
                passed &= status.success();
            }
            Probe::Inspect { wm, layout } => {
                command
                    .arg(kit.join("disposable_agent.py"))
                    .arg("--wm")
                    .arg(wm)
                    .arg("--layout")
                    .arg(layout)
                    .args(["--allow", "inspect"])
                    .env("PYTHONDONTWRITEBYTECODE", "1");
                match inspect(&mut command) {
                    Ok(summary) => report(&format!("agent-kit {name} {summary}")),
                    Err(error) => {
                        report(&format!("agent-kit {name} inspection failed: {error}"));
                        passed = false;
                    }
                }
            }
        }
    }
    if !passed {
        return Err("disposable probe failed".into());
    }
    Ok(())
}

fn disposable(command: &mut Command) -> &mut Command {
    command
        .env_remove("SOPHIA_CONTROL_SOCKET")
        .env_remove("SOPHIA_WM_INSPECT_SOCKET")
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
}

fn inspect(command: &mut Command) -> Result<String, String> {
    // The launcher reads one JSON request through EOF. Its 1 MiB inspection
    // may grow when the bridge encodes the surrounding JSON reply.
    const MAX_REPLY: u64 = 2 * INSPECTION_MAX_SNAPSHOT_BYTES as u64;
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| format!("start agent: {e}"))?;
    let sent = child
        .stdin
        .take()
        .expect("piped stdin")
        .write_all(b"{\"op\":\"inspect\"}\n");
    let mut bytes = Vec::new();
    let received = child
        .stdout
        .take()
        .expect("piped stdout")
        .take(MAX_REPLY + 1)
        .read_to_end(&mut bytes);
    let status = child.wait().map_err(|e| format!("wait for agent: {e}"))?;
    if !status.success() {
        return Err(status.to_string());
    }
    sent.map_err(|e| format!("send inspection: {e}"))?;
    if received.map_err(|e| format!("read inspection: {e}"))? as u64 > MAX_REPLY {
        return Err("oversized inspection".into());
    }
    inspection_summary(&bytes)
}

#[derive(Deserialize)]
struct Inspection {
    op: String,
    desktop: String,
    stopped: bool,
    snapshot: InspectionSnapshotRecord,
}

fn inspection_summary(bytes: &[u8]) -> Result<String, String> {
    let reply: Inspection =
        serde_json::from_slice(bytes).map_err(|_| "expected one inspection reply".to_owned())?;
    if reply.op != "inspect" || reply.desktop != "disposable" || !reply.stopped {
        return Err("expected a stopped disposable desktop".into());
    }
    // The bridge embeds the record as JSON. Check schema, identity, references
    // and size with the same protocol codec as the owner.
    encode_inspection_snapshot(&reply.snapshot).map_err(|_| "invalid inspection record")?;
    let scene = reply.snapshot.snapshot;
    if scene.wire != InspectionWire::Files
        || scene.state != InspectionState::Ready
        || scene.outputs.is_empty()
        || scene.surfaces.is_empty()
    {
        return Err("expected a ready 9P scene with outputs and surfaces".into());
    }
    Ok(format!(
        "grant=inspect desktop=disposable state=ready outputs={} surfaces={} stopped=true",
        scene.outputs.len(),
        scene.surfaces.len()
    ))
}

#[path = "../tests/support/agent_kit.rs"]
mod tests;
