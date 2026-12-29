//! Bundle Sophia's C fixture so the same test can run in a guest without a compiler.
use std::{env, path::PathBuf, process::Command};

fn main() {
    let binary = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("launch-probe");
    let source = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../crates/sophia-runtime/tests/support/launch_channel_probe.c"
    );
    println!("cargo::rerun-if-changed={source}");
    println!("cargo::rerun-if-changed=wm.c");
    println!("cargo::rerun-if-env-changed=CC");
    assert!(
        Command::new(env::var_os("CC").unwrap_or_else(|| "cc".into()))
            .args([
                "-std=c11",
                "-Wall",
                "-Wextra",
                "-Werror",
                "-O2",
                "-DSOPHIA_PROBE_NO_PROCFS",
                "-DSOPHIA_PROBE_SINGLE_PROCESS"
            ])
            .arg(source)
            .arg("wm.c")
            .arg("-o")
            .arg(&binary)
            .status()
            .unwrap()
            .success()
    );
}
