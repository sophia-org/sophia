use sophia_config::namespace_policy::*;
use sophia_config::{ConfigGeneration, CoreConfigDelta, parse_core_config};

fn parse(body: &str) -> Result<sophia_config::CoreConfigSnapshot, sophia_config::ConfigParseError> {
    parse_core_config(
        format!("schema 2\nsession {{ namespace-policy {{\n{body}\n}}; }}\n").as_bytes(),
        ConfigGeneration::INITIAL,
    )
}

#[test]
fn identities_select_policy_and_metadata_never_grants_it() {
    let config = parse(
        r#"
        application "registered:browser" recipe="restricted"
        application "desktop:org.example.Browser.desktop" recipe="restricted"
        recipe "restricted" profile="confined-x" group=7 { request "clipboard"; }
        recipe "tools" profile="observer" developer-launch=#true
    "#,
    )
    .unwrap();
    let policy = &config.session.namespace_policy;
    for identity in ["registered:browser", "desktop:org.example.Browser.desktop"] {
        let selected = policy.select_application(identity, None).unwrap().unwrap();
        assert_eq!(
            selected.profile,
            NamespaceRecipeProfile::ConfinedX { group: 7 }
        );
        assert_eq!(selected.request, vec![RecipePortalCapability::Clipboard]);
        assert!(selected.publish.is_empty());
        assert_eq!(
            policy.select_application(identity, Some("restricted")),
            Ok(Some(selected))
        );
        assert_eq!(
            policy.select_application(identity, Some("tools")),
            Err(NamespaceSelectionError::UnapprovedRequest)
        );
    }
    assert_eq!(
        policy.select_application("desktop:unmapped.desktop", None),
        Ok(None)
    );
    assert_eq!(
        policy.select_application("desktop:unmapped.desktop", Some("restricted")),
        Err(NamespaceSelectionError::UnapprovedRequest)
    );
    assert_eq!(
        policy.select_application("/usr/bin/browser", None),
        Err(NamespaceSelectionError::InvalidIdentity)
    );
    let observer = policy.select_developer("tools").unwrap();
    assert_eq!(
        observer.request,
        vec![RecipePortalCapability::ScreenCapture]
    );
    assert!(observer.publish.is_empty());
    assert!(observer.capture_outputs.is_empty());
    assert_eq!(
        policy.select_developer("restricted"),
        Err(NamespaceSelectionError::DeveloperLaunchDenied)
    );
    assert_eq!(
        policy.select_developer("unknown"),
        Err(NamespaceSelectionError::UnknownRecipe)
    );
}

#[test]
fn capture_approval_is_explicit_output_scoped_and_restart_bound() {
    let old = parse(r#"recipe "tools" profile="observer" developer-launch=#true"#).unwrap();
    let approved = parse(
        r#"recipe "tools" profile="observer" developer-launch=#true {
        capture-output "DP-1"
        capture-output "pci-0000:03:00.0/HDMI-A-1"
    }"#,
    )
    .unwrap();
    assert_eq!(
        approved.session.namespace_policy.recipes["tools"].capture_outputs,
        ["DP-1", "pci-0000:03:00.0/HDMI-A-1"]
    );
    assert!(CoreConfigDelta::between(&old, &approved).restart_required);
    for bad in [
        r#"recipe "tools" profile="shared-x" { capture-output "DP-1"; }"#,
        r#"recipe "tools" profile="confined-x" group=7 { capture-output "DP-1"; }"#,
        r#"recipe "tools" profile="observer" { capture-output "*"; }"#,
        r#"recipe "tools" profile="observer" { capture-output ""; }"#,
        r#"recipe "tools" profile="observer" { capture-output "DP-1"; capture-output "DP-1"; }"#,
        r#"recipe "tools" profile="observer" { capture-output "DP-1" grant=#true; }"#,
    ] {
        assert!(parse(bad).is_err(), "accepted {bad}");
    }
    let entries = (0..MAX_CAPTURE_OUTPUTS)
        .map(|i| format!("capture-output \"DP-{i}\";\n"))
        .collect::<String>();
    assert!(
        parse(&format!(
            "recipe \"tools\" profile=\"observer\" {{ {entries} }}"
        ))
        .is_ok()
    );
    assert!(
        parse(&format!(
            "recipe \"tools\" profile=\"observer\" {{ {entries} capture-output \"extra\"; }}"
        ))
        .is_err()
    );
}

