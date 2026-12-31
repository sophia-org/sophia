#![cfg(all(test, unix))]

use super::layout;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

const AUDIT: &str = include_str!("../../../../tools/audit_source_layout.sh");

fn audit(root: &Path, script: &str) -> Result<(), String> {
    let path = root.join("tools/audit_source_layout.sh");
    fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
    layout(root)
}

#[test]
fn only_a_completed_scan_can_match_the_ledger() {
    // The acceptance tests count children of every thread, including this audit's shell.
    let _serial = crate::m3_acceptance::tests::PROCESS_TEST.lock().unwrap();
    let root = std::env::temp_dir().join(format!("source-layout-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    for dir in ["tools", "docs", "crates/example/src"] {
        fs::create_dir_all(root.join(dir)).unwrap();
    }
    let debt = root.join("docs/source-layout-debt.txt");
    fs::write(&debt, "").unwrap();
    fs::write(root.join("docs/source-layout-exceptions.txt"), "").unwrap();
    let source = root.join("crates/example/src/lib.rs");
    fs::write(&source, "pub fn clean() {}\n").unwrap();
    audit(&root, AUDIT).unwrap();

    // Run with no commands on PATH, then with a tool that fails on the first file.
    for setup in [
        "PATH=/dev/null",
        r#"rg() { [ "$1" = --version ] && return 0; return 2; }"#,
    ] {
        let error = audit(&root, &format!("{setup}\n{AUDIT}")).unwrap_err();
        assert!(error.contains("ripgrep"), "{error}");
    }
    assert!(audit(&root, "exit 1").is_err());
    assert!(audit(&root, "echo 'scanner unavailable' >&2").is_err());

    fs::write(&source, "#[test]\nfn misplaced() { println!(\"test\"); }\n").unwrap();
    let error = audit(&root, AUDIT).unwrap_err();
    assert!(
        error.contains("inline-tests crates/example/src/lib.rs"),
        "{error}"
    );
    assert!(
        error.contains("direct-print crates/example/src/lib.rs"),
        "{error}"
    );
    fs::write(
        &debt,
        "inline-tests crates/example/src/lib.rs\ndirect-print crates/example/src/lib.rs\n",
    )
    .unwrap();
    audit(&root, AUDIT).unwrap();
    let interrupted = "echo 'error: inline tests in crates/example/src/lib.rs' >&2
        echo 'error: direct library printing in crates/example/src/lib.rs' >&2
        exit 2";
    assert!(audit(&root, interrupted).is_err());
    fs::remove_dir_all(root).unwrap();
}
