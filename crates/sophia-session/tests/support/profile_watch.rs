#![cfg(test)]
use super::*;
use sophia_config::load_desktop_profile;
use std::{
    fs,
    time::{Duration, Instant},
};

#[test]
fn save_an_include_then_switch_the_selected_sources() {
    let dir = std::env::temp_dir().join(format!("profile-sources-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let root = dir.join("desktop.kdl");
    let replace = |name: &str, body: &str| {
        fs::write(dir.join(".next"), body).unwrap();
        fs::rename(dir.join(".next"), dir.join(name)).unwrap();
    };
    replace("desktop.kdl", "schema 1\ninclude \"one.kdl\"\n");
    replace("one.kdl", "policy { gaps 12; }\n");
    replace("two.kdl", "policy { gaps 14; }\n");
    let load =
        |generation| load_desktop_profile(Some(&root), ConfigGeneration::from_raw(generation));
    let first = load(1).unwrap();
    let mut watch = ProfileWatch::default();
    assert!(!watch.changed(None, &first));
    assert!(!watch.changed(Some(&root), &first));
    let save = |watch: &mut ProfileWatch, profile: &DesktopProfileGeneration, name, body| {
        replace(name, body);
        let end = Instant::now() + Duration::from_secs(4);
        while !watch.changed(Some(&root), profile) {
            assert!(Instant::now() < end, "save was lost");
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    save(&mut watch, &first, "one.kdl", "policy {");
    assert!(load(2).is_err());
    save(&mut watch, &first, "one.kdl", "policy { gaps 16; }\n");
    assert_ne!(load(2).unwrap().digest, first.digest);
    save(
        &mut watch,
        &first,
        "desktop.kdl",
        "schema 1\ninclude \"two.kdl\"\n",
    );
    let second = load(2).unwrap();
    assert!(watch.changed(Some(&root), &second));
    assert!(!watch.paths.contains(&dir.join("one.kdl")));
    save(&mut watch, &second, "two.kdl", "policy { gaps 18; }\n");
    assert_ne!(load(3).unwrap().digest, second.digest);
    drop(watch);
    fs::remove_dir_all(dir).unwrap();
}
