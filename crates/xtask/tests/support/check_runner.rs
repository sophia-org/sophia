#![cfg(all(test, unix))]

use super::CheckRunner;
use std::{fs, os::unix::fs::PermissionsExt};

#[test]
fn the_runner_survives_replacing_the_build_output_and_cleans_up() {
    let source = std::env::temp_dir().join(format!("xtask-check-{}", std::process::id()));
    fs::create_dir(&source).unwrap();
    let exe = source.join("xtask");
    fs::write(&exe, b"first").unwrap();
    fs::set_permissions(&exe, fs::Permissions::from_mode(0o700)).unwrap();
    let runner = CheckRunner::copy(&exe).unwrap();
    let directory = runner.0.parent().unwrap().to_owned();
    assert_eq!(
        fs::metadata(&directory).unwrap().permissions().mode() & 0o777,
        0o700
    );
    fs::remove_file(&exe).unwrap();
    fs::write(&exe, b"second").unwrap();
    assert!(runner.0.is_absolute());
    assert_ne!(
        fs::metadata(&runner.0).unwrap().permissions().mode() & 0o100,
        0
    );
    assert_eq!(fs::read(&runner.0).unwrap(), b"first");
    drop(runner);
    assert!(!directory.exists());
    assert_eq!(fs::read(&exe).unwrap(), b"second");
    fs::remove_file(exe).unwrap();
    fs::remove_dir(source).unwrap();
}
