use sophia_config::{ConfigGeneration, load_prepared_desktop_profile};
use std::{fs, os::unix::fs::PermissionsExt};

#[test]
fn default_output_focus_and_move_agree_on_the_direction() {
    let profile = sophia_config::COMPILED_DESKTOP_PROFILE;
    for (key, direction) in [("Left", "prev"), ("Right", "next")] {
        for (modifiers, action) in [("Super", "focus-output"), ("Super+Shift", "move-to-output")] {
            let row = format!("bind \"{modifiers}+{key}\" \"policy:{action}-{direction}\"");
            assert!(profile.contains(&row), "{row}");
        }
    }
}

#[test]
fn reject_unavailable_broker_and_bar_settings_and_distinguish_battery_from_power() {
    let root = std::env::temp_dir().join(format!("settings-contract-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let file = root.join("desktop.kdl");
    let check = |body: &str| {
        fs::write(&file, format!("schema 1\n{body}\n")).unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
        load_prepared_desktop_profile(Some(&file), ConfigGeneration::INITIAL)
    };
    assert!(check("broker { enabled #false; }").is_ok());
    for setting in [
        "capability \"anything\"",
        "enabled #true",
        "enabled #false #true",
        "enabled #false { }",
    ] {
        assert!(
            check(&format!("broker {{ {setting}; }}")).is_err(),
            "{setting}"
        );
    }
    let bar = r#"shell { enabled #true; content #true; panel 32; content-input #true; }
session { shell-component "panel" "bar" { executable "/opt/bar"; }; }"#;
    check(bar).unwrap();
    for setting in ["focused-label \"class\"", "workspace-wheel #true"] {
        assert!(
            check(&bar.replace("/bar\";", &format!("/bar\"; {setting};"))).is_err(),
            "{setting}"
        );
    }
    let provider =
        r#"session { service-provider "power" "battery" { executable "/opt/battery"; }; }"#;
    check(provider).unwrap();
    assert!(check(&provider.replace("\"battery\"", "\"power\"")).is_err());
    fs::remove_dir_all(root).unwrap();
}
