//! Verify the immutable Rust desktop SDK snapshot, then run its own tests.
//!
//! The snapshot's Git tree must be the tree its recorded raw commit names, and
//! that commit must hash to the pinned revision (`git_tree`).
//!
//! Sophia builds the SDK's crates through path dependencies on
//! `vendor/rust-desktop-sdk/source`; the shell contract's conformance tests
//! live in the SDK, so this check is also what runs them against Sophia's
//! authoritative contract.
use crate::sdk_import::{Manifest, Sdk, target_root};
use sha2::{Digest, Sha256};
use std::path::Path;

const REPOSITORY: &str = "https://github.com/sophia-org/sophia-desktop-sdk-rs";

/// Each SDK copy, and the Sophia file it must equal byte for byte.
pub const CONTRACTS: &[(&str, &str)] = &[
    (
        "spec/sophia-frame-transactions-wire.md",
        "docs/sophia-frame-transactions-wire.md",
    ),
    (
        "spec/sophia-frame-transactions-v1.kdl",
        "protocol/sophia-frame-transactions-v1.kdl",
    ),
    (
        "spec/golden/sophia-frame-transactions-v1.tsv",
        "protocol/golden/sophia-frame-transactions-v1.tsv",
    ),
    (
        "spec/sophia-image-channel.md",
        "docs/sophia-image-channel.md",
    ),
    ("spec/sophia-control-ring.md", "docs/sophia-control-ring.md"),
    ("spec/portal-client-files.md", "docs/portal-client-files.md"),
    ("spec/sophia-portal-files.md", "docs/sophia-portal-files.md"),
    (
        "spec/sophia-portal-files-v1.kdl",
        "protocol/sophia-portal-files-v1.kdl",
    ),
    (
        "spec/local-9p-transport-trial.md",
        "docs/local-9p-transport-trial.md",
    ),
    (
        "spec/sophia-local-transport-v1.kdl",
        "protocol/sophia-local-transport-v1.kdl",
    ),
    (
        "spec/transport-v1.txt",
        "crates/sophia-9p/tests/support/transport-v1.txt",
    ),
    (
        "spec/sophia-control-ring-v1.kdl",
        "protocol/sophia-control-ring-v1.kdl",
    ),
    ("spec/sophia-owned-ring.md", "docs/sophia-owned-ring.md"),
    (
        "spec/sophia-owned-ring-v1.kdl",
        "protocol/sophia-owned-ring-v1.kdl",
    ),
    (
        "spec/golden/sophia-owned-ring-v1.tsv",
        "protocol/golden/sophia-owned-ring-v1.tsv",
    ),
    (
        "spec/golden/sophia-image-channel-v1.tsv",
        "protocol/golden/sophia-image-channel-v1.tsv",
    ),
    (
        "spec/native-application-files.md",
        "docs/native-application-files.md",
    ),
    (
        "spec/sophia-application-files-v1.kdl",
        "protocol/sophia-application-files-v1.kdl",
    ),
    (
        "spec/sophia-service-files.md",
        "docs/sophia-service-files.md",
    ),
    (
        "spec/sophia-service-files-v1.kdl",
        "protocol/sophia-service-files-v1.kdl",
    ),
    (
        "spec/golden/sophia-service-files-v1.records",
        "protocol/golden/sophia-service-files-v1.records",
    ),
    (
        "spec/golden/sophia-application-files-v1.tsv",
        "protocol/golden/sophia-application-files-v1.tsv",
    ),
    (
        "spec/sophia-application-pixels-v2.md",
        "docs/sophia-application-pixels-v2.md",
    ),
    (
        "spec/sophia-application-pixels-v2.kdl",
        "protocol/sophia-application-pixels-v2.kdl",
    ),
    (
        "spec/golden/sophia-application-pixels-v2.tsv",
        "protocol/golden/sophia-application-pixels-v2.tsv",
    ),
    (
        "spec/sophia-pixel-pull-v1.md",
        "docs/sophia-pixel-pull-v1.md",
    ),
    (
        "spec/sophia-pixel-pull-v1.kdl",
        "protocol/sophia-pixel-pull-v1.kdl",
    ),
    (
        "spec/golden/sophia-window-pull-v1.tsv",
        "protocol/golden/sophia-window-pull-v1.tsv",
    ),
    (
        "spec/golden/sophia-window-pull-cancel-v1.tsv",
        "protocol/golden/sophia-window-pull-cancel-v1.tsv",
    ),
    (
        "spec/golden/sophia-shell-pull-v1.tsv",
        "protocol/golden/sophia-shell-pull-v1.tsv",
    ),
    (
        "spec/sophia-shell-pull-v1.md",
        "docs/sophia-shell-pull-v1.md",
    ),
    (
        "spec/sophia-shell-pull-v1.kdl",
        "protocol/sophia-shell-pull-v1.kdl",
    ),
    (
        "spec/golden/sophia-shell-pull-popout-v1.tsv",
        "protocol/golden/sophia-shell-pull-popout-v1.tsv",
    ),
    ("spec/sophia-shell-r20.md", "docs/sophia-shell-r20.md"),
    ("spec/sophia-shell-r20.kdl", "protocol/sophia-shell-r20.kdl"),
    (
        "spec/golden/sophia-shell-r20-selection.tsv",
        "protocol/golden/sophia-shell-r20-selection.tsv",
    ),
    (
        "spec/golden/sophia-shell-r20-limits.tsv",
        "protocol/golden/sophia-shell-r20-limits.tsv",
    ),
    (
        "spec/golden/sophia-shell-r20-pointer.tsv",
        "protocol/golden/sophia-shell-r20-pointer.tsv",
    ),
    (
        "spec/golden/sophia-shell-r20-scene.tsv",
        "protocol/golden/sophia-shell-r20-scene.tsv",
    ),
    (
        "spec/golden/sophia-shell-r20-overlay.tsv",
        "protocol/golden/sophia-shell-r20-overlay.tsv",
    ),
    ("spec/sophia-shell-r22.md", "docs/sophia-shell-r22.md"),
    ("spec/sophia-shell-r22.kdl", "protocol/sophia-shell-r22.kdl"),
    (
        "spec/golden/sophia-shell-r22-selection.tsv",
        "protocol/golden/sophia-shell-r22-selection.tsv",
    ),
    (
        "spec/golden/sophia-shell-r22-openings.tsv",
        "protocol/golden/sophia-shell-r22-openings.tsv",
    ),
    (
        "spec/golden/sophia-shell-r22-outputs.tsv",
        "protocol/golden/sophia-shell-r22-outputs.tsv",
    ),
    (
        "spec/sophia-shared-pixel-memory.md",
        "docs/sophia-shared-pixel-memory.md",
    ),
    (
        "spec/sophia-shared-pixel-memory-v1.kdl",
        "protocol/sophia-shared-pixel-memory-v1.kdl",
    ),
    (
        "spec/golden/sophia-shared-pixel-memory-v1.tsv",
        "protocol/golden/sophia-shared-pixel-memory-v1.tsv",
    ),
    (
        "spec/golden/sophia-shared-pixel-memory-admission-v1.tsv",
        "protocol/golden/sophia-shared-pixel-memory-admission-v1.tsv",
    ),
    (
        "spec/golden/sophia-shared-pixel-memory-layout-v1.tsv",
        "protocol/golden/sophia-shared-pixel-memory-layout-v1.tsv",
    ),
    (
        "spec/golden/sophia-shared-pixel-memory-faults-v1.tsv",
        "protocol/golden/sophia-shared-pixel-memory-faults-v1.tsv",
    ),
    ("spec/namespace-discovery.md", "docs/namespace-discovery.md"),
    ("spec/sophia-provision.md", "docs/sophia-provision.md"),
    (
        "spec/sophia-provision-v1.kdl",
        "protocol/sophia-provision-v1.kdl",
    ),
    (
        "spec/sophia-shell-files-v1.kdl",
        "protocol/sophia-shell-files-v1.kdl",
    ),
    ("spec/sophia-shell-files.md", "docs/sophia-shell-files.md"),
    ("spec/native-text-files.md", "docs/native-text-files.md"),
    ("spec/portal-policy-files.md", "docs/portal-policy-files.md"),
    (
        "spec/portal-notification-files.md",
        "docs/portal-notification-files.md",
    ),
    (
        "spec/portal-handoff-files.md",
        "docs/portal-handoff-files.md",
    ),
    (
        "spec/sophia-shell-descriptors.md",
        "docs/sophia-shell-descriptors.md",
    ),
    // The shell contract adopts the WM envelope, custody and retry rules
    // (the bounded EAGAIN backoff, no exactly-once across disconnect) that
    // the client implements.
    ("spec/sophia-wm-files.md", "docs/sophia-wm-files.md"),
    ("spec/sophia-9p-profile.md", "docs/sophia-9p-profile.md"),
    ("spec/sophia-admin-files.md", "docs/sophia-admin-files.md"),
    (
        "spec/sophia-admin-files-v1.kdl",
        "protocol/sophia-admin-files-v1.kdl",
    ),
    (
        "spec/sophia-broker-files-v1.kdl",
        "protocol/sophia-broker-files-v1.kdl",
    ),
    (
        "spec/golden/sophia-wm-files-v1.records",
        "protocol/golden/sophia-wm-files-v1.records",
    ),
    (
        "spec/sophia-wm-files-v1.kdl",
        "protocol/sophia-wm-files-v1.kdl",
    ),
    (
        "spec/references/diod-9p2000L-protocol.md",
        "docs/references/diod-9p2000L-protocol.md",
    ),
    // The lock provider codec renders Sophia's golden records byte for byte.
    (
        "spec/sophia-lock-files-v1.kdl",
        "protocol/sophia-lock-files-v1.kdl",
    ),
    ("spec/sophia-lock-files.md", "docs/sophia-lock-files.md"),
    (
        "spec/factotum-launch-authentication.md",
        "docs/factotum-launch-authentication.md",
    ),
    (
        "spec/golden/sophia-lock-files-v1.records",
        "protocol/golden/sophia-lock-files-v1.records",
    ),
];

