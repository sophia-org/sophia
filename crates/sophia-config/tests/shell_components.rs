use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use sophia_config::{
    ConfigGeneration, DesktopAuthority, ShellComponentRole, ShellGpuMode, ShellTransportSelection,
    load_prepared_desktop_profile, stage_desktop_profile,
};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Profile(std::path::PathBuf);
impl Profile {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "shell-components-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        Self(path)
    }
    fn write(&self, session: &str, enabled: bool) -> std::path::PathBuf {
        let path = self.0.join("desktop.kdl");
        fs::write(
            &path,
            format!("schema 1\nshell {{ enabled #{enabled}; }}\nsession {{ {session} }}\n"),
        )
        .unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        path
    }
}
impl Drop for Profile {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

const BAR: &str = r#"shell-component "panel" "bar" { executable "/opt/lom"; config "/home/user/lom.kdl"; gpu "direct"; };"#;
const LAUNCHER: &str =
    r#"shell-component "menu" "application-launcher" { executable "/opt/bemenu-sophia"; };"#;

#[test]
fn descriptor_component_is_an_explicit_exclusive_file_role() {
    let fixture = Profile::new();
    let descriptor = r#"shell-component "metadata" "descriptor" { executable "/opt/descriptor-peer"; config "/private/descriptor.kdl"; };"#;
    let path = fixture.write(descriptor, true);
    let prepared = load_prepared_desktop_profile(Some(&path), ConfigGeneration::INITIAL).unwrap();
    let [component] = prepared
        .candidates
        .session
        .components
        .shell_components
        .as_slice()
    else {
        panic!("one descriptor component")
    };
    assert_eq!(component.role, ShellComponentRole::Descriptor);
    assert_eq!(component.transport, ShellTransportSelection::NineP2000L);
    assert_eq!(component.gpu, ShellGpuMode::Denied);
    assert_eq!(
        component.config.as_deref(),
        Some(Path::new("/private/descriptor.kdl"))
    );
    for extra in [r#"transport "current-ipc";"#, r#"reservation "top" 24;"#] {
        let path = fixture.write(
            &descriptor.replace("config", &format!("{extra} config")),
            true,
        );
        assert!(load_prepared_desktop_profile(Some(&path), ConfigGeneration::INITIAL).is_err());
    }
    for other in [BAR, LAUNCHER, descriptor, r#"shell-client "/opt/legacy";"#] {
        for source in [
            format!("{descriptor} {other}"),
            format!("{other} {descriptor}"),
        ] {
            let path = fixture.write(&source, true);
            assert!(
                load_prepared_desktop_profile(Some(&path), ConfigGeneration::INITIAL).is_err(),
                "{source}"
            );
        }
    }
    let path = fixture.write(descriptor, false);
    assert!(load_prepared_desktop_profile(Some(&path), ConfigGeneration::INITIAL).is_err());
}

#[test]
fn two_components_keep_independent_configuration_and_default_denied_gpu() {
    let fixture = Profile::new();
    let path = fixture.write(&format!("{BAR} {LAUNCHER}"), true);
    let prepared = load_prepared_desktop_profile(Some(&path), ConfigGeneration::INITIAL).unwrap();
    let components = &prepared.candidates.session.components;
    let [bar, launcher] = components.shell_components.as_slice() else {
        panic!("two components");
    };
    assert_eq!(bar.id, "panel");
    assert_eq!(bar.role, ShellComponentRole::Bar);
    assert_eq!(bar.executable, Path::new("/opt/lom"));
    assert_eq!(bar.config.as_deref(), Some(Path::new("/home/user/lom.kdl")));
    assert_eq!(bar.gpu, ShellGpuMode::Direct);
    assert_eq!(launcher.id, "menu");
    assert_eq!(launcher.role, ShellComponentRole::ApplicationLauncher);
    assert_eq!(launcher.executable, Path::new("/opt/bemenu-sophia"));
    assert_eq!(launcher.config, None);
    assert_eq!(launcher.gpu, ShellGpuMode::Denied);

    let staged = fixture.0.join("staged");
    fs::create_dir(&staged).unwrap();
    fs::set_permissions(&staged, fs::Permissions::from_mode(0o700)).unwrap();
    let fragments = stage_desktop_profile(&prepared.profile, &staged).unwrap();
    for authority in DesktopAuthority::ALL {
        let text = fs::read_to_string(fragments.path(authority)).unwrap();
        assert_eq!(
            text.contains("/opt/bemenu-sophia"),
            authority == DesktopAuthority::Session
        );
        assert_eq!(
            text.contains("/home/user/lom.kdl"),
            authority == DesktopAuthority::Session
        );
    }
}

#[test]
fn conflicting_provider_identity_role_and_legacy_selection_refuse_atomically() {
    let fixture = Profile::new();
    for extra in [
        BAR.to_owned(),
        BAR.replace("panel", "other"),
        LAUNCHER.replace("menu", "panel"),
        format!("{LAUNCHER} {}", LAUNCHER.replace("menu", "second")),
        r#"shell-client "/opt/legacy";"#.to_owned(),
        r#"shell-config "/home/user/legacy.kdl";"#.to_owned(),
    ] {
        for source in [format!("{BAR} {extra}"), format!("{extra} {BAR}")] {
            let path = fixture.write(&source, true);
            assert!(
                load_prepared_desktop_profile(Some(&path), ConfigGeneration::INITIAL).is_err(),
                "{source}"
            );
        }
    }
    let path = fixture.write(LAUNCHER, false);
    assert!(load_prepared_desktop_profile(Some(&path), ConfigGeneration::INITIAL).is_err());
}

#[test]
fn malformed_component_never_becomes_a_selection() {
    let fixture = Profile::new();
    for source in [
        r#"shell-component "" "bar" { executable "/opt/lom"; };"#,
        r#"shell-component "../menu" "bar" { executable "/opt/lom"; };"#,
        r#"shell-component "menu" "lock-screen" { executable "/opt/lom"; };"#,
        r#"shell-component "menu" role="bar" { executable "/opt/lom"; };"#,
        r#"shell-component (str)"menu" "bar" { executable "/opt/lom"; };"#,
        r#"shell-component "menu" "bar";"#,
        r#"shell-component "menu" "bar" {};"#,
        r#"shell-component "menu" "bar" { executable "relative"; };"#,
        r#"shell-component "menu" "bar" { executable "/opt/lom" "argument"; };"#,
        r#"shell-component "menu" "bar" { executable "/opt/lom"; executable "/bin/true"; };"#,
        r#"shell-component "menu" "bar" { executable "~/lom"; };"#,
        r#"shell-component "menu" "bar" { executable "/opt/lom"; config "menu"; };"#,
        r#"shell-component "menu" "bar" { executable "/opt/lom"; config "~"; };"#,
        r#"shell-component "menu" "bar" { executable "/opt/lom"; config "~ada/menu"; };"#,
        r#"shell-component "menu" "bar" { executable "/opt/lom"; config "~/../menu"; };"#,
        r#"shell-component "menu" "bar" { executable "/opt/lom"; gpu #true; };"#,
        r#"shell-component "menu" "bar" { executable "/opt/lom"; gpu mode="direct"; };"#,
        r#"shell-component "menu" "bar" { executable "/opt/lom"; gpu "direct"; gpu "denied"; };"#,
        r#"shell-component "menu" "bar" { executable "/opt/lom"; exec "arbitrary"; };"#,
    ] {
        let path = fixture.write(source, true);
        assert!(
            load_prepared_desktop_profile(Some(&path), ConfigGeneration::INITIAL).is_err(),
            "{source}"
        );
    }
    let too_long = "a".repeat(65);
    let path = fixture.write(&BAR.replace("panel", &too_long), true);
    assert!(load_prepared_desktop_profile(Some(&path), ConfigGeneration::INITIAL).is_err());
    let path = fixture.write(&BAR.replace("panel", &"a".repeat(64)), true);
    assert!(load_prepared_desktop_profile(Some(&path), ConfigGeneration::INITIAL).is_ok());
}

#[test]
fn legacy_selection_is_refused_without_implicit_component_permissions() {
    let fixture = Profile::new();
    let path = fixture.write(
        r#"shell-client "/opt/legacy"; shell-config "/home/user/legacy.kdl";"#,
        true,
    );
    let error = load_prepared_desktop_profile(Some(&path), ConfigGeneration::INITIAL).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("shell-client and shell-config are retired")
    );
}

