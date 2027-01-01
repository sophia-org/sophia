#![cfg(test)]
use super::*;
use sophia_wake::Wake;
use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
    time::{Duration, Instant},
};

fn settle(owner: &mut Personal) -> bool {
    let wake = Wake::new().unwrap();
    let deadline = Instant::now() + Duration::from_secs(4);
    loop {
        wake.clear().unwrap();
        let changed = owner.poll(|| wake.notifier());
        if owner.reading.is_none() {
            return changed;
        }
        assert!(wake.wait(Some(deadline)).unwrap());
    }
}

fn saved(owner: &mut Personal) -> bool {
    let deadline = Instant::now() + Duration::from_secs(4);
    let wake = Wake::new().unwrap();
    while owner.reading.is_none() {
        assert!(!owner.poll(|| wake.notifier()));
        assert!(Instant::now() < deadline, "no file notification");
        std::thread::sleep(Duration::from_millis(10));
    }
    let changed = owner.poll(|| wake.notifier());
    if owner.reading.is_some() {
        assert!(wake.wait(Some(deadline)).unwrap());
        return owner.poll(|| wake.notifier());
    }
    changed
}

fn source(name: &str, color: &str) -> String {
    format!("schema 1\nsession {{ wallpaper \"{name}\" color=\"{color}\"; }}\n")
}

#[test]
fn atomic_save_invalid_repair_and_removal_keep_the_last_good_selection() {
    let root = std::env::temp_dir().join(format!("personal-save-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let path = root.join("desktop.kdl");
    let save = |text: &str| {
        fs::write(root.join(".next"), text).unwrap();
        fs::rename(root.join(".next"), &path).unwrap();
    };
    let mut owner = Personal::start(path.clone());
    assert!(!settle(&mut owner));
    save(&source("*", "#102030"));
    assert!(saved(&mut owner));
    assert_eq!(owner.rules[0].color.green, 32);
    save("session { wallpaper");
    assert!(!saved(&mut owner));
    assert_eq!(owner.rules[0].color.green, 32);
    save(&source("DP-2", "#012345"));
    assert!(saved(&mut owner));
    assert_eq!(owner.rules[0].color.green, 35);
    fs::remove_file(&path).unwrap();
    assert!(saved(&mut owner));
    assert!(owner.rules.is_empty());
    save("schema 1\ninclude \"never-follow-this.kdl\"\npolicy { view-count 7; }\n");
    assert!(!saved(&mut owner));
    assert!(owner.rules.is_empty());
    drop(owner);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn private_rule_overrides_the_package_on_matching_outputs_only() {
    let package = parse_wallpaper_settings(&source("pci-0000:03:00.0/DP-2", "#010000")).unwrap();
    for name in [
        "*",
        "DP-2",
        "pci-0000:03:00.0/DP-2",
        "pci-0000:03:00.0/DP-1",
    ] {
        let user = parse_wallpaper_settings(&source(name, "#020000")).unwrap();
        let selected =
            super::super::select(&user, &package, Some("pci-0000:03:00.0/DP-2")).unwrap();
        assert_eq!(
            selected.color.red,
            if name == "pci-0000:03:00.0/DP-1" {
                1
            } else {
                2
            }
        );
    }
}

#[test]
fn unsafe_or_nonregular_personal_files_are_refused() {
    let root = std::env::temp_dir().join(format!("personal-mode-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let path = root.join("desktop.kdl");
    fs::write(&path, source("*", "#010101")).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o666)).unwrap();
    assert_eq!(read(&path).unwrap_err(), "unsafe-mode");
    symlink(&path, root.join("link")).unwrap();
    assert_eq!(read(&root.join("link")).unwrap_err(), "not-regular");
    assert_eq!(read(&root).unwrap_err(), "not-regular");
    fs::remove_dir_all(root).unwrap();
}
