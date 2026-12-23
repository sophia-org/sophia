//! Build the disposable agent and its witnesses together. Never replace an installation.
use crate::check::command;
use std::fs;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const USAGE: &str =
    "agent-kit --build NEW_DIR | agent-kit [--compare INSTALLED] -- PROGRAM [ARG ...]";

pub fn run(repo: &Path, args: &[String], mut report: impl FnMut(&str)) -> Result<(), String> {
    let (baseline, probe) = match args {
        [help] if help == "--help" => {
            report(USAGE);
            return Ok(());
        }
        [build, path] if build == "--build" => return build_kit(repo, Path::new(path)),
        [sep, probe @ ..] if sep == "--" => (None, probe),
        [compare, kit, sep, probe @ ..] if compare == "--compare" && sep == "--" => {
            let path = Path::new(kit)
                .canonicalize()
                .map_err(|e| format!("{kit}: {e}"))?;
            if !path.join("disposable_agent.py").is_file() {
                return Err("missing installed disposable_agent.py".into());
            }
            (Some(path), probe)
        }
        _ => return Err(USAGE.into()),
    };
    if probe.is_empty() {
        return Err(USAGE.into());
    }
    let dir = std::env::temp_dir().join(format!("sophia-agent-{}", std::process::id()));
    build_kit(repo, &dir)?;
    let result = compare(baseline.as_deref(), &dir, probe, report);
    remove(&dir)?;
    result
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
    probe: &[String],
    mut report: impl FnMut(&str),
) -> Result<(), String> {
    let mut passed = true;
    for (name, kit) in [("installed", baseline), ("checkout", Some(checkout))] {
        let Some(kit) = kit else { continue };
        report(&format!("agent-kit {name} {}", kit.display()));
        let status = Command::new("timeout")
            .args(["-k", "3s", "180s"])
            .args(probe)
            .env("SOPHIA_OPERATOR_KIT", kit)
            .env("SOPHIA_OPERATOR_BUILD", name)
            .env_remove("SOPHIA_CONTROL_SOCKET")
            .env_remove("SOPHIA_WM_INSPECT_SOCKET")
            .env_remove("DISPLAY")
            .env_remove("WAYLAND_DISPLAY")
            .stdin(Stdio::null())
            .status()
            .map_err(|e| format!("start {name} probe: {e}"))?;
        report(&format!("agent-kit {name} {status}"));
        passed &= status.success();
    }
    if !passed {
        return Err("disposable probe failed".into());
    }
    Ok(())
}

#[path = "../tests/support/agent_kit.rs"]
mod tests;
