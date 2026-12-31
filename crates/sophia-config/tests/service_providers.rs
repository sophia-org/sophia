//! t110: a service provider and the components that may read it. Nothing is
//! granted unless named, and any mistake refuses the whole profile.
use sophia_config::*;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

fn session(body: &str, label: &str) -> Result<DesktopSessionCandidate, String> {
    let root =
        std::env::temp_dir().join(format!("service-provider-{label}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir(&root).unwrap();
    std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o700)).unwrap();
    let path = root.join("desktop.kdl");
    std::fs::write(
        &path,
        format!("schema 1\nshell {{ enabled #true; }}\nsession {{\n{body}\n}}\n"),
    )
    .unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    let result = load_prepared_desktop_profile(Some(&path), ConfigGeneration::from_raw(1))
        .map_err(|error| format!("{error:?}"))
        .and_then(|loaded| {
            prepare_desktop_session_candidate(
                &loaded.profile.candidates[&DesktopAuthority::Session],
            )
            .map_err(|error| format!("{error:?}"))
        });
    std::fs::remove_dir_all(root).unwrap();
    result
}

const PROVIDER: &str = "service-provider \"facts\" \"system\" { executable \"/opt/facts\"; }";

fn component(role: &str, services: &str) -> String {
    format!("shell-component \"panel\" \"{role}\" {{ executable \"/opt/panel\"; {services}; }}")
}

#[test]
fn a_component_reads_only_a_service_it_names() {
    for role in ["bar", "application-launcher", "dock", "edge"] {
        let settings = match role {
            "dock" | "edge" => "reservation \"bottom\" 32; services \"system\"",
            _ => "services \"system\"",
        };
        let body = format!("{PROVIDER}\n{}", component(role, settings));
        let components = session(&body, role).unwrap().components;
        assert_eq!(
            components.service_providers,
            [ServiceProviderConfig {
                id: "facts".into(),
                service: ServiceName::System,
                executable: PathBuf::from("/opt/facts"),
            }]
        );
        assert_eq!(
            components.shell_components[0].services,
            [ServiceName::System]
        );
    }
    let ungranted = format!("{PROVIDER}\n{}", component("bar", "gpu \"denied\""));
    let components = session(&ungranted, "ungranted").unwrap().components;
    assert!(components.shell_components[0].services.is_empty());
}

#[test]
fn a_mistaken_provider_or_grant_refuses_the_profile() {
    let grant = component("bar", "services \"system\"");
    for (label, body) in [
        ("no-provider", grant.clone()),
        (
            "two-providers",
            format!("{PROVIDER}\n{}", PROVIDER.replace("facts", "other")),
        ),
        ("unknown-service", PROVIDER.replace("system", "music")),
        ("no-service", PROVIDER.replace(" \"system\"", "")),
        ("bad-identity", PROVIDER.replace("\"facts\"", "\"a.b\"")),
        ("relative", PROVIDER.replace("/opt/facts", "facts")),
        (
            "extra-setting",
            PROVIDER.replace("; }", "; gpu \"direct\"; }"),
        ),
        (
            "no-executable",
            "service-provider \"facts\" \"system\"".into(),
        ),
        (
            "unknown-grant",
            format!("{PROVIDER}\n{}", component("bar", "services \"battery\"")),
        ),
        (
            "repeated-grant",
            format!(
                "{PROVIDER}\n{}",
                component("bar", "services \"system\" \"system\"")
            ),
        ),
        (
            "empty-grant",
            format!("{PROVIDER}\n{}", component("bar", "services")),
        ),
        (
            "descriptor-grant",
            format!(
                "{PROVIDER}\n{}",
                component("descriptor", "services \"system\"")
            ),
        ),
    ] {
        let error = session(&body, label).expect_err(label);
        assert!(
            error.contains("service") || error.contains("path must be absolute"),
            "{label}: {error}"
        );
    }
}

#[test]
fn a_component_may_read_two_services_from_two_providers() {
    let battery = "service-provider \"power\" \"battery\" { executable \"/opt/power\"; }";
    let grant = component("bar", "services \"system\" \"battery\"");
    let body = format!("{PROVIDER}\n{battery}\n{grant}");
    let components = session(&body, "two").unwrap().components;
    assert_eq!(
        components.shell_components[0].services,
        [ServiceName::System, ServiceName::Battery]
    );
    assert_eq!(
        components.service_providers[1].service,
        ServiceName::Battery
    );
}

