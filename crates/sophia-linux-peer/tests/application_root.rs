//! Application input validation runs in the parent, with no namespace setup.
#![cfg(all(
    feature = "experimental-linux-direct",
    target_os = "linux",
    target_arch = "x86_64"
))]

use sophia_linux_peer::ApplicationRoot;
use std::fs::{self, File, Permissions};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::os::unix::net::UnixListener;
use std::path::PathBuf;

struct Tmp(PathBuf);
impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn only_explicit_files_beside_the_two_fixed_x_grants() {
    let dir = std::env::temp_dir().join(format!("x-root-{}", std::process::id()));
    fs::DirBuilder::new().mode(0o700).create(&dir).unwrap();
    let _tmp = Tmp(dir.clone());
    let _listener = UnixListener::bind(dir.join("endpoint")).unwrap();
    let socket = || {
        File::options()
            .read(true)
            .custom_flags(libc::O_PATH)
            .open(dir.join("endpoint"))
            .unwrap()
    };
    let path = dir.join("cookie");
    fs::write(&path, b"private").unwrap();
    let file = || File::open(&path).unwrap();
    let prepare = || ApplicationRoot::new(4, socket(), file());
    fs::set_permissions(&path, Permissions::from_mode(0o644)).unwrap();
    assert!(prepare().is_err());
    fs::set_permissions(&path, Permissions::from_mode(0o600)).unwrap();
    assert!(ApplicationRoot::new(4, file(), file()).is_err());
    // SAFETY: scalar credential query.
    if unsafe { libc::geteuid() } == 0 {
        assert!(prepare().is_err());
        return;
    }
    let mut root = prepare().unwrap();
    for target in [
        "",
        "x",
        "/",
        "/a/../b",
        "/a/./b",
        "/a//b",
        "/proc/self/a",
        "/tmp/.X11-unix/X7",
        "/run/sophia-x/Xauthority",
    ] {
        assert!(root.data(target.as_ref(), file()).is_err(), "{target}");
    }
    assert!(
        root.data("/etc".as_ref(), File::open(&dir).unwrap())
            .is_err()
    );
    assert!(root.image("/app".as_ref(), file()).is_err());
    root.data("/etc/example".as_ref(), file()).unwrap();
    for target in ["/etc", "/etc/example", "/etc/example/more"] {
        assert!(root.data(target.as_ref(), file()).is_err());
    }
}
