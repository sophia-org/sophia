//! Session owns the namespace. An older profile cannot select another executable.
use super::session_config_tests::isolated_session_config;
use super::*;

#[test]
fn ordinary_launches_use_the_builtin_namespace() {
    let config = isolated_session_config(&[]).unwrap();
    assert_eq!(
        config.service_launcher,
        service_provider::Launcher::Namespace
    );
    assert_eq!(WmLaunch::parse(&[], false).unwrap(), WmLaunch::Namespace);
}

#[test]
fn obsolete_overrides_are_refused_before_startup() {
    for option in [
        "--bubblewrap",
        "--bubblewrap=/usr/bin/true",
        "--bubblewrap=",
        "--service-launch=bubblewrap",
        "--wm-launch=bubblewrap",
        "--wm-launch=private-bubblewrap",
    ] {
        assert!(
            isolated_session_config(&[option.into()]).is_err(),
            "{option}"
        );
    }
}

#[test]
fn an_ordinary_wm_has_only_its_named_grants() {
    let config = isolated_session_config(&[
        "--wm-process=/usr/bin/true".into(),
        "--wm-interface=sophia_wm_v1".into(),
    ])
    .unwrap();
    let spec = public_policy_launch_spec(
        &config,
        "/usr/bin/true",
        std::path::Path::new("/run/user/1000/sophia/policy/endpoint/wm.sock"),
        std::path::Path::new("/run/user/1000/sophia/policy/checkpoint/policy.checkpoint"),
        std::path::Path::new("/run/user/1000/sophia/policy/policy.profile.kdl"),
        false,
    )
    .unwrap();
    let domain = spec.protection_domain.unwrap();
    assert!(
        domain
            .roles()
            .contains(&sophia_runtime::ProtectionDomainRole::SpatialPolicy)
    );
    assert_eq!(
        domain.network(),
        sophia_runtime::ProtectionNetworkAccess::Denied
    );
    assert!(
        domain
            .paths()
            .iter()
            .all(|p| p.destination.starts_with("/run/user/1000/sophia/policy"))
    );
}