#[test]
fn three_roles_require_explicit_distinct_persistent_edges() {
    let fixture = Profile::new();
    let bar = BAR.replace("gpu \"direct\";", "gpu \"direct\"; reservation \"top\" 24;");
    let dock = r#"shell-component "dock" "dock" { executable "/opt/provlita"; reservation "bottom" 64; };"#;
    let good = format!("{bar} {LAUNCHER} {dock}");
    let path = fixture.write(&good, true);
    let prepared = load_prepared_desktop_profile(Some(&path), ConfigGeneration::INITIAL).unwrap();
    let selected = &prepared.candidates.session.components.shell_components;
    assert_eq!(selected.len(), 3);
    assert_eq!(selected[2].role, ShellComponentRole::Dock);
    assert_eq!(selected[2].gpu, ShellGpuMode::Denied);
    assert_eq!(selected[0].reservation.unwrap().edge.wire(), 1);
    assert_eq!(selected[2].reservation.unwrap().edge.wire(), 3);
    for bad in [
        good.replace("reservation \"top\" 24;", ""),
        good.replace("reservation \"bottom\" 64;", ""),
        good.replace("reservation \"bottom\" 64;", "reservation \"top\" 64;"),
        good.replace("reservation \"bottom\" 64;", "reservation \"bottom\" 0;"),
        good.replace("reservation \"bottom\" 64;", "reservation \"bottom\" 513;"),
        good.replace(
            "reservation \"bottom\" 64;",
            "reservation \"bottom\" 64; reservation \"left\" 8;",
        ),
        good.replace(
            "/opt/bemenu-sophia\";",
            "/opt/bemenu-sophia\"; reservation \"left\" 10;",
        ),
        format!(
            "{good} {}",
            dock.replace("\"dock\" \"dock\"", "\"extra\" \"dock\"")
        ),
    ] {
        let path = fixture.write(&bad, true);
        assert!(
            load_prepared_desktop_profile(Some(&path), ConfigGeneration::INITIAL).is_err(),
            "{bad}"
        );
    }
}