#[test]
fn changing_a_service_needs_a_grant_of_its_own() {
    let provider = "service-provider \"sound\" \"volume\" { executable \"/opt/sound\"; }
        service-provider \"net\" \"network\" { executable \"/opt/net\"; }";
    let load = |settings: &str, label: &str| {
        let body = format!("{PROVIDER}\n{provider}\n{}", component("bar", settings));
        session(&body, label).map(|loaded| loaded.components.shell_components[0].clone())
    };
    let reads = load("services \"volume\"", "volume-read").unwrap();
    assert_eq!(reads.services, [ServiceName::Volume]);
    assert_eq!(reads.service_actions, [], "denied unless named");
    let network = load("services \"network\"", "network-read").unwrap();
    assert_eq!(network.services, [ServiceName::Network]);
    let acts = "services \"volume\"; service-actions \"volume\"";
    assert_eq!(
        load(acts, "volume-act").unwrap().service_actions,
        [ServiceName::Volume]
    );
    for (label, settings) in [
        (
            "act-unread",
            "services \"system\"; service-actions \"volume\"",
        ),
        ("act-alone", "service-actions \"volume\""),
        (
            "act-system",
            "services \"system\"; service-actions \"system\"",
        ),
        (
            "act-network",
            "services \"network\"; service-actions \"network\"",
        ),
        ("act-nothing", "services \"volume\"; service-actions"),
    ] {
        let error = load(settings, label).expect_err(label);
        assert!(error.contains("service"), "{label}: {error}");
    }
}

/// Session supplies `session`, so it needs no provider and accepts none.
#[test]
fn the_session_service_has_no_provider() {
    let acts = component("bar", "services \"session\"; service-actions \"session\"");
    let panel = session(&acts, "session-act")
        .unwrap()
        .components
        .shell_components[0]
        .clone();
    assert_eq!(panel.services, [ServiceName::Session]);
    assert_eq!(panel.service_actions, [ServiceName::Session]);
    let reads = component("bar", "services \"session\"");
    let panel = session(&reads, "session-read")
        .unwrap()
        .components
        .shell_components[0]
        .clone();
    assert_eq!(panel.service_actions, [], "denied unless named");
    let provider = PROVIDER.replace("\"system\"", "\"session\"");
    let error = session(&provider, "session-provider").expect_err("a provider");
    assert!(error.contains("Session supplies"), "{error}");
}

const THEME: &str = "theme \"/home/user/theme\"";

#[test]
fn theme_and_settings_need_a_file_and_no_provider() {
    let both = component(
        "bar",
        "config \"/home/user/panel\"; services \"theme\" \"settings\"",
    );
    let components = session(&format!("{THEME}\n{both}"), "contents")
        .unwrap()
        .components;
    assert_eq!(components.theme, Some(PathBuf::from("/home/user/theme")));
    assert_eq!(
        components.shell_components[0].services,
        [ServiceName::Theme, ServiceName::Settings]
    );
    // A theme that nobody reads, or a config without the grant, is no mistake.
    let plain = component("bar", "config \"/home/user/panel\"");
    let components = session(&format!("{THEME}\n{plain}"), "unread")
        .unwrap()
        .components;
    assert_eq!(components.shell_components[0].services, []);

    let theme = component("bar", "services \"theme\"");
    for (label, body) in [
        ("theme-unset", theme.clone()),
        (
            "settings-unset",
            format!("{THEME}\n{}", component("bar", "services \"settings\"")),
        ),
        (
            "theme-provider",
            format!("{THEME}\n{}", PROVIDER.replace("\"system\"", "\"theme\"")),
        ),
        (
            "settings-provider",
            PROVIDER.replace("\"system\"", "\"settings\""),
        ),
        (
            "theme-action",
            format!(
                "{THEME}\n{}",
                component("bar", "services \"theme\"; service-actions \"theme\"")
            ),
        ),
        ("theme-relative", format!("theme \"theme\"\n{theme}")),
        ("theme-empty", format!("theme\n{theme}")),
        (
            "theme-extra",
            format!("theme \"/home/user/theme\" \"/other\"\n{theme}"),
        ),
        ("theme-twice", format!("{THEME}\n{THEME}\n{theme}")),
    ] {
        assert!(session(&body, label).is_err(), "{label}");
    }
}
