//! Profile selection without accessing a real cgroup.
#![cfg(test)]
use super::*;

const GUEST: &str = "/cg/lab/owner/intake";
const GUEST_OWNER: &[u8] = b"0::/lab/owner/session\n";

#[test]
fn matched_login_requires_both_sides() {
    let login = Some(OsStr::new("/sys/fs/cgroup/sophia-pull/u1000/owner/intake"));
    let owner = b"0::/sophia-pull/u1000/owner/session\n";
    let helper = b"0::/sophia-pull/u1000/owner/intake\n";
    let guest = Some(OsStr::new(GUEST));
    for packaged in [true, false] {
        let selected = select(packaged, 1000, login, owner).unwrap().unwrap();
        assert_eq!(selected.helper, helper);
        assert!(select(packaged, 1000, None, owner).is_err());
        assert!(select(packaged, 1000, guest, owner).is_err());
        assert!(select(packaged, 1000, login, helper).is_err());
        assert!(select(packaged, 1000, login, GUEST_OWNER).is_err());
        for path in [
            "",
            "/tmp",
            "../intake",
            "/sys/fs/cgroup/sophia-pull/u1000/owner/./intake",
        ] {
            assert!(select(packaged, 1000, Some(OsStr::new(path)), owner).is_err());
        }
    }
    assert!(select(true, 1000, guest, GUEST_OWNER).is_err());
    assert!(select(true, 1000, None, b"0::/\n").is_err());
}

#[test]
fn intake_follows_the_session_uid_only() {
    let login = Some(OsStr::new("/sys/fs/cgroup/sophia-pull/u2048/owner/intake"));
    let owner = b"0::/sophia-pull/u2048/owner/session\n";
    for packaged in [true, false] {
        let selected = select(packaged, 2048, login, owner).unwrap().unwrap();
        assert_eq!(selected.helper, b"0::/sophia-pull/u2048/owner/intake\n");
        assert!(select(packaged, 1000, login, owner).is_err());
        assert!(
            select(
                packaged,
                2048,
                login,
                b"0::/sophia-pull/u1000/owner/session\n"
            )
            .is_err()
        );
        assert!(select(packaged, 2048, None, owner).is_err());
    }
    let root = Some(OsStr::new("/sys/fs/cgroup/sophia-pull/u0/owner/intake"));
    assert!(select(true, 0, root, b"0::/sophia-pull/u0/owner/session\n").is_err());
}

#[test]
fn unconfigured_legacy_or_explicit_guest() {
    let guest = Some(OsStr::new(GUEST));
    assert!(
        select(false, 1000, None, b"0::/lab/owner\n")
            .unwrap()
            .is_none()
    );
    assert!(select(false, 1000, None, GUEST_OWNER).is_err());
    assert!(select(false, 1000, guest, b"0::/lab/owner\n").is_err());
    assert_eq!(
        select(false, 1000, guest, GUEST_OWNER)
            .unwrap()
            .unwrap()
            .helper,
        b"0::/lab/owner/intake\n"
    );
}
