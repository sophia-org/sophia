use super::*;

#[test]
fn retired_startup_output_proof_is_refused() {
    assert!(
        isolated_session_config(&[
            "--no-config".into(),
            "--output-proof-rollback-after-apply".into(),
        ])
        .unwrap_err()
        .to_string()
        .contains("--output-proof-rollback-after-apply is retired")
    );
}

#[test]
fn output_process_selection_is_explicit_and_bounded() {
    let base = vec![
        "--wm-process=/usr/bin/true".to_owned(),
        "--native-scanout".to_owned(),
    ];
    let mut args = base.clone();
    args.extend([
        "--output-process=/usr/bin/true".into(),
        "--output-process-arg=list".into(),
    ]);
    // Valid selection reaches the separate physical-startup gate. Ordinary
    // tests do not opt into native discovery just to parse these arguments.
    assert!(
        isolated_session_config(&args)
            .unwrap_err()
            .to_string()
            .contains("SOPHIA_RUN_REAL_ATOMIC_SCANOUT_SMOKE")
    );
    assert!(
        isolated_session_config(&["--wm-process=/usr/bin/true".into()])
            .unwrap()
            .output_process
            .is_none()
    );
    for (extra, expected) in [
        (
            vec!["--output-process=relative".to_owned()],
            "absolute path",
        ),
        (
            vec!["--output-process-arg=list".to_owned()],
            "requires --output-process",
        ),
        (
            vec![
                "--output-process=/usr/bin/true".to_owned(),
                format!("--output-process-arg={}", "x".repeat(4097)),
            ],
            "at most 64",
        ),
    ] {
        let mut args = base.clone();
        args.extend(extra);
        assert!(
            isolated_session_config(&args)
                .unwrap_err()
                .to_string()
                .contains(expected)
        );
    }
    assert!(
        isolated_session_config(&[
            "--wm-process=/usr/bin/true".into(),
            "--output-process=/usr/bin/true".into()
        ])
        .unwrap_err()
        .to_string()
        .contains("native scanout")
    );
}

#[test]
fn retired_shell_wire_selection_is_refused() {
    assert!(
        isolated_session_config(&["--no-config".into(), "--shell-transport=9p2000.L".into(),])
            .unwrap_err()
            .to_string()
            .contains("--shell-transport is retired")
    );
}

#[test]
fn wm_transport_defaults_to_files_and_refuses_retired_ipc() {
    use crate::live_session::WmTransportSelection;
    let base = vec![
        "--wm-process=/usr/bin/true".to_owned(),
        "--wm-interface=sophia_wm_v1".to_owned(),
    ];
    assert_eq!(
        isolated_session_config(&base).unwrap().wm_transport,
        WmTransportSelection::NineP2000L
    );
    let mut args = base.clone();
    args.push("--wm-transport=9p2000.L".into());
    assert_eq!(
        isolated_session_config(&args).unwrap().wm_transport,
        WmTransportSelection::NineP2000L
    );
    for flag in ["current-ipc", "auto", "9p", "sophia_wm_v1", ""] {
        let mut args = base.clone();
        args.push(format!("--wm-transport={flag}"));
        assert!(
            isolated_session_config(&args)
                .unwrap_err()
                .to_string()
                .contains("--wm-transport expects")
        );
    }
    assert!(
        isolated_session_config(&[
            "--no-config".to_owned(),
            "--wm-transport=9p2000.L".to_owned()
        ])
        .unwrap_err()
        .to_string()
        .contains("--wm-transport requires")
    );
}

