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
        assert_eq!(selected.expected, helper);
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
        assert_eq!(selected.expected, b"0::/sophia-pull/u2048/owner/intake\n");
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
            .expected,
        b"0::/lab/owner/intake\n"
    );
}

#[test]
fn ordinary_apps_require_the_session_uid_and_exact_login_pair() {
    let root = Some(OsStr::new("/sys/fs/cgroup/sophia-pull/u2048/app"));
    let session = b"0::/sophia-pull/u2048/owner/session\n";
    let app = select_application(2048, root, session).unwrap().unwrap();
    assert_eq!(app.directory, "/sys/fs/cgroup/sophia-pull/u2048/app");
    assert_eq!(app.expected, b"0::/sophia-pull/u2048/app\n");
    assert!(
        select_application(2048, None, b"0::/user.slice/session.scope\n")
            .unwrap()
            .is_none()
    );
    assert!(select_application(2048, None, session).is_err());
    assert!(select_application(1000, root, session).is_err());
    assert!(
        select_application(
            0,
            Some(OsStr::new("/sys/fs/cgroup/sophia-pull/u0/app")),
            b"0::/sophia-pull/u0/owner/session\n"
        )
        .is_err()
    );
    for path in [
        "/sys/fs/cgroup/sophia-pull/u1000/app",
        "/sys/fs/cgroup/sophia-pull/u2048/owner/../app",
        "/sys/fs/cgroup/sophia-pull/u2048/owner/intake",
        "/tmp",
    ] {
        assert!(select_application(2048, Some(OsStr::new(path)), session).is_err());
    }
    for membership in [
        GUEST_OWNER,
        &app.expected,
        b"0::/sophia-pull/u1000/owner/session\n",
        b"0::/sophia-pull/u2048/owner/session\n1:cpu:/\n",
    ] {
        assert!(select_application(2048, root, membership).is_err());
    }
}
