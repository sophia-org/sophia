#![cfg(feature = "native-session-base")]
use sophia_backend_live::NativePanelEvidence;
use sophia_session::diagnostics::{
    Capture, FrameHistory, Retention, Store, capture_line, capture_native_panel, event_text,
    executable_digest, frame_text,
};
use std::fs;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

fn until(mut check: impl FnMut() -> bool) {
    let limit = Instant::now() + Duration::from_secs(12);
    while !check() {
        assert!(
            Instant::now() < limit,
            "timed out waiting for frame witness"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn push(number: u64) {
    assert!(capture_native_panel(&NativePanelEvidence::Completion {
        output: 3,
        native_owner: 7,
        native_frame: number,
        heads: 2,
        monotonic_usec: 11,
        kernel_timestamp: true,
        missing_kernel_timestamp: false,
        drm_timestamp_monotonic: true
    }));
}

#[test]
fn no_inherited_descriptors_or_unbounded_minimal_mode() {
    for args in [
        &["_frame-witness"][..],
        &[
            "session",
            "run",
            "--session-mode=normal",
            "--native-scanout",
            "--frame-history=minimal",
        ],
        &[
            "session",
            "run",
            "--session-mode=normal",
            "--native-scanout",
            "--frame-history=flight",
            "--frame-history=full",
        ],
        &[
            "session",
            "run",
            "--session-mode=normal",
            "--native-scanout",
            "--frame-history=flight",
            "--proof",
        ],
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_sophia"))
            .args(args)
            .output()
            .unwrap();
        assert!(!output.status.success());
        assert!(output.stdout.is_empty());
    }
}

#[test]
fn owner() {
    let Some(root) = std::env::var_os("TEST_FLIGHT_ROOT") else {
        return;
    };
    let path = PathBuf::from(root);
    let mode = std::env::var("TEST_FLIGHT_MODE").unwrap();
    let history = if mode == "minimal" {
        FrameHistory::Minimal
    } else {
        FrameHistory::Flight
    };
    let capture =
        Capture::start_with_history(&path, history, Path::new(env!("CARGO_BIN_EXE_sophia")))
            .unwrap();
    assert!(capture_line(
        "sophia_live_resource_sample schema=1 rss_kib=123 secret=excluded"
    ));
    push(1);
    if mode == "kill" {
        fs::write(path.join("ready"), "").unwrap();
        until(|| path.join("continue").exists());
        for n in 2..=33000 {
            push(n);
        }
        fs::write(path.join("wrapped"), "").unwrap();
        until(|| false);
    }
    if mode == "lost" {
        let live = fs::read_to_string(path.join("flight.live")).unwrap();
        let pid = live.split_whitespace().nth(1).unwrap().parse().unwrap();
        rustix::process::kill_process(
            rustix::process::Pid::from_raw(pid).unwrap(),
            rustix::process::Signal::KILL,
        )
        .unwrap();
    }
    drop(capture);
}

#[test]
fn live_wrap_marker_sigkill_and_preservation() {
    for mode in ["kill", "normal", "lost", "minimal"] {
        let uuid = fs::read_to_string("/proc/sys/kernel/random/uuid").unwrap();
        let root = std::env::temp_dir().join(uuid.trim());
        fs::DirBuilder::new().mode(0o700).create(&root).unwrap();
        let store = Store::open(&root.join("sophia"), Retention::default()).unwrap();
        let run = store.begin("test", std::process::id(), "").unwrap();
        let dir = &run.path;
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "owner", "--nocapture"])
            .env("TEST_FLIGHT_ROOT", dir)
            .env("TEST_FLIGHT_MODE", mode)
            .spawn()
            .unwrap();
        if mode == "kill" {
            until(|| dir.join("ready").exists() || child.try_wait().unwrap().is_some());
            assert!(dir.join("ready").exists());
            let initial = frame_text(dir).unwrap();
            assert_eq!(initial.lines().count(), 1);
            let marker = store.mark(Some(&run.id), "first frame").unwrap();
            fs::write(dir.join("continue"), "").unwrap();
            until(|| dir.join("wrapped").exists());
            let tail = frame_text(dir).unwrap();
            assert_eq!(tail.lines().count(), 32000);
            assert!(tail.starts_with("1001\t"));
            assert!(tail.lines().last().unwrap().contains("native_frame=33000 "));
            child.kill().unwrap();
            assert!(!child.wait().unwrap().success());
            until(|| dir.join("flight.health").exists());
            assert_eq!(frame_text(dir).unwrap(), tail);
            for name in ["ready", "continue", "wrapped"] {
                fs::remove_file(dir.join(name)).unwrap();
            }
            let kept = store.keep(&run.id).unwrap();
            assert_eq!(
                fs::read_to_string(kept.join(format!("frames-{}.log", marker.id))).unwrap(),
                initial
            );
            assert_eq!(fs::read_to_string(kept.join("frames.log")).unwrap(), tail);
            let digest = executable_digest(&kept.join("frames.log")).unwrap();
            assert!(
                fs::read_to_string(kept.join("SHA256SUMS"))
                    .unwrap()
                    .contains(&format!("{digest}  frames.log"))
            );
            assert!(!kept.join("flight.live").exists() && !kept.join("flight.v1").exists());
            let inspected = store.inspect(&run.id, Some(&marker.id)).unwrap();
            assert!(
                inspected
                    .events
                    .iter()
                    .any(|line| line == initial.trim_end())
            );
        } else {
            assert!(child.wait().unwrap().success());
            let text = event_text(dir).unwrap();
            assert!(
                text.contains("rss_kib=123")
                    && !text.contains("excluded")
                    && !text.contains("native_frame=")
            );
            let health = fs::read_to_string(dir.join("flight.health")).unwrap();
            match mode {
                "minimal" => assert!(health.contains("status=minimal") && frame_text(dir).is_err()),
                "lost" => assert!(
                    health.contains("status=fallback")
                        && frame_text(dir).unwrap().contains("native_frame=1 ")
                ),
                _ => {
                    assert!(health.contains("status=saved"));
                    let saved = dir.join("flight.v1");
                    let mut bytes = fs::read(&saved).unwrap();
                    bytes[72] ^= 1;
                    fs::write(&saved, &bytes).unwrap();
                    assert!(frame_text(dir).is_err());
                    assert!(store.inspect(&run.id, None).unwrap().event_tail_incomplete);
                    fs::write(&saved, &bytes[..47]).unwrap();
                    assert!(frame_text(dir).is_err());
                }
            }
        }
        fs::remove_dir_all(root).unwrap();
    }
}
