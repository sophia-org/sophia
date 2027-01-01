#![cfg(test)]

use super::*;
use crate::shell_components::resolve_from;

#[test]
fn only_a_plain_path_below_home_is_relative_to_it() {
    for path in ["~/a", "~/.config/bar/settings"] {
        assert!(is_home_relative(Path::new(path)), "{path}");
    }
    for path in [
        "~",
        "~/",
        "~user/a",
        "~/../a",
        "~/a/../../b",
        "a/~/b",
        "/~/a",
        "",
    ] {
        assert!(!is_home_relative(Path::new(path)), "{path}");
    }
}

#[test]
fn home_comes_from_the_session_and_must_be_absolute() {
    let home = Some(OsStr::new("/srv/people/ada"));
    let expand = |path, home| expand_from(Path::new(path), home);
    assert_eq!(
        expand("~/.config/a", home).unwrap(),
        Path::new("/srv/people/ada/.config/a")
    );
    assert_eq!(expand("/etc/a", None).unwrap(), Path::new("/etc/a"));
    assert!(expand("~/a", None).is_err());
    assert!(expand("~/a", Some(OsStr::new("relative"))).is_err());
}

#[test]
fn only_a_missing_home_file_is_optional() {
    let home = std::env::temp_dir().join(format!("sophia-home-path-{}", std::process::id()));
    std::fs::create_dir(&home).unwrap();
    let resolve = |path: &str| resolve_from(Path::new(path), Some(home.as_os_str()));
    assert_eq!(resolve("~/settings").unwrap(), None);
    assert_eq!(resolve("~/no/such/settings").unwrap(), None);
    assert!(resolve(home.join("settings").to_str().unwrap()).is_err());

    std::fs::write(home.join("settings"), "").unwrap();
    assert_eq!(
        resolve("~/settings").unwrap(),
        Some(home.join("settings").canonicalize().unwrap())
    );
    // Each of these is a mistake to report, not an absent file.
    std::fs::create_dir(home.join("directory")).unwrap();
    std::os::unix::fs::symlink("gone", home.join("dangling")).unwrap();
    assert!(resolve("~/directory").is_err());
    assert!(resolve("~/dangling").is_err());
    std::fs::remove_dir_all(home).unwrap();
}
