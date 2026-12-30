//! Real files, owned by whoever runs the test instead of root.
#![cfg(test)]
use super::*;
use std::os::unix::fs::PermissionsExt;

/// A directory whose every ancestor only root or this user can change. The
/// temporary directory is not one.
struct Place(PathBuf);

impl Place {
    fn new(name: &str) -> Self {
        let name = format!("reviewed-{}-{name}", std::process::id());
        // The full check mounts the rest of the source tree read-only.
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../.artifacts")
            .join(name);
        std::fs::create_dir_all(&path).unwrap();
        set_mode(&path, 0o755);
        Self(path.canonicalize().unwrap())
    }

    fn program(&self, bytes: &[u8]) -> PathBuf {
        let path = self.0.join("program");
        std::fs::write(&path, bytes).unwrap();
        set_mode(&path, 0o755);
        path
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn set_mode(path: &Path, mode: u32) {
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

/// Root, by the number it has here, and this user. The full check runs in a
/// user namespace, which shows root's files under another number.
fn owners() -> [u32; 2] {
    let root = Path::new("/").metadata().unwrap().uid();
    [root, rustix::process::geteuid().as_raw()]
}

fn reviewed(bytes: &[u8]) -> ReviewedPrograms {
    ReviewedPrograms::owned_by(owners(), &[Sha256::digest(bytes).into()])
}

#[test]
fn only_a_listed_build_is_allowed() {
    let place = Place::new("none");
    let path = place.program(b"another build");
    assert!(!ReviewedPrograms::owned_by(owners(), REVIEWED).allows(&path));
}

/// These builds ask for 96 MiB at every start, whatever the size of their window.
/// All starts of a recipe pay from one account until Session ends, so it would
/// get window memory for four starts. Their successors ask by size.
const ASK_FOR_THE_LARGEST_RING: [&str; 3] = [
    // sophia-focus-demo
    "b392cfd05a2a5bc07d11189809b8ab0537d00566cb2822bb4974eee860fb7155",
    // sophia-colour-c
    "042e187a692adb677b3b50d44b05cd7a730217fc80ddfd210d01cb03ac39f402",
    // sophia-colour-rs
    "176b8c5f7c83bb8b5591f600b0d6cd35f8fbe7f2a6b9cf0930478ff867fdf2cc",
];

#[test]
fn no_approved_build_uses_up_its_account_in_a_few_starts() {
    for digest in REVIEWED {
        let digest: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
        assert!(
            !ASK_FOR_THE_LARGEST_RING.contains(&digest.as_str()),
            "{digest} asks for the largest ring at every start"
        );
    }
}

#[test]
fn a_reviewed_build_is_allowed_until_the_file_changes() {
    let place = Place::new("change");
    let path = place.program(b"reviewed");
    let programs = reviewed(b"reviewed");
    assert!(programs.allows(&path) && programs.allows(&path));
    assert_eq!(programs.read.lock().unwrap().len(), 1);
    // Written in place.
    std::fs::write(&path, b"replaced build").unwrap();
    assert!(!programs.allows(&path));
    std::fs::write(&path, b"reviewed").unwrap();
    assert!(programs.allows(&path), "the build decides");
    let other = place.0.join("other");
    std::fs::write(&other, b"another build").unwrap();
    set_mode(&other, 0o755);
    assert!(!programs.allows(&other));
    std::fs::rename(&other, &path).unwrap();
    assert!(!programs.allows(&path));
    std::fs::remove_file(&path).unwrap();
    assert!(!programs.allows(&path));
}

#[test]
fn a_file_that_others_can_change_is_not_allowed() {
    let place = Place::new("find");
    let path = place.program(b"reviewed");
    let programs = reviewed(b"reviewed");
    assert!(programs.allows(&path));
    set_mode(&path, 0o775);
    assert!(!programs.allows(&path), "its group");
    set_mode(&path, 0o755);
    set_mode(&place.0, 0o757);
    assert!(!programs.allows(&path), "its directory");
    set_mode(&place.0, 0o755);
    let link = place.0.join("link");
    std::os::unix::fs::symlink(&path, &link).unwrap();
    assert!(!programs.allows(&link), "a link");
    assert!(!programs.allows(&place.0), "a directory");
    if !rustix::process::geteuid().is_root() {
        let digest = Sha256::digest(b"reviewed").into();
        let programs = ReviewedPrograms::new(&[digest]);
        assert!(!programs.allows(&path), "it is not root's");
    }
}

#[cfg(any(
    feature = "experimental-panel-default",
    all(
        feature = "experimental-panel-loan",
        target_pointer_width = "64",
        target_has_atomic = "64"
    )
))]
#[test]
fn panel_default_program_has_separate_size_and_digest_limits() {
    let place = Place::new("panel-check");
    let body = vec![6u8; LARGEST_PROGRAM as usize + 1];
    let path = place.program(&body);
    let allowed = reviewed(&body);
    assert!(!allowed.allows(&path));
    assert!(allowed.check_panel(&path));
    assert!(!allowed.allows(&path));
    assert!(!reviewed(b"ordinary").check_panel(&path));
    assert!(
        !ReviewedPrograms::owned_by([u32::MAX; 2], &[Sha256::digest(&body).into()])
            .check_panel(&path)
    );
    set_mode(&path, 0o775);
    assert!(!allowed.check_panel(&path));
    set_mode(&path, 0o644);
    assert!(!allowed.check_panel(&path));
    set_mode(&path, 0o755);
    let link = place.0.join("linked");
    std::os::unix::fs::symlink(&path, &link).unwrap();
    assert!(!allowed.check_panel(&link));
    set_mode(&place.0, 0o777);
    assert!(!allowed.check_panel(&path));
    set_mode(&place.0, 0o755);
    std::fs::write(&path, b"changed").unwrap();
    assert!(!allowed.check_panel(&path));
    std::fs::remove_file(&path).unwrap();
    assert!(!allowed.check_panel(&path));
}

#[cfg(feature = "native-pixel-pull")]
#[test]
fn release_requires_three_distinct_digests_and_never_reuses_the_ring_allowlist() {
    let hex = ["11".repeat(32), "22".repeat(32), "33".repeat(32)];
    let valid = hex.each_ref().map(|s| Some(s.as_str()));
    let reviewed = ReviewedPrograms::pull_build(valid);
    assert_eq!(&*reviewed.reviewed, &[[0x11; 32], [0x22; 32], [0x33; 32]]);
    for bad in [
        None,
        Some(""),
        Some("abcd"),
        Some(&"x".repeat(64)),
        Some(&"0".repeat(64)),
        valid[0],
    ] {
        assert!(ReviewedPrograms::pull_build([valid[0], bad, valid[2]]).is_empty());
    }
}
