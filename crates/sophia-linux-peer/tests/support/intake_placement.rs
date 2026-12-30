//! Profile selection without accessing a real cgroup.
#![cfg(test)]
use super::*;

#[test]
fn matched_login_requires_both_sides() {
    let login = Some(OsStr::new(LOGIN.directory));
    let guest = Some(OsStr::new(GUEST.directory));
    for packaged in [true, false] {
        let selected = select(packaged, login, LOGIN.owner).unwrap().unwrap();
        assert_eq!(selected.helper, LOGIN.helper);
        assert!(select(packaged, None, LOGIN.owner).is_err());
        assert!(select(packaged, guest, LOGIN.owner).is_err());
        assert!(select(packaged, login, LOGIN.helper).is_err());
        assert!(select(packaged, login, GUEST.owner).is_err());
        for path in [
            "",
            "/tmp",
            "../intake",
            "/sys/fs/cgroup/sophia-pull/u1000/owner/./intake",
        ] {
            assert!(select(packaged, Some(OsStr::new(path)), LOGIN.owner).is_err());
        }
    }
    assert!(select(true, guest, GUEST.owner).is_err());
    assert!(select(true, None, b"0::/\n").is_err());
}

#[test]
fn unconfigured_legacy_or_explicit_guest() {
    let guest = Some(OsStr::new(GUEST.directory));
    assert!(select(false, None, b"0::/lab/owner\n").unwrap().is_none());
    assert!(select(false, None, GUEST.owner).is_err());
    assert!(select(false, guest, b"0::/lab/owner\n").is_err());
    assert_eq!(
        select(false, guest, GUEST.owner).unwrap().unwrap().helper,
        GUEST.helper
    );
}