pub const SDK: Sdk = Sdk {
    repository: REPOSITORY,
    directory: "rust-desktop-sdk",
    verify,
};

pub fn run(repo: &Path) -> Result<Vec<String>, String> {
    let snapshot = repo.join("vendor/rust-desktop-sdk");
    let revision = verify(&snapshot, repo)?;
    let manifest = snapshot.join("source/Cargo.toml");
    let manifest = manifest.to_str().ok_or("non-UTF-8 SDK path")?;
    // The caller owns the leased build root. Cargo distinguishes this SDK
    // workspace by package paths; do not create another target pool below it.
    let target = target_root(repo, std::env::var_os("CARGO_TARGET_DIR").as_deref());
    let target = target.to_str().ok_or("non-UTF-8 target path")?;
    let arguments = [
        "test",
        "--offline",
        "--locked",
        "--workspace",
        "--all-features",
        "--manifest-path",
        manifest,
        "--target-dir",
        target,
    ];
    let status = std::process::Command::new("cargo")
        .current_dir(repo)
        .args(arguments)
        .status()
        .map_err(|error| format!("could not run cargo: {error}"))?;
    if !status.success() {
        return Err(format!(
            "Rust desktop SDK tests {arguments:?} exited with {status}"
        ));
    }
    Ok(vec![format!(
        "rust_desktop_sdk status=pass revision={revision}"
    )])
}

