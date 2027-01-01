//! Snapshot checks must reject changed source, extra files and contract drift.
#[path = "../src/c_desktop_sdk.rs"]
mod c_desktop_sdk;
#[path = "../src/git_tree.rs"]
mod git_tree;
#[path = "../src/sdk_import.rs"]
mod sdk_import;

use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);
struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn pinned_source_and_contract_are_both_required() {
    let _ = sdk_import::Sdk::vendor;
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    assert!(c_desktop_sdk::run(&repo).is_ok());
    let root = Scratch(std::env::temp_dir().join(format!(
        "sophia-sdk-pin-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    )));
    let snapshot = root.0.join("vendor/c-desktop-sdk");
    std::fs::create_dir_all(&snapshot).unwrap();
    assert!(
        std::process::Command::new("cp")
            .args(["-R", "--"])
            .arg(repo.join("vendor/c-desktop-sdk/source"))
            .arg(&snapshot)
            .status()
            .unwrap()
            .success()
    );
    std::fs::copy(
        repo.join("vendor/c-desktop-sdk/manifest.json"),
        snapshot.join("manifest.json"),
    )
    .unwrap();
    std::fs::copy(
        repo.join("vendor/c-desktop-sdk/upstream.commit"),
        snapshot.join("upstream.commit"),
    )
    .unwrap();
    assert!(c_desktop_sdk::verify(&snapshot, &repo).is_ok());
    let source = snapshot.join("source");
    let header = source.join("src/sophia_9p_client.h");
    let original = std::fs::read(&header).unwrap();
    std::fs::write(&header, b"corrupt").unwrap();
    assert!(
        c_desktop_sdk::verify(&snapshot, &repo)
            .unwrap_err()
            .contains("differs from its pin")
    );
    std::fs::write(&header, &original).unwrap();
    std::fs::remove_file(&header).unwrap();
    assert!(
        c_desktop_sdk::verify(&snapshot, &repo)
            .unwrap_err()
            .contains("differs from its pin")
    );
    std::fs::write(&header, &original).unwrap();
    let mode = std::fs::metadata(&header).unwrap().permissions().mode();
    std::fs::set_permissions(&header, std::fs::Permissions::from_mode(mode | 0o100)).unwrap();
    assert!(
        c_desktop_sdk::verify(&snapshot, &repo)
            .unwrap_err()
            .contains("source tree")
    );
    std::fs::set_permissions(&header, std::fs::Permissions::from_mode(mode)).unwrap();
    let extra = source.join("extra.c");
    std::fs::write(&extra, b"unlisted").unwrap();
    assert!(
        c_desktop_sdk::verify(&snapshot, &repo)
            .unwrap_err()
            .contains("differs from its pin: extra.c")
    );
    std::fs::remove_file(&extra).unwrap();
    std::os::unix::fs::symlink("src/sophia_9p_client.h", &extra).unwrap();
    assert!(
        c_desktop_sdk::verify(&snapshot, &repo)
            .unwrap_err()
            .contains("regular files")
    );
    std::fs::remove_file(&extra).unwrap();
    let moved = snapshot.join("source-real");
    std::fs::rename(&source, &moved).unwrap();
    std::os::unix::fs::symlink(&moved, &source).unwrap();
    assert!(
        c_desktop_sdk::verify(&snapshot, &repo)
            .unwrap_err()
            .contains("must not be symlinked")
    );
    std::fs::remove_file(&source).unwrap();
    std::fs::rename(&moved, &source).unwrap();

    let manifest_path = snapshot.join("manifest.json");
    let manifest_bytes = std::fs::read(&manifest_path).unwrap();
    let manifest: serde_json::Value = serde_json::from_slice(&manifest_bytes).unwrap();
    for (key, value) in [
        ("schema", serde_json::json!(2)),
        (
            "repository",
            serde_json::json!("https://example.invalid/other"),
        ),
        ("revision", serde_json::json!("not-a-commit")),
        (
            "revision",
            serde_json::json!("0000000000000000000000000000000000000000"),
        ),
    ] {
        let mut bad = manifest.clone();
        bad[key] = value;
        std::fs::write(&manifest_path, serde_json::to_vec(&bad).unwrap()).unwrap();
        assert!(c_desktop_sdk::verify(&snapshot, &repo).is_err());
    }
    for name in ["../outside", "/absolute", "", "src/./file", "src//file"] {
        let mut bad = manifest.clone();
        bad["files"][name] = serde_json::json!("0".repeat(64));
        std::fs::write(&manifest_path, serde_json::to_vec(&bad).unwrap()).unwrap();
        assert!(
            c_desktop_sdk::verify(&snapshot, &repo)
                .unwrap_err()
                .contains("manifest entry")
        );
    }
    std::fs::write(&manifest_path, manifest_bytes).unwrap();

    let contracts = [
        "docs/sophia-frame-transactions-wire.md".to_owned(),
        "protocol/sophia-frame-transactions-v1.kdl".to_owned(),
        "protocol/golden/sophia-frame-transactions-v1.tsv".to_owned(),
        "docs/sophia-image-channel.md".to_owned(),
        "docs/sophia-control-ring.md".to_owned(),
        "docs/portal-client-files.md".to_owned(),
        "docs/sophia-portal-files.md".to_owned(),
        "protocol/sophia-portal-files-v1.kdl".to_owned(),
        "docs/local-9p-transport-trial.md".to_owned(),
        "protocol/sophia-local-transport-v1.kdl".to_owned(),
        "crates/sophia-9p/tests/support/transport-v1.txt".to_owned(),
        "protocol/sophia-control-ring-v1.kdl".to_owned(),
        "docs/sophia-owned-ring.md".to_owned(),
        "protocol/sophia-owned-ring-v1.kdl".to_owned(),
        "protocol/golden/sophia-owned-ring-v1.tsv".to_owned(),
        "protocol/golden/sophia-image-channel-v1.tsv".to_owned(),
        "docs/native-application-files.md".to_owned(),
        "protocol/sophia-application-files-v1.kdl".to_owned(),
        "protocol/golden/sophia-application-files-v1.tsv".to_owned(),
        "docs/sophia-application-pixels-v2.md".to_owned(),
        "protocol/sophia-application-pixels-v2.kdl".to_owned(),
        "protocol/golden/sophia-application-pixels-v2.tsv".to_owned(),
        "docs/sophia-pixel-pull-v1.md".to_owned(),
        "protocol/sophia-pixel-pull-v1.kdl".to_owned(),
        "protocol/golden/sophia-window-pull-v1.tsv".to_owned(),
        "protocol/golden/sophia-window-pull-cancel-v1.tsv".to_owned(),
        "protocol/golden/sophia-shell-pull-v1.tsv".to_owned(),
        "docs/sophia-shell-pull-v1.md".to_owned(),
        "protocol/sophia-shell-pull-v1.kdl".to_owned(),
        "protocol/golden/sophia-shell-pull-popout-v1.tsv".to_owned(),
        "docs/sophia-shell-r20.md".to_owned(),
        "protocol/sophia-shell-r20.kdl".to_owned(),
        "protocol/golden/sophia-shell-r20-selection.tsv".to_owned(),
        "protocol/golden/sophia-shell-r20-limits.tsv".to_owned(),
        "protocol/golden/sophia-shell-r20-pointer.tsv".to_owned(),
        "protocol/golden/sophia-shell-r20-scene.tsv".to_owned(),
        "protocol/golden/sophia-shell-r20-overlay.tsv".to_owned(),
        "docs/sophia-shell-r22.md".to_owned(),
        "protocol/sophia-shell-r22.kdl".to_owned(),
        "protocol/golden/sophia-shell-r22-selection.tsv".to_owned(),
        "protocol/golden/sophia-shell-r22-openings.tsv".to_owned(),
        "protocol/golden/sophia-shell-r22-outputs.tsv".to_owned(),
        "docs/sophia-service-files.md".to_owned(),
        "protocol/sophia-service-files-v1.kdl".to_owned(),
        "protocol/golden/sophia-service-files-v1.records".to_owned(),
        "docs/sophia-shared-pixel-memory.md".to_owned(),
        "protocol/sophia-shared-pixel-memory-v1.kdl".to_owned(),
        "protocol/golden/sophia-shared-pixel-memory-v1.tsv".to_owned(),
        "protocol/golden/sophia-shared-pixel-memory-admission-v1.tsv".to_owned(),
        "protocol/golden/sophia-shared-pixel-memory-layout-v1.tsv".to_owned(),
        "protocol/golden/sophia-shared-pixel-memory-faults-v1.tsv".to_owned(),
        "docs/namespace-discovery.md".to_owned(),
        "docs/sophia-provision.md".to_owned(),
        "protocol/sophia-provision-v1.kdl".to_owned(),
        "docs/sophia-shell-descriptors.md".to_owned(),
        "protocol/sophia-shell-files-v1.kdl".to_owned(),
        "docs/sophia-9p-profile.md".to_owned(),
        "docs/sophia-admin-files.md".to_owned(),
        "protocol/sophia-admin-files-v1.kdl".to_owned(),
        "protocol/sophia-broker-files-v1.kdl".to_owned(),
        "protocol/golden/sophia-wm-files-v1.records".to_owned(),
        "docs/sophia-shell-files.md".to_owned(),
        "docs/native-text-files.md".to_owned(),
        "docs/portal-policy-files.md".to_owned(),
        "docs/portal-notification-files.md".to_owned(),
        "docs/portal-handoff-files.md".to_owned(),
        "docs/sophia-wm-files.md".to_owned(),
        "protocol/sophia-wm-files-v1.kdl".to_owned(),
        "docs/sophia-wm-api.md".to_owned(),
        "docs/sophia-output-files.md".to_owned(),
        "protocol/sophia-output-files-v1.kdl".to_owned(),
        "protocol/golden/sophia-wm-v1.records".to_owned(),
        "protocol/sophia-lock-files-v1.kdl".to_owned(),
        "docs/sophia-lock-files.md".to_owned(),
        "docs/factotum-launch-authentication.md".to_owned(),
        "protocol/golden/sophia-lock-files-v1.records".to_owned(),
        "docs/references/diod-9p2000L-protocol.md".to_owned(),
    ];
    for name in &contracts {
        let path = root.0.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::copy(repo.join(name), path).unwrap();
    }
    assert!(c_desktop_sdk::verify(&snapshot, &root.0).is_ok());
    for name in &contracts {
        let path = root.0.join(name);
        std::fs::write(&path, b"changed contract").unwrap();
        let error = c_desktop_sdk::verify(&snapshot, &root.0).unwrap_err();
        assert!(
            error.contains("contract drift") && error.contains(name),
            "{error}"
        );
        std::fs::copy(repo.join(name), path).unwrap();
    }
}
