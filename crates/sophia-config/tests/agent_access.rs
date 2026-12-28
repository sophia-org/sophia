use sophia_config::*;
use std::os::unix::fs::PermissionsExt;

/// The entry as a login reads it, through the whole profile.
fn read(name: &str, entry: &str) -> Option<Result<AgentAccessConfig, String>> {
    let root = std::env::temp_dir().join(format!("sc-agent-{name}-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o700)).unwrap();
    let path = root.join("desktop.kdl");
    std::fs::write(&path, format!("schema 1\nsession {{ {entry} }}\n")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    let loaded = load_prepared_desktop_profile(Some(&path), ConfigGeneration::from_raw(1));
    std::fs::remove_dir_all(root).unwrap();
    // Whatever the entry says, the person can log in.
    loaded.unwrap().candidates.session.agent_access
}

#[test]
fn without_the_entry_there_is_no_access() {
    assert_eq!(read("none", "control \"host-admin\";"), None);
}

#[test]
fn an_entry_names_the_chord_the_time_and_the_applications() {
    let entry = "agent-access chord=\"Super+F12\" minutes=20 quiet-seconds=5 { application \"focus-demo\"; application \"other\"; };";
    let access = read("full", entry).unwrap().unwrap();
    assert_eq!(access.chord.modifiers, DesktopShortcutModifiers::SUPER);
    assert_eq!(
        desktop_shortcut_evdev_keycode(&access.chord.trigger),
        Some(88)
    );
    assert_eq!((access.minutes, access.quiet_seconds), (20, 5));
    assert_eq!(access.applications, ["focus-demo", "other"]);
    let short = "agent-access chord=\"Super+F12\" { application \"focus-demo\"; };";
    let access = read("short", short).unwrap().unwrap();
    assert_eq!((access.minutes, access.quiet_seconds), (15, 2));
}

#[test]
fn a_wrong_entry_is_kept_as_its_reason() {
    let wrong = [
        ("{ application \"a\"; }", "chord"),
        ("chord=\"F12\" { application \"a\"; }", "needs"),
        ("chord=\"Shift+F12\" { application \"a\"; }", "needs"),
        ("chord=\"Super\" { application \"a\"; }", "needs"),
        (
            "chord=\"Super+nokey\" { application \"a\"; }",
            "unknown key",
        ),
        ("chord=\"Ctrl+Alt+F2\" { application \"a\"; }", "reserved"),
        (
            "chord=\"Ctrl+Alt+Backspace\" { application \"a\"; }",
            "reserved",
        ),
        (
            "chord=\"Super+F12\" minutes=0 { application \"a\"; }",
            "1 to 60",
        ),
        (
            "chord=\"Super+F12\" minutes=61 { application \"a\"; }",
            "1 to 60",
        ),
        (
            "chord=\"Super+F12\" minutes=\"5\" { application \"a\"; }",
            "1 to 60",
        ),
        (
            "chord=\"Super+F12\" quiet-seconds=0 { application \"a\"; }",
            "quiet-seconds must be 1 to 60",
        ),
        (
            "chord=\"Super+F12\" quiet-seconds=61 { application \"a\"; }",
            "quiet-seconds must be 1 to 60",
        ),
        (
            "chord=\"Super+F12\" quiet-seconds=1.5 { application \"a\"; }",
            "quiet-seconds must be 1 to 60",
        ),
        (
            "chord=\"Super+F12\" hours=1 { application \"a\"; }",
            "hours",
        ),
        ("chord=\"Super+F12\"", "1 to 16"),
        ("chord=\"Super+F12\" { }", "1 to 16"),
        (
            "chord=\"Super+F12\" { application \"a\"; application \"a\"; }",
            "twice",
        ),
        (
            "chord=\"Super+F12\" { application \"a b\"; }",
            "unsupported",
        ),
        ("chord=\"Super+F12\" { window \"a\"; }", "unknown entry"),
        ("\"Super+F12\" { application \"a\"; }", "properties"),
    ];
    for (index, (entry, reason)) in wrong.into_iter().enumerate() {
        let read = read(&format!("w{index}"), &format!("agent-access {entry};"));
        let told = read.unwrap().unwrap_err();
        assert!(told.contains(reason), "{entry}: {told}");
    }
}

#[test]
fn the_whole_desktop_is_named_and_never_follows_from_a_missing_list() {
    let listed = "agent-access chord=\"Super+F12\" { application \"a\"; };";
    assert!(!read("listed", listed).unwrap().unwrap().desktop);
    let whole = "agent-access chord=\"Super+F12\" minutes=5 reach=\"desktop\";";
    let access = read("whole", whole).unwrap().unwrap();
    assert!(access.desktop && access.applications.is_empty());
    assert_eq!(access.minutes, 5);
    for (index, (entry, reason)) in [
        ("reach=\"desktop\" { application \"a\"; }", "takes no list"),
        ("reach=\"desktop\" { }", "takes no list"),
        ("reach=\"all\"", "only be"),
        ("reach=\"\" { application \"a\"; }", "only be"),
        ("reach=#true", "only be"),
        ("reach=\"desktop\" reach=\"desktop\"", "repeated"),
    ]
    .into_iter()
    .enumerate()
    {
        let entry = format!("agent-access chord=\"Super+F12\" {entry};");
        let told = read(&format!("r{index}"), &entry).unwrap().unwrap_err();
        assert!(told.contains(reason), "{entry}: {told}");
    }
}
