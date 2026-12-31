use sophia_config::{ConfigGeneration, DesktopSessionCandidate, load_prepared_desktop_profile};
use std::fs;
use std::sync::atomic::{AtomicUsize, Ordering};

fn profile(body: &str) -> Result<DesktopSessionCandidate, sophia_config::DesktopProfileError> {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let root = std::env::temp_dir().join(format!(
        "wallpaper-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir(&root).unwrap();
    let path = root.join("desktop.kdl");
    fs::write(&path, format!("schema 1\nsession {{\n{body}\n}}\n")).unwrap();
    let result = load_prepared_desktop_profile(Some(&path), ConfigGeneration::INITIAL)
        .map(|loaded| loaded.candidates.session);
    fs::remove_dir_all(root).unwrap();
    result
}

#[test]
fn one_fallback_and_distinct_connector_choices_need_no_shell_client() {
    let profile = profile(
        r##"
        wallpaper "*" color="#05102d"
        wallpaper "DP-2" image="/var/lib/sophia/lake.ppm" color="#203Cff"
        wallpaper "pci-0000:03:00.0/DP-2" color="#010203"
    "##,
    )
    .unwrap();
    assert!(profile.components.shell_components.is_empty());
    assert_eq!(profile.wallpapers.len(), 3);
    let image = profile
        .wallpapers
        .iter()
        .find(|item| item.connector.as_deref() == Some("DP-2"))
        .unwrap();
    assert_eq!(
        image.image.as_deref(),
        Some(std::path::Path::new("/var/lib/sophia/lake.ppm"))
    );
    assert_eq!(
        (image.color.red, image.color.green, image.color.blue),
        (32, 60, 255)
    );
    assert!(
        profile
            .wallpapers
            .iter()
            .any(|item| item.connector.is_none() && item.image.is_none())
    );
}

#[test]
fn ambiguous_or_unbounded_settings_fail_during_profile_preparation() {
    for bad in [
        r##"wallpaper color="#ffffff""##,
        r##"wallpaper "DP-1" image="/test.ppm""##,
        r##"wallpaper "DP-1" color="#ffffff" path="/test.ppm""##,
        r##"wallpaper "DP-1" color="#ffff""##,
        r##"wallpaper "DP-1" color="#gh0000""##,
        r##"wallpaper "DP-1" color="#112233" image="a.ppm""##,
        r##"wallpaper "DP-1" color="#112233" image="/a/../b.ppm""##,
        r##"wallpaper "DP-1" color="#112233" color="#aaaaaa""##,
        r##"wallpaper "DP-1" color="#112233"; wallpaper "DP-1" color="#445566""##,
        r##"wallpaper "*" color="#112233"; wallpaper "*" color="#223344""##,
        r##"wallpaper "a//DP-1" color="#112233""##,
        r##"wallpaper (id)"DP-1" color="#112233""##,
        r##"wallpaper "DP-1" color=(rgb)"#112233""##,
        r##"wallpaper "DP-1" color="#112233" {}"##,
    ] {
        assert!(profile(bad).is_err(), "{bad}");
    }
    let mut names = String::from("wallpaper \"*\" color=\"#001234\"\n");
    for i in 1..=16 {
        names.push_str(&format!("wallpaper \"DP-{i}\" color=\"#050607\"\n"));
    }
    assert!(profile(&names).is_ok());
    names.push_str("wallpaper \"DP-17\" color=\"#08090a\"");
    assert!(profile(&names).is_err());
}
