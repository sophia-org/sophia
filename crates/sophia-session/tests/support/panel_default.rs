#![cfg(all(test, target_os = "linux"))]
use super::*;

const POLICY: ShellContentAdmissionPolicy = ShellContentAdmissionPolicy::Granted {
    discrete_input: true,
};

fn bar() -> ShellComponentConfig {
    ShellComponentConfig {
        id: "panel".into(),
        role: ShellComponentRole::Bar,
        transport: sophia_config::ShellTransportSelection::NineP2000L,
        services: Vec::new(),
        service_actions: Vec::new(),
        pointer: Default::default(),
        each_output: false,
        preferred_output: None,
        executable: "/opt/release/bin/bar".into(),
        config: None,
        gpu: ShellGpuMode::Direct,
        reservation: None,
    }
}

#[test]
fn panel_default_has_no_runtime_selector_or_implicit_digest() {
    for (text, cause) in [
        (None, "no_digest"),
        (Some(""), "no_digest"),
        (Some("a"), "bad_digest"),
        (
            Some("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdeF"),
            "bad_digest",
        ),
    ] {
        assert_eq!(choose(&[bar()], POLICY, text, |_, _| panic!()), Err(cause));
    }
    if option_env!("SOPHIA_T533_PANEL_SHA256").is_none() {
        assert!(Pilot::configured(&[bar()], POLICY).is_none());
    }
}

#[test]
fn panel_default_checks_exact_sibling_and_digest_before_spending() {
    let hex = "ab".repeat(32);
    let selected = bar();
    assert_eq!(
        choose(
            std::slice::from_ref(&selected),
            POLICY,
            Some(&hex),
            |_, _| false
        ),
        Err("program")
    );
    let (slot, path) = choose(
        std::slice::from_ref(&selected),
        POLICY,
        Some(&hex),
        |path, d| {
            assert_eq!(path, Path::new("/opt/release/bin/bar-panel-trial"));
            assert_eq!(d, [0xab; 32]);
            true
        },
    )
    .unwrap();
    let mut pilot = Pilot::select(slot, "observe").unwrap();
    pilot.program = Some(path.clone());
    assert!(pilot.take_program(slot + 1, &selected.executable).is_none());
    assert_eq!(pilot.take_program(slot, &selected.executable), Some(path));
    assert!(!pilot.selects(slot));
    pilot.started(slot, None, Instant::now());
    assert_eq!(pilot.stage, Stage::Rollback);
    assert!(pilot.take_program(slot, &selected.executable).is_none());
    pilot.fail("launch");
    assert_eq!(pilot.stage, Stage::Ordinary);
    assert_eq!(selected.executable, Path::new("/opt/release/bin/bar"));
}

#[test]
fn panel_default_requires_one_admitted_direct_bar() {
    let hex = "01".repeat(32);
    let check = |items: &[ShellComponentConfig], policy| {
        choose(items, policy, Some(&hex), |_, _| panic!()).unwrap_err()
    };
    assert_eq!(check(&[], POLICY), "role");
    assert_eq!(check(&[bar(), bar()], POLICY), "role");
    assert_eq!(
        check(&[bar()], ShellContentAdmissionPolicy::Denied),
        "policy"
    );
    assert_eq!(
        check(
            &[bar()],
            ShellContentAdmissionPolicy::Granted {
                discrete_input: false
            }
        ),
        "policy"
    );
    assert_eq!(
        check(
            &[ShellComponentConfig {
                role: ShellComponentRole::ApplicationLauncher,
                ..bar()
            }],
            POLICY
        ),
        "role"
    );
    assert_eq!(
        check(
            &[ShellComponentConfig {
                gpu: ShellGpuMode::Denied,
                ..bar()
            }],
            POLICY
        ),
        "gpu"
    );
    assert_eq!(
        check(
            &[ShellComponentConfig {
                executable: "bar".into(),
                ..bar()
            }],
            POLICY
        ),
        "program"
    );
}
