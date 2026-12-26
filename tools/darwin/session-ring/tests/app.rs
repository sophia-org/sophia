//! End-to-end checks. Run with tools/darwin/run session-app-check so the
//! Session executable is built against the matching release companion.
#[path = "support/display.rs"]
mod display;
use std::{
    fs,
    os::unix::fs::{DirBuilderExt, symlink},
    path::Path,
    process::{Command, Output},
};

const SESSION: &str = env!("CARGO_BIN_EXE_sophia-darwin-ring");
const APP: &str = env!("CARGO_BIN_EXE_sophia-darwin-app");

fn read(keys: &str) -> [String; 2] {
    let result = Command::new(SESSION)
        .args(["--app-bgra", keys])
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout.len(), 2 * display::FRAME);
    let (a, b) = result.stdout.split_at(display::FRAME);
    [display::value(a).unwrap(), display::value(b).unwrap()]
}

#[test]
fn keeps_an_unfinished_operation_across_authentication() {
    assert_eq!(read("12+30=*7=/3=-21="), ["7", "77"]);
    assert_eq!(read("12+30="), ["12", "42"]);
    assert_eq!(read("8*7="), ["8", "56"]);
    assert_eq!(read("10-9="), ["10", "1"]);
    assert_eq!(read("1-6=/2="), ["-5", "-2"]);
}

#[test]
fn errors_latch_until_clear() {
    assert_eq!(read("6/0=9+C5"), ["E", "5"]);
    assert_eq!(read("123456789"), ["12345", "E"]);
    assert_eq!(read("99999999*99999999="), ["99999999", "E"]);
}

#[test]
fn accepts_equal_frames_and_both_script_bounds() {
    assert_eq!(read("00"), ["0", "0"]);
    assert_eq!(read(&"C3".repeat(32)), ["3", "3"]);
}

fn refused(result: Output) {
    assert!(!result.status.success());
    assert!(result.stdout.is_empty());
}

#[test]
fn rejects_bad_scripts_and_unsupervised_client() {
    for keys in ["", "1", "5?", "5 ", "00\n", "3π", &"0".repeat(65)] {
        refused(
            Command::new(SESSION)
                .args(["--app-bgra", keys])
                .output()
                .unwrap(),
        );
    }
    refused(
        Command::new(APP)
            .env_clear()
            .args(["--child", "/unused", "app"])
            .output()
            .unwrap(),
    );
}

#[test]
fn refuses_missing_changed_and_linked_companions() {
    let root = std::env::temp_dir().join(format!("sophia-pair-{}", std::process::id()));
    fs::DirBuilder::new().mode(0o700).create(&root).unwrap();
    let session = root.join("session");
    let companion = root.join(Path::new(APP).file_name().unwrap());
    fs::copy(SESSION, &session).unwrap();
    let run = || Command::new(&session).arg("--app").output().unwrap();
    refused(run());
    fs::write(&companion, b"not the paired image").unwrap();
    let output = run();
    assert!(String::from_utf8_lossy(&output.stderr).contains("companion digest mismatch"));
    refused(output);
    fs::remove_file(&companion).unwrap();
    symlink(APP, &companion).unwrap();
    refused(run());
    fs::remove_file(&companion).unwrap();
    fs::copy(APP, &companion).unwrap();
    assert!(run().status.success());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn rejects_a_different_staged_file_before_spawn() {
    use sophia_linux_peer::{DarwinProcess, FrameInbox};
    use std::os::unix::net::UnixStream;
    let root = format!("/tmp/sophia-session-{}", std::process::id());
    fs::DirBuilder::new().mode(0o700).create(&root).unwrap();
    let file = fs::File::create_new(format!("{root}/checked")).unwrap();
    fs::copy(APP, format!("{root}/app")).unwrap();
    let (_parent, child) = UnixStream::pair().unwrap();
    let inbox = FrameInbox::new().unwrap();
    let result = DarwinProcess::spawn_companion(&format!("{root}/role"), child, &inbox, file);
    fs::remove_dir_all(root).unwrap();
    assert!(matches!(result, Err(e) if e.kind()==std::io::ErrorKind::PermissionDenied));
}
