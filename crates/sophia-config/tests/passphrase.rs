use sophia_config::*;
use std::os::unix::fs::PermissionsExt;

/// The entry as a login reads it, through the whole profile.
fn read(name: &str, entry: &str) -> Option<Result<String, String>> {
    let root = std::env::temp_dir().join(format!("sc-pass-{name}-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o700)).unwrap();
    let path = root.join("desktop.kdl");
    std::fs::write(&path, format!("schema 1\nsession {{ {entry} }}\n")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    let loaded = load_prepared_desktop_profile(Some(&path), ConfigGeneration::from_raw(1));
    std::fs::remove_dir_all(root).unwrap();
    // Whatever the entry says, the person can log in.
    loaded.unwrap().candidates.session.passphrase
}

#[test]
fn the_entry_names_one_application_and_a_wrong_one_is_its_reason() {
    assert_eq!(read("none", "control \"host-admin\";"), None);
    let named = read("named", "passphrase application=\"pinentry\";");
    assert_eq!(named, Some(Ok("pinentry".into())));
    let wrong = [
        "passphrase;",
        "passphrase \"pinentry\";",
        "passphrase application=\"a\" program=\"/bin/sh\";",
        "passphrase application=\"a b\";",
        "passphrase application=\"\";",
        "passphrase application=1;",
        "passphrase application=(t)\"a\";",
        "passphrase application=\"a\" { };",
    ];
    for (index, entry) in wrong.into_iter().enumerate() {
        let read = read(&format!("w{index}"), entry);
        assert!(matches!(read, Some(Err(_))), "{entry}: {read:?}");
    }
}