#[test]
fn a_recipe_names_the_host_services_its_programs_may_read() {
    let old = parse(r#"recipe "facts" profile="observer""#).unwrap();
    let recipe = |config: &sophia_config::CoreConfigSnapshot| {
        config.session.namespace_policy.recipes["facts"].clone()
    };
    assert!(recipe(&old).services.is_empty(), "denied unless named");
    for profile in [
        r#"profile="observer""#,
        r#"profile="native""#,
        r#"profile="shared-x""#,
        r#"profile="confined-x" group=7"#,
    ] {
        let new = parse(&format!(
            r#"recipe "facts" {profile} {{ services "system"; }}"#
        ))
        .unwrap();
        assert_eq!(recipe(&new).services, [sophia_config::ServiceName::System]);
        assert!(CoreConfigDelta::between(&old, &new).restart_required);
        for name in ["session", "theme", "settings"] {
            for services in [format!("\"{name}\""), format!("\"system\" \"{name}\"")] {
                let body = format!(r#"recipe "facts" {profile} {{ services {services}; }}"#);
                let error = format!("{:?}", parse(&body).expect_err(&body));
                assert!(error.contains("only a shell component"), "{body}: {error}");
            }
        }
    }
    for bad in [
        r#"{ services; }"#,
        r#"{ services "music"; }"#,
        r#"{ services "volume"; service-actions "volume"; }"#,
        r#"{ services "system" "system"; }"#,
        r#"{ services "system"; services "system"; }"#,
        r#"{ services "system" write=#true; }"#,
    ] {
        let body = format!(r#"recipe "facts" profile="observer" {bad}"#);
        assert!(parse(&body).is_err(), "accepted {body}");
    }
}

#[test]
fn policy_refuses_ambiguous_or_escalating_configuration() {
    for bad in [
        r#"recipe "x" profile="shared-x" group=7"#,
        r#"recipe "x" profile="confined-x""#,
        r#"recipe "x" profile="confined-x" group=0"#,
        r#"recipe "x" profile="operator""#,
        r#"recipe "x" profile="observer" { publish "screen-capture"; }"#,
        r#"recipe "x" profile="observer" { request "clipboard"; }"#,
        r#"recipe "x" profile="shared-x" { request "inject"; }"#,
        r#"recipe "x" profile="shared-x" { request "clipboard"; request "clipboard"; }"#,
        r#"recipe "x" profile="shared-x"; recipe "x" profile="shared-x""#,
        r#"application "registered:a" recipe="missing""#,
        r#"application "desktop:../a.desktop" recipe="x"; recipe "x" profile="shared-x""#,
        r#"application "/bin/a" recipe="x"; recipe "x" profile="shared-x""#,
        r#"application "registered:a" recipe="x"; application "registered:a" recipe="x"; recipe "x" profile="shared-x""#,
        r#"recipe "x" profile="shared-x" developer-launch="true""#,
        r#"recipe "x" profile="shared-x" developer-launch=#true"#,
        r#"recipe "x" profile="shared-x" authority="admin""#,
    ] {
        assert!(parse(bad).is_err(), "accepted {bad}");
    }
}

#[test]
fn naming_sources_stay_under_the_trusted_configuration_root() {
    for bad in ["/tmp/x", "../x", "a/../x", "a//x", "./x", "a/", ""] {
        assert!(
            parse(&format!(
                "recipe \"x\" profile=\"shared-x\" source=\"{bad}\""
            ))
            .is_err(),
            "accepted {bad}"
        );
    }
    let valid = parse(r#"recipe "x" profile="shared-x" source="recipes/x.ns""#).unwrap();
    assert_eq!(
        valid.session.namespace_policy.recipes["x"]
            .source
            .as_deref(),
        Some("recipes/x.ns")
    );
}

#[test]
fn recipe_and_identity_counts_are_bounded_and_reload_requires_restart() {
    let mut body = String::new();
    for i in 0..MAX_NAMESPACE_RECIPES {
        body.push_str(&format!("recipe \"r{i}\" profile=\"shared-x\";\n"));
    }
    for i in 0..MAX_NAMESPACE_APPLICATIONS {
        body.push_str(&format!(
            "application \"desktop:a{i}.desktop\" recipe=\"r0\";\n"
        ));
    }
    let config = parse(&body).unwrap();
    assert!(parse(&format!("{body} recipe \"extra\" profile=\"shared-x\";\n")).is_err());
    assert!(
        parse(&format!(
            "{body} application \"desktop:extra.desktop\" recipe=\"r0\";\n"
        ))
        .is_err()
    );
    let default = parse("").unwrap();
    assert_eq!(
        default.session.namespace_policy,
        NamespacePolicyConfig::default()
    );
    assert!(CoreConfigDelta::between(&default, &config).restart_required);
    assert!(!CoreConfigDelta::between(&config, &config).restart_required);
}

#[test]
fn independent_observers_require_explicit_bounded_issuer_policy() {
    let source = r#"schema 2
session {
    namespace-policy grant-limit=8 {
        application "registered:terminal" recipe="terminal"
        issuer "registered:terminal" maximum=3 {
            issue "inspect" seconds=120
        }
        recipe "terminal" profile="confined-x" group=7
        recipe "inspect" profile="observer" independent=#true
    }
}
"#;
    let read = |s: &str| parse_core_config(s.as_bytes(), ConfigGeneration::INITIAL);
    let configured = read(source).unwrap();
    let policy = &configured.session.namespace_policy;
    assert_eq!(policy.grants.maximum, 8);
    let issuer = &policy.grants.issuers["registered:terminal"];
    assert_eq!(issuer.maximum, 3);
    assert_eq!(issuer.lifetimes["inspect"].as_secs(), 120);
    let ordinary = parse(r#"recipe "terminal" profile="confined-x" group=7"#).unwrap();
    assert_eq!(
        ordinary.session.namespace_policy.grants,
        GrantPolicy::default()
    );
    assert!(
        CoreConfigDelta::between(&configured, &read(&source.replace("120", "90")).unwrap())
            .restart_required
    );
    for (from, to) in [
        (r#"profile="confined-x" group=7"#, r#"profile="shared-x""#),
        ("grant-limit=8", ""),
        ("grant-limit=8", "grant-limit=17"),
        ("maximum=3", ""),
        ("maximum=3", "maximum=9"),
        ("seconds=120", ""),
        ("seconds=120", "seconds=0"),
        ("seconds=120", "seconds=120; issue \"inspect\" seconds=5"),
        ("independent=#true", ""),
        ("profile=\"observer\"", "profile=\"shared-x\""),
        (
            "independent=#true",
            "independent=#true developer-launch=#true",
        ),
        ("independent=#true", "independent=#true source=\"foreign\""),
        (
            "independent=#true",
            "independent=#true { capture-output \"DP-1\"; }",
        ),
        ("recipe=\"terminal\"", "recipe=\"inspect\""),
        (
            "issuer \"registered:terminal\"",
            "issuer \"registered:other\"",
        ),
        ("issue \"inspect\"", "issue \"unknown\""),
    ] {
        assert!(read(&source.replace(from, to)).is_err(), "{from} -> {to}");
    }
}

#[test]
fn a_native_recipe_has_no_group_and_approves_no_capture() {
    let config = parse(r#"recipe "draw" profile="native" { request "clipboard"; }"#).unwrap();
    let recipe = &config.session.namespace_policy.recipes["draw"];
    assert_eq!(recipe.profile, NamespaceRecipeProfile::Native);
    assert_eq!(recipe.request, [RecipePortalCapability::Clipboard]);
    let loaded = LoadedNamespaceRecipe::load(recipe, std::path::Path::new("/")).unwrap();
    assert!(loaded.source().contains("mount application application"));
    assert!(!loaded.source().contains("x11") && !loaded.source().contains("inspection"));
    for refused in [
        r#"recipe "draw" profile="native" group=7"#,
        r#"recipe "draw" profile="native" { capture-output "DP-1"; }"#,
        r#"recipe "draw" profile="native" independent=#true"#,
    ] {
        assert!(parse(refused).is_err(), "{refused}");
    }
}

#[test]
fn a_recipe_with_windows_of_its_own_can_be_kept_from_an_agent() {
    let open = parse(r#"recipe "prompt" profile="native""#).unwrap();
    assert!(open.session.namespace_policy.agent_never.is_empty());
    let kept = parse(r#"recipe "prompt" profile="native" agent-access="never""#).unwrap();
    assert!(kept.session.namespace_policy.agent_never.contains("prompt"));
    assert_eq!(kept.session.namespace_policy.kept_groups().count(), 0);
    // Such as when the login is running: the change waits for the next.
    assert!(CoreConfigDelta::between(&open, &kept).restart_required);
    let group = r#"recipe "p" profile="confined-x" group=7 agent-access="never""#;
    for good in [
        group.to_owned(),
        format!("{group}\n{}", group.replace("\"p\"", "\"q\"")),
        format!("{group}\nrecipe \"q\" profile=\"confined-x\" group=8"),
    ] {
        let kept = parse(&good).unwrap();
        let groups = kept.session.namespace_policy.kept_groups();
        assert!(groups.collect::<Vec<_>>().iter().all(|group| *group == 7));
    }
    for bad in [
        r#"recipe "p" profile="native" agent-access="always""#,
        r#"recipe "p" profile="native" agent-access=#true"#,
        r#"recipe "p" profile="shared-x" agent-access="never""#,
        r#"recipe "p" profile="confined-x" group=7 agent-access="always""#,
        // A program that the mark does not cover would be in the same group.
        &format!("{group}\nrecipe \"q\" profile=\"confined-x\" group=7"),
        &format!("{group} developer-launch=#true"),
        &format!("{group} {{ request \"clipboard\"; }}"),
        &format!("{group} {{ publish \"clipboard\"; }}"),
        r#"recipe "p" profile="observer" agent-access="never""#,
    ] {
        assert!(parse(bad).is_err(), "accepted {bad}");
    }
}