/// Checks the snapshot against its manifest and its contract copies against
/// Sophia's, and returns the pinned revision. Runs nothing.
pub fn verify(snapshot: &Path, repo: &Path) -> Result<String, String> {
    let path = snapshot.join("manifest.json");
    let bytes = std::fs::read(&path)
        .map_err(|error| format!("could not read {}: {error}", path.display()))?;
    let manifest: Manifest = serde_json::from_slice(&bytes)
        .map_err(|error| format!("invalid {}: {error}", path.display()))?;
    if manifest.schema != 1
        || manifest.repository != REPOSITORY
        || !hex(&manifest.revision, 40)
        || manifest.files.is_empty()
    {
        return Err("invalid Rust SDK snapshot identity".into());
    }
    for (name, digest) in &manifest.files {
        // Path::components drops `.` segments, so split the text itself: a
        // manifest name is plain relative segments and nothing else.
        if name
            .split('/')
            .any(|part| part.is_empty() || part == "." || part == "..")
            || !hex(digest, 64)
        {
            return Err(format!("invalid Rust SDK manifest entry {name:?}"));
        }
    }
    let source = snapshot.join("source");
    let inventory = crate::git_tree::inventory(&source)?;
    let actual = &inventory.files;
    if let Some(name) = actual
        .iter()
        .find(|(name, digest)| manifest.files.get(*name) != Some(*digest))
        .map(|(name, _)| name)
    {
        return Err(format!("Rust SDK snapshot differs from its pin: {name}"));
    }
    if let Some(name) = manifest
        .files
        .keys()
        .find(|name| !actual.contains_key(*name))
    {
        return Err(format!("Rust SDK snapshot is missing {name}"));
    }
    for (local, authoritative) in CONTRACTS {
        if read(&source.join(local))? != read(&repo.join(authoritative))? {
            return Err(format!("Rust SDK contract drift: {authoritative}"));
        }
    }
    let sums = String::from_utf8(read(&source.join("spec/SHA256SUMS"))?)
        .map_err(|_| "spec/SHA256SUMS is not UTF-8".to_owned())?;
    for (local, _) in CONTRACTS {
        let name = local
            .strip_prefix("spec/")
            .ok_or("contract copy outside spec/")?;
        let digest = format!("{:x}", Sha256::digest(read(&source.join(local))?));
        if !sums.lines().any(|line| line == format!("{digest}  {name}")) {
            return Err(format!("Rust SDK spec/SHA256SUMS does not record {name}"));
        }
    }
    crate::git_tree::verify_commit(
        &read(&snapshot.join("upstream.commit"))?,
        &manifest.revision,
        &inventory.tree,
    )?;
    Ok(manifest.revision)
}

fn read(path: &Path) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|error| format!("could not read {}: {error}", path.display()))
}

fn hex(value: &str, length: usize) -> bool {
    value.len() == length
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
