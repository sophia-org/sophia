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
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(name);
        std::fs::create_dir(&path).unwrap();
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

fn reviewed(bytes: &[u8]) -> ReviewedPrograms {
    let owner = rustix::process::geteuid().as_raw();
    ReviewedPrograms::owned_by(owner, &[Sha256::digest(bytes).into()])
}

#[test]
fn no_program_is_approved_yet() {
    assert!(REVIEWED.is_empty(), "each entry needs the owner's approval");
    let place = Place::new("none");
    let path = place.program(b"reviewed");
    let owner = rustix::process::geteuid().as_raw();
    assert!(!ReviewedPrograms::owned_by(owner, REVIEWED).allows(&path));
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