#[test]
fn component_transport_defaults_to_9p_and_accepts_the_explicit_selection() {
    let fixture = Profile::new();
    let bar = r#"shell-component "panel" "bar" { executable "/opt/lom"; transport "9p2000.L"; };"#;
    let path = fixture.write(&format!("{bar} {LAUNCHER}"), true);
    let prepared = load_prepared_desktop_profile(Some(&path), ConfigGeneration::INITIAL).unwrap();
    let [bar, launcher] = prepared
        .candidates
        .session
        .components
        .shell_components
        .as_slice()
    else {
        panic!("two components");
    };
    assert_eq!(bar.transport, ShellTransportSelection::NineP2000L);
    assert_eq!(launcher.transport, ShellTransportSelection::NineP2000L);
    assert_eq!(bar.transport.socket_env(), "SOPHIA_SHELL_9P_SOCKET");
    assert_eq!(launcher.transport.socket_env(), "SOPHIA_SHELL_9P_SOCKET");
}

#[test]
fn every_component_role_defaults_to_files_and_refuses_the_retired_wire() {
    let fixture = Profile::new();
    for role in ["descriptor", "bar", "application-launcher", "dock", "edge"] {
        let reservation = if matches!(role, "dock" | "edge") {
            r#"reservation "bottom" 24;"#
        } else {
            ""
        };
        for selection in ["", r#"transport "9p2000.L";"#] {
            let path = fixture.write(
                &format!(r#"shell-component "peer" "{role}" {{ executable "/opt/peer"; {reservation} {selection} }};"#),
                true,
            );
            let prepared =
                load_prepared_desktop_profile(Some(&path), ConfigGeneration::INITIAL).unwrap();
            let component = &prepared.candidates.session.components.shell_components[0];
            assert_eq!(component.transport, ShellTransportSelection::NineP2000L);
            assert_eq!(component.transport.wire_name(), "9p2000.L");
        }
        let path = fixture.write(
            &format!(r#"shell-component "peer" "{role}" {{ executable "/opt/peer"; {reservation} transport "current-ipc"; }};"#),
            true,
        );
        let error = load_prepared_desktop_profile(Some(&path), ConfigGeneration::INITIAL)
            .expect_err("a retired wire must fail profile validation");
        assert!(
            error
                .to_string()
                .contains("shell transport must be 9p2000.L"),
            "{error}"
        );
    }
}

#[test]
fn edge_selects_one_cpu_provider_on_an_exclusive_persistent_edge() {
    let fixture = Profile::new();
    let load = |source: &str| {
        load_prepared_desktop_profile(
            Some(&fixture.write(source, true)),
            ConfigGeneration::INITIAL,
        )
    };
    let edge = r#"shell-component "strip" "edge" { executable "/opt/provider"; reservation "right" 32; };"#;
    let bar = r#"shell-component "p" "bar" { executable "/opt/p"; reservation "top" 24; };"#;
    let dock = r#"shell-component "d" "dock" { executable "/opt/d"; reservation "bottom" 24; };"#;
    let menu = r#"shell-component "l" "application-launcher" { executable "/opt/l"; };"#;
    assert!(load(edge).is_ok());
    let full = load(&format!("{bar} {menu} {dock} {edge}")).unwrap();
    let components = &full.candidates.session.components.shell_components;
    assert_eq!(components.len(), 4);
    assert_eq!(components[3].role, ShellComponentRole::Edge);
    assert_eq!(components[3].gpu, ShellGpuMode::Denied);
    for invalid in [
        edge.replace("reservation", r#"gpu "direct"; reservation"#),
        edge.replace(r#"reservation "right" 32;"#, ""),
        edge.replace("32", "513"),
        format!("{bar} {}", edge.replace("right", "top")),
        format!("{edge} {}", bar.replace(r#"reservation "top" 24;"#, "")),
        format!(
            "{edge} {}",
            edge.replace("strip", "another").replace("right", "left")
        ),
        format!(r#"{edge} shell-component "meta" "descriptor" {{ executable "/opt/m"; }};"#),
    ] {
        assert!(load(&invalid).is_err(), "{invalid}");
    }
}

#[test]
fn component_transport_refuses_unknown_repeated_and_typed_values() {
    for transport in [
        r#"transport "current-ipc""#,
        r#"transport "9p""#,
        r#"transport "9p2000.L"; transport "9p2000.L""#,
        r#"transport "9p2000.L"; transport "current-ipc""#,
        r#"transport (wire)"9p2000.L""#,
        r#"transport "9p2000.L" "current-ipc""#,
        r#"transport name="9p2000.L""#,
        r#"transport 9"#,
        r#"transport "9p2000.L" {}"#,
    ] {
        let fixture = Profile::new();
        let bar =
            format!(r#"shell-component "panel" "bar" {{ executable "/opt/lom"; {transport}; }};"#);
        let path = fixture.write(&bar, true);
        assert!(
            load_prepared_desktop_profile(Some(&path), ConfigGeneration::INITIAL).is_err(),
            "{transport}"
        );
    }
}

#[test]
fn each_pointer_permission_is_the_bars_own_and_denied_unless_named() {
    let fixture = Profile::new();
    let load = |role: &str, settings: &str| {
        let body = format!(
            r#"shell-component "panel" "{role}" {{ executable "/opt/panel"; {settings}; }};"#
        );
        load_prepared_desktop_profile(Some(&fixture.write(&body, true)), ConfigGeneration::INITIAL)
            .map(|loaded| {
                let pointer = loaded.candidates.session.components.shell_components[0].pointer;
                [pointer.hover, pointer.press, pointer.drag]
            })
            .ok()
    };
    for (settings, granted) in [
        ("gpu \"denied\"", [false; 3]),
        ("pointer-hover #true", [true, false, false]),
        (
            "pointer-press #true; pointer-hover #false",
            [false, true, false],
        ),
        ("pointer-drag #true", [false, false, true]),
    ] {
        assert_eq!(load("bar", settings), Some(granted), "{settings}");
    }
    for refused in [
        "pointer-hover",
        "pointer-hover 1",
        "pointer-hover \"true\"",
        "pointer-hover #true #true",
        "pointer-hover on=#true",
        "pointer-hover #true; pointer-hover #true",
        "pointer-steps #true",
    ] {
        assert_eq!(load("bar", refused), None, "{refused}");
    }
    for role in ["application-launcher", "descriptor"] {
        assert!(load(role, "pointer-press #false").is_some(), "{role}");
        assert_eq!(load(role, "pointer-press #true"), None, "{role}");
    }
}

#[test]
fn only_a_bar_may_prefer_one_output_connector() {
    let fixture = Profile::new();
    let load = |role: &str, settings: &str| {
        let body = format!(
            r#"shell-component "test" "{role}" {{ executable "/opt/test"; {settings}; }};"#
        );
        load_prepared_desktop_profile(Some(&fixture.write(&body, true)), ConfigGeneration::INITIAL)
    };
    let each = r#"outputs "each""#;
    for role in ["application-launcher", "descriptor", "dock", "edge"] {
        assert!(load(role, each).is_err(), "{role}");
    }
    if cfg!(feature = "experimental-output-bindings") {
        let profile = load("bar", each).unwrap();
        let bar = &profile.candidates.session.components.shell_components[0];
        assert!(bar.each_output);
        assert_eq!(bar.preferred_output, None);
    } else {
        assert!(load("bar", each).is_err());
    }
    let default = load("bar", "gpu \"denied\"").unwrap();
    assert!(!default.candidates.session.components.shell_components[0].each_output);
    assert_eq!(
        default.candidates.session.components.shell_components[0].preferred_output,
        None
    );
    for name in ["DP-2", "pci-0000:10:00.0/HDMI-A-1"] {
        let setting = format!(r#"output "{name}""#);
        let profile = load("bar", &setting).unwrap();
        let bar = &profile.candidates.session.components.shell_components[0];
        assert_eq!(bar.preferred_output.as_deref(), Some(name));
        assert!(!bar.each_output);
        for role in ["application-launcher", "descriptor", "dock", "edge"] {
            assert!(load(role, &setting).is_err(), "{role}");
        }
    }
    for invalid in [
        "output",
        "output 1",
        r#"output """#,
        r#"output "bad connector""#,
        r#"output "gpu/DP-1""#,
        r#"output "DP-1" "DP-2""#,
        r#"output name="DP-1""#,
        r#"output (connector)"DP-1""#,
        r#"output "DP-1" {}"#,
        r#"output "DP-1"; output "DP-2""#,
        r#"outputs "each"; outputs "each""#,
        r#"output "DP-1"; outputs "each""#,
        r#"outputs "each"; output "DP-1""#,
        "outputs",
        "outputs 1",
        r#"outputs "all""#,
        r#"outputs "Each""#,
        r#"outputs "each" "each""#,
        r#"outputs name="each""#,
        r#"outputs (selector)"each""#,
        r#"(selector)outputs "each""#,
        r#"outputs "each" {}"#,
    ] {
        assert!(load("bar", invalid).is_err(), "{invalid}");
    }
}

#[test]
fn a_shared_profile_names_settings_below_any_home() {
    let fixture = Profile::new();
    let path = fixture.write(
        &BAR.replace("/home/user/lom.kdl", "~/.config/lom.kdl"),
        true,
    );
    let profile = load_prepared_desktop_profile(Some(&path), ConfigGeneration::INITIAL).unwrap();
    // Kept as written: the profile is the same whoever reads it.
    assert_eq!(
        profile.candidates.session.components.shell_components[0]
            .config
            .as_deref(),
        Some(Path::new("~/.config/lom.kdl"))
    );
}

#[cfg(feature = "experimental-output-bindings")]
#[test]
fn each_selects_only_the_bar_and_preserves_its_other_settings() {
    let fixture = Profile::new();
    let entry = r#"shell-component "panel" "bar" {
        executable "/opt/panel"
        outputs "each"
        reservation "top" 24
        pointer-hover #true
    };"#;
    let path = fixture.write(&format!("{entry} {LAUNCHER}"), true);
    let profile = load_prepared_desktop_profile(Some(&path), ConfigGeneration::INITIAL).unwrap();
    let [bar, launcher] = profile
        .candidates
        .session
        .components
        .shell_components
        .as_slice()
    else {
        panic!("expected one bar and one launcher")
    };
    assert!(bar.each_output);
    assert!(bar.pointer.hover);
    assert!(!bar.pointer.press && !bar.pointer.drag);
    assert_eq!(bar.reservation.unwrap().max_thickness, 24);
    assert!(!launcher.each_output);
    assert_eq!(launcher.preferred_output, None);
}
