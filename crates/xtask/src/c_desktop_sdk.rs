//! Verify the immutable C SDK snapshot before compiling its source.
use crate::sdk_import::{Manifest, Sdk};
use std::path::{Component, Path};
pub const SDK: Sdk = Sdk {
    repository: "https://github.com/sophia-org/sophia-desktop-sdk-c",
    directory: "c-desktop-sdk",
    verify,
};

pub fn run(repo: &Path) -> Result<Vec<String>, String> {
    let revision = verify(&repo.join("vendor/c-desktop-sdk"), repo)?;
    Ok(vec![format!(
        "c_desktop_sdk status=pass revision={revision}"
    )])
}

pub fn verify(snapshot: &Path, repo: &Path) -> Result<String, String> {
    let bytes = read(&snapshot.join("manifest.json"))?;
    let manifest: Manifest = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    if manifest.schema != 1
        || manifest.repository != SDK.repository
        || !hex(&manifest.revision, 40)
        || manifest.files.is_empty()
    {
        return Err("invalid C SDK snapshot identity".into());
    }
    for (name, digest) in &manifest.files {
        let path = Path::new(name);
        if name.is_empty()
            || name.split('/').any(|part| matches!(part, "" | "." | ".."))
            || path
                .components()
                .any(|part| !matches!(part, Component::Normal(_)))
            || !hex(digest, 64)
        {
            return Err(format!("invalid C SDK manifest entry {name:?}"));
        }
    }
    let source = snapshot.join("source");
    let inventory = crate::git_tree::inventory(&source)?;
    let actual = inventory.files;
    if actual != manifest.files {
        let changed = actual
            .iter()
            .find(|(name, digest)| manifest.files.get(*name) != Some(*digest))
            .map(|(name, _)| name.as_str())
            .or_else(|| {
                manifest
                    .files
                    .keys()
                    .find(|name| !actual.contains_key(*name))
                    .map(String::as_str)
            })
            .unwrap_or("unknown");
        return Err(format!("C SDK snapshot differs from its pin: {changed}"));
    }
    let commit = read(&snapshot.join("upstream.commit"))?;
    crate::git_tree::verify_commit(&commit, &manifest.revision, &inventory.tree)?;
    for (local, authoritative) in [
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
            "spec/sophia-shell-descriptors.md",
            "docs/sophia-shell-descriptors.md",
        ),
        (
            "spec/sophia-shell-files-v1.kdl",
            "protocol/sophia-shell-files-v1.kdl",
        ),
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
        ("spec/sophia-wm-files.md", "docs/sophia-wm-files.md"),
        (
            "spec/sophia-wm-files-v1.kdl",
            "protocol/sophia-wm-files-v1.kdl",
        ),
        ("spec/sophia-wm-api.md", "docs/sophia-wm-api.md"),
        ("spec/sophia-output-files.md", "docs/sophia-output-files.md"),
        (
            "spec/sophia-output-files-v1.kdl",
            "protocol/sophia-output-files-v1.kdl",
        ),
        (
            "spec/golden/sophia-wm-v1.records",
            "protocol/golden/sophia-wm-v1.records",
        ),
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
        (
            "spec/references/diod-9p2000L-protocol.md",
            "docs/references/diod-9p2000L-protocol.md",
        ),
    ] {
        same_contract(&source.join(local), &repo.join(authoritative))?;
    }
    Ok(manifest.revision)
}

fn hex(value: &str, length: usize) -> bool {
    value.len() == length
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn read(path: &Path) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))
}

fn same_contract(copy: &Path, authoritative: &Path) -> Result<(), String> {
    if read(copy)? != read(authoritative)? {
        return Err(format!("C SDK contract drift: {}", authoritative.display()));
    }
    Ok(())
}
