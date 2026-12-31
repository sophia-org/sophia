#![cfg(feature = "native-session-base")]
//! A whole session whose window manager crashes after each accepted
//! configuration (t527): Session stops restarting it, the desktop goes on, and
//! `sophia msg` brings it back and logs out.
#[path = "../../sophia-session/tests/support/c_sdk_process.rs"]
#[allow(dead_code)]
mod process;

use std::os::unix::fs::PermissionsExt;
use std::process::Command;
use std::time::Duration;

const PROGRAM: &str = include_str!("support/window_without_manager.py");

#[test]
#[ignore = "runs a supervised window manager in a Linux namespace; tools/check_control_protocol.sh --live-owner"]
fn a_window_manager_that_keeps_crashing_is_stopped_and_comes_back_when_asked() {
    let scratch = process::Scratch::new();
    let root = scratch.0.as_path();
    let modules = ["nine_p", "wm_files", "wm_session", "launch_auth"];
    let window_manager = process::compile(root, &modules, "live_control_peer.c");
    let write = |name: &str, contents: &str| {
        let path = root.join(name);
        std::fs::write(&path, contents).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        path
    };
    let core = write("core.kdl", "schema 2\n");
    let profile = write(
        "desktop.kdl",
        "schema 1\nshell { enabled #false; }\nsession { control \"host-admin\"; startup \"program\"; }\n",
    );
    let program = write("program.py", PROGRAM);
    // A window manager starts only through the login service. Here that can let
    // nobody in: PAM's `other` refuses, and its helper always fails.
    let sophia = std::path::Path::new(env!("CARGO_BIN_EXE_sophia"));
    let login_service = sophia.with_file_name("sophia-factotum");
    assert!(login_service.exists(), "cargo build -p sophia-factotum");
    // One log, in the order in which it was written.
    let mut command = Command::new("/bin/sh");
    command
        .args([
            "-c",
            "LOGNAME=nobody XDG_RUNTIME_DIR=$HOME exec \"$@\" >&2",
            "sh",
        ])
        .arg(sophia)
        .args(["session", "run", "--session-mode=normal", "--no-input"])
        .args(["--wm-interface=sophia_wm_v1", "--wm-transport=9p2000.L"])
        .arg(format!("--wm-process={}", window_manager.display()))
        .arg("--wm-process-arg=--crash")
        .arg(format!("--factotum-agent={}", login_service.display()))
        .args([
            "--factotum-pam-helper=/usr/bin/false",
            "--factotum-pam-service=other",
        ])
        .arg("--session-app=program=/usr/bin/python3")
        .arg(format!("--session-app-arg=program={}", program.display()))
        .arg(format!("--session-app-arg=program={}", sophia.display()))
        .arg("--session-action-app=terminal=program")
        .arg("--max-runtime-ms=30000")
        .arg(format!("--config={}", core.display()))
        .arg(format!("--desktop-profile={}", profile.display()))
        .arg(format!("--display=:{}", 30000 + std::process::id() % 10000));
    let (status, log) =
        process::Process::spawn(&mut command, root, "session").wait(Duration::from_secs(40));
    assert!(status.success(), "{log}");
    let count = |text: &str| log.matches(text).count();
    assert_eq!(count("program: finished"), 1, "{log}");
    // Three restarts after the first start, and the one that was asked for.
    assert_eq!(count(" status=restarted "), 4, "{log}");
    assert_eq!(count("failure_code=wm_stopped restarts=3 "), 1, "{log}");
    assert_eq!(
        count("sophia_live_session_cleanup schema=1 status=clean"),
        1,
        "{log}"
    );
}
