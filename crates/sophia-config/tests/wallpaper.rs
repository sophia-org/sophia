use sophia_config::{
    ConfigGeneration, DESKTOP_PROFILE_MAX_BYTES, DesktopProfileError, DesktopSessionCandidate,
    DesktopWallpaper, WALLPAPER_SETTINGS_MAX_BYTES, WallpaperMode, load_prepared_desktop_profile,
    parse_wallpaper_settings,
};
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

fn personal(body: &str) -> Result<Vec<DesktopWallpaper>, DesktopProfileError> {
    parse_wallpaper_settings(&format!("schema 1\nsession {{\n{body}\n}}\n"))
}

#[test]
fn both_profiles_default_to_fill_only_for_images() {
    let rows = r##"
        wallpaper "*" color="#040506"
        wallpaper "DP-1" color="#102030" image="/a.png"
    "##;
    let desktop = profile(rows).unwrap().wallpapers;
    assert_eq!(desktop, personal(rows).unwrap());
    assert_eq!(desktop[0].mode, WallpaperMode::Exact);
    assert_eq!(desktop[1].mode, WallpaperMode::Fill);
}

#[test]
fn image_modes_may_precede_or_follow_the_image() {
    for (mode, expected) in [
        ("exact", WallpaperMode::Exact),
        ("fit", WallpaperMode::Fit),
        ("fill", WallpaperMode::Fill),
        ("stretch", WallpaperMode::Stretch),
    ] {
        for properties in [
            format!(r#"mode="{mode}" image="/image.svg""#),
            format!(r#"image="/image.svg" mode="{mode}""#),
        ] {
            let body = format!(r##"wallpaper "*" color="#000000" {properties}"##);
            let desktop = profile(&body).unwrap().wallpapers;
            assert_eq!(desktop[0].mode, expected);
            assert_eq!(personal(&body).unwrap(), desktop);
        }
    }
}

#[test]
fn personal_settings_extract_only_immediate_session_wallpapers() {
    for empty in [
        "",
        "// empty",
        "schema 1",
        "session {}",
        "output {}",
        "session { startup #true; }",
    ] {
        assert!(parse_wallpaper_settings(empty).unwrap().is_empty());
    }
    let text = r##"
        include "/no-such-profile.kdl"
        output { wallpaper "foreign"; }
        session {
            startup "unregistered"
            control "host-admin"
            user-wallpaper #true
            application "ignored" { wallpaper "nested"; }
            wallpaper "DP-2" color="#112233" image="/lake.svg"
        }
    "##;
    let expected = profile(r##"wallpaper "DP-2" color="#112233" image="/lake.svg""##).unwrap();
    assert_eq!(parse_wallpaper_settings(text).unwrap(), expected.wallpapers);
}

#[test]
fn personal_settings_reject_ambiguous_or_malformed_sections() {
    for bad in [
        "schema 2",
        "schema 1; schema 1",
        "schema 1 {}",
        "schema 1 2",
        r#"schema "1""#,
        "schema (v)1",
        "(v)schema 1",
        "schema version=1",
        "session",
        "session {}; session {}",
        "session #true {}",
        "(v)session {}",
        "session active=#true {}",
        "session { wallpaper",
        r##"session { wallpaper "*" color="#112233"; wallpaper "bad"; }"##,
    ] {
        assert!(parse_wallpaper_settings(bad).is_err(), "{bad}");
    }
}

#[test]
fn the_selected_profile_must_explicitly_enable_user_wallpaper() {
    assert!(!profile("").unwrap().user_wallpaper);
    assert!(!profile("user-wallpaper #false").unwrap().user_wallpaper);
    assert!(profile("user-wallpaper #true").unwrap().user_wallpaper);
    for bad in [
        "user-wallpaper",
        "user-wallpaper enabled=#true",
        "user-wallpaper #true #false",
        "user-wallpaper #true {}",
        "user-wallpaper (bool)#true",
        "(flag)user-wallpaper #true",
        "user-wallpaper 1",
        r#"user-wallpaper "true""#,
        "user-wallpaper #true; user-wallpaper #false",
    ] {
        assert!(profile(bad).is_err(), "{bad}");
        assert!(personal(bad).unwrap().is_empty());
    }
}

#[test]
fn personal_settings_limit_counts_utf8_bytes_before_parsing() {
    assert_eq!(WALLPAPER_SETTINGS_MAX_BYTES, DESKTOP_PROFILE_MAX_BYTES);
    let full = format!("//{}", "é".repeat((WALLPAPER_SETTINGS_MAX_BYTES - 2) / 2));
    assert!(parse_wallpaper_settings(&full).unwrap().is_empty());
    assert!(matches!(
        parse_wallpaper_settings(&(full + "{")),
        Err(DesktopProfileError::Limit(_))
    ));
}

#[test]
fn ambiguous_or_unbounded_settings_fail_during_profile_preparation() {
    for bad in [
        r##"wallpaper "*" color="#112233" mode="exact""##,
        r##"wallpaper "*" color="#112233" mode="fit""##,
        r##"wallpaper "*" color="#112233" image="/a" mode="crop""##,
        r##"wallpaper "*" color="#112233" image="/a" mode="Fit""##,
        r##"wallpaper "*" color="#112233" image="/a" mode=1"##,
        r##"wallpaper "*" color="#112233" image="/a" mode=(label)"fit""##,
        r##"wallpaper "*" color="#112233" image="/a" mode="fit" mode="fill""##,
        r##"wallpaper "*" color="#112233" image="/a" mode="exact" mode="exact""##,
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
        assert!(personal(bad).is_err(), "{bad}");
    }
    let mut names = String::from("wallpaper \"*\" color=\"#001234\"\n");
    for i in 1..=16 {
        names.push_str(&format!("wallpaper \"DP-{i}\" color=\"#050607\"\n"));
    }
    assert!(profile(&names).is_ok());
    assert_eq!(personal(&names).unwrap().len(), 17);
    names.push_str("wallpaper \"DP-17\" color=\"#08090a\"");
    assert!(profile(&names).is_err());
    assert!(personal(&names).is_err());
}