#[test]
fn selected_wm_socket_does_not_change_profile_output_or_checkpoint_grants() {
    use crate::live_session::WmTransportSelection;
    let mut config = isolated_session_config(&["--wm-process=/usr/bin/true".to_owned()]).unwrap();
    let default = public_policy_launch_spec(
        &config,
        "/usr/bin/true",
        std::path::Path::new("/tmp/wm-endpoint/wm.sock"),
        std::path::Path::new("/tmp/wm-checkpoint/state"),
        std::path::Path::new("/tmp/wm-profile/candidate"),
        true,
    )
    .unwrap();
    config.wm_transport = WmTransportSelection::NineP2000L;
    let files = public_policy_launch_spec(
        &config,
        "/usr/bin/true",
        std::path::Path::new("/tmp/wm-endpoint/wm.sock"),
        std::path::Path::new("/tmp/wm-checkpoint/state"),
        std::path::Path::new("/tmp/wm-profile/candidate"),
        true,
    )
    .unwrap();
    assert_eq!(default.protection_domain, files.protection_domain);
    assert_eq!(default.args, files.args);
    assert_eq!(files.environment, default.environment);
    assert!(
        files
            .environment
            .iter()
            .any(|(key, _)| key == "SOPHIA_WM_9P_SOCKET")
    );
    assert!(
        !files
            .environment
            .iter()
            .any(|(key, _)| key == "SOPHIA_WM_SOCKET")
    );
    assert_eq!(config.wm_transport.wire_name(), "sophia_wm_fs_v1");
}

#[test]
fn wm_launch_selection_never_falls_back() {
    use crate::live_session::WmLaunch;
    assert_eq!(WmLaunch::parse(&[], false).unwrap(), WmLaunch::Bubblewrap);
    assert_eq!(
        WmLaunch::parse(&["--wm-launch=bubblewrap".into()], true).unwrap(),
        WmLaunch::Bubblewrap
    );
    for arg in ["--wm-launch", "--wm-launch=", "--wm-launch=auto"] {
        assert!(WmLaunch::parse(&[arg.into()], true).is_err());
    }
    for name in ["native", "private-bubblewrap"] {
        let arg = format!("--wm-launch={name}");
        assert!(WmLaunch::parse(std::slice::from_ref(&arg), false).is_err());
        assert!(WmLaunch::parse(&[arg.clone(), "--wm-launch=bubblewrap".into()], true).is_err());
        #[cfg(not(all(target_os = "linux", feature = "experimental-linux-wm")))]
        assert!(WmLaunch::parse(&[arg], true).is_err());
    }
}

#[cfg(all(target_os = "linux", feature = "experimental-linux-wm"))]
#[test]
fn private_wm_launch_has_no_named_endpoint_or_profile_grants() {
    use sophia_runtime::{ProtectionDomainRole, ProtectionDomainSpec, ProtectionPath};
    for (name, backend) in [
        ("native", ProtectionDomainSpec::linux_wm_probe()),
        (
            "private-bubblewrap",
            ProtectionDomainSpec::bubblewrap([ProtectionDomainRole::SpatialPolicy]).unwrap(),
        ),
    ] {
        let mut args = vec![
            "--wm-process=/usr/bin/true".into(),
            format!("--wm-launch={name}"),
            "--bubblewrap=/usr/bin/false".into(),
            "--session-mode=normal".into(),
            "--factotum-agent=/usr/bin/false".into(),
            "--factotum-pam-helper=/usr/bin/false".into(),
        ];
        let backend = if name == "private-bubblewrap" {
            backend.bubblewrap_path("/usr/bin/false")
        } else {
            backend
        };
        let config = isolated_session_config(&args).unwrap();
        let launch = PreparedPublicPolicyLaunch::new(&config).unwrap();
        let key = sophia_config::DesktopProfileActivationKey::from(&config.desktop_profile);
        assert!(
            bind_public_policy_transport(&launch.directory, None, config.wm_transport).is_err()
        );
        let transport =
            bind_public_policy_transport(&launch.directory, Some(key), config.wm_transport)
                .unwrap();
        assert!(!transport.socket_path().exists());
        let spec = public_policy_launch_spec(
            &config,
            "/usr/bin/true",
            transport.socket_path(),
            &launch.directory.checkpoint_path(),
            std::path::Path::new("/candidate"),
            true,
        )
        .unwrap();
        assert!(spec.environment.is_empty());
        assert_eq!(
            spec.protection_domain,
            Some(
                backend
                    .path(ProtectionPath::read_only("/usr/bin/true"))
                    .unwrap()
            )
        );
        args.push("--wm-process-arg=unexpected".into());
        assert!(isolated_session_config(&args).is_err());
    }
}
