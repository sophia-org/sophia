//! The extracted Bubblewrap command and the exclusive application role. The
//! argument builder is private, so these sit beside it: an existing role's
//! command must be exactly the argument list it always was, with nothing
//! added to the host environment Bubblewrap itself inherits, and no
//! supervised process may be launched into an application domain.
#![cfg(test)]
use super::*;

const EXISTING_ROLES: [ProtectionDomainRole; 8] = [
    ProtectionDomainRole::SpatialPolicy,
    ProtectionDomainRole::MetadataShell,
    ProtectionDomainRole::MetadataBroker,
    ProtectionDomainRole::PortalBroker,
    ProtectionDomainRole::ApplicationFrontend,
    ProtectionDomainRole::OutputAuthority,
    ProtectionDomainRole::LockProvider,
    ProtectionDomainRole::ServiceProvider,
];

const SUPERVISED: [SupervisedProcessKind; 9] = [
    SupervisedProcessKind::WindowManager,
    SupervisedProcessKind::PortalBroker,
    SupervisedProcessKind::MetadataBroker,
    SupervisedProcessKind::Shell,
    SupervisedProcessKind::OutputAuthority,
    SupervisedProcessKind::LockProvider,
    SupervisedProcessKind::SophiaXAuthority,
    SupervisedProcessKind::NamespaceClient,
    SupervisedProcessKind::ServiceProvider,
];

#[test]
fn peer_readiness_retains_an_already_exited_process_status() {
    let mut child = Command::new("/usr/bin/sh")
        .args(["-c", "exit 17"])
        .spawn()
        .unwrap();
    let pid = child.id();
    let status = child.wait().unwrap();
    assert_eq!(
        wait_for_bubblewrap_peer(&mut child, pid),
        Err(ProtectionDomainLaunchError::ExitedBeforeReady {
            process: pid,
            status
        }),
        "readiness must retain the typed exit, not turn it into a string-only failure"
    );
}

#[test]
fn working_directory_never_adds_a_host_binding() {
    let domain = ProtectionDomainSpec::bubblewrap([ProtectionDomainRole::NamespaceClient]).unwrap();
    let program = Path::new("/usr/bin/true");
    let base = ProcessLaunchSpec::new(program);
    let original = bubblewrap_arguments(&base, &domain, program, None).unwrap();
    let mut expected = original.clone();
    let position = expected.iter().position(|arg| arg == "--chdir").unwrap() + 1;
    expected[position] = "/not-visible-on-purpose".into();
    let selected = base.clone().current_dir("/not-visible-on-purpose");
    assert_eq!(
        bubblewrap_arguments(&selected, &domain, program, None).unwrap(),
        expected,
        "selecting a working directory must not grant visibility"
    );
    for path in ["relative", "/tmp/../host"] {
        let selected = base.clone().current_dir(path);
        assert!(matches!(
            bubblewrap_arguments(&selected, &domain, program, None),
            Err(ProtectionDomainLaunchError::InvalidWorkingDirectory(_))
        ));
    }
}

#[test]
fn every_existing_role_builds_exactly_its_argument_list() {
    assert!(
        Path::new(DEFAULT_BUBBLEWRAP_PATH).is_file(),
        "command compatibility proof requires Bubblewrap"
    );
    let program = Path::new("/usr/bin/true");
    let grant = std::env::current_exe().unwrap();
    let grant = grant.parent().unwrap();
    for role in EXISTING_ROLES {
        let domain = ProtectionDomainSpec::bubblewrap([role])
            .unwrap()
            .path(ProtectionPath::read_only(grant))
            .unwrap();
        let launch = ProcessLaunchSpec::new(program)
            .arg("--fixture")
            .env("SOPHIA_FIXTURE", "1");
        let command = bubblewrap_command(&launch, &domain, |_| {}).unwrap();
        let expected = bubblewrap_arguments(&launch, &domain, program, visible_store()).unwrap();
        assert_eq!(command.get_program(), Path::new(DEFAULT_BUBBLEWRAP_PATH));
        assert_eq!(
            command.get_args().collect::<Vec<_>>(),
            expected.iter().map(OsString::as_os_str).collect::<Vec<_>>(),
            "{role:?}"
        );
        // The launch environment reaches the domain only through --setenv;
        // Bubblewrap's own environment is the host's, untouched.
        assert_eq!(command.get_envs().count(), 0, "{role:?}");
        assert_eq!(command.get_current_dir(), None, "{role:?}");
    }
}

#[test]
fn no_supervised_process_launches_into_an_application_domain() {
    let domain =
        ProtectionDomainSpec::bubblewrap([ProtectionDomainRole::ConfinedXApplication]).unwrap();
    // A program that does not exist: the role is refused before the program
    // is even looked at, as it was before the command was extracted.
    let launch = ProcessLaunchSpec::new("/nonexistent-sophia-application");
    for process in SUPERVISED {
        match spawn_protected_with_io(process, &launch, &domain, None, None, None, None) {
            Err(ProtectionDomainLaunchError::RoleMismatch {
                process: refused, ..
            }) => {
                assert_eq!(refused, process);
            }
            Err(other) => panic!("{process:?} reached {other:?} past the role check"),
            Ok(_) => panic!("{process:?} launched into an application domain"),
        }
    }
}

#[test]
fn the_application_role_composes_with_nothing() {
    for other in EXISTING_ROLES
        .into_iter()
        .chain([ProtectionDomainRole::NamespaceClient])
    {
        assert_eq!(
            ProtectionDomainSpec::bubblewrap([ProtectionDomainRole::ConfinedXApplication, other]),
            Err(ProtectionDomainSpecError::ExclusiveRole {
                exclusive: ProtectionDomainRole::ConfinedXApplication,
                conflicting: other,
            })
        );
    }
    assert!(ProtectionDomainSpec::bubblewrap([ProtectionDomainRole::ConfinedXApplication]).is_ok());
}

#[test]
fn namespace_clients_cannot_borrow_desktop_role_custody() {
    let role = ProtectionDomainRole::NamespaceClient;
    let client = SupervisedProcessKind::NamespaceClient;
    let domain = ProtectionDomainSpec::bubblewrap([role]).unwrap();
    let launch = ProcessLaunchSpec::new("/nonexistent-sophia-namespace-client");
    for other in EXISTING_ROLES {
        assert!(
            matches!(
                ProtectionDomainSpec::bubblewrap([role, other]),
                Err(ProtectionDomainSpecError::ExclusiveRole { .. })
            ),
            "namespace-client custody must not compose with desktop roles"
        );
        let foreign = ProtectionDomainSpec::bubblewrap([other]).unwrap();
        assert!(
            matches!(
                spawn_protected_with_io(client, &launch, &foreign, None, None, None, None),
                Err(ProtectionDomainLaunchError::RoleMismatch { .. })
            ),
            "namespace clients must not launch with another role's custody"
        );
    }
    for other in SUPERVISED.into_iter().filter(|kind| *kind != client) {
        assert!(
            matches!(
                spawn_protected_with_io(other, &launch, &domain, None, None, None, None),
                Err(ProtectionDomainLaunchError::RoleMismatch { .. })
            ),
            "desktop roles must not launch with namespace-client custody"
        );
    }
    assert!(matches!(
        spawn_protected_with_io(client, &launch, &domain, None, None, None, None),
        Err(ProtectionDomainLaunchError::InvalidExecutable(_))
    ));
}

#[test]
fn lib64_uses_only_the_two_supported_usr_targets() {
    for link in ["usr/lib64", "/usr/lib64"] {
        assert_eq!(lib64_target(Some(Path::new(link))), "usr/lib64");
    }
    for link in ["usr/lib", "/usr/lib", "/private", "usr/../etc"] {
        assert_eq!(lib64_target(Some(Path::new(link))), "usr/lib");
    }
    assert_eq!(lib64_target(None), "usr/lib");
}

#[cfg(all(
    target_os = "linux",
    target_arch = "x86_64",
    feature = "experimental-linux-wm",
    feature = "experimental-resident-transfer"
))]
#[test]
fn a_wm_and_a_pixel_source_cannot_share_a_launch() {
    let role = ProtectionDomainRole::SpatialPolicy;
    let process = SupervisedProcessKind::WindowManager;
    for domain in [
        ProtectionDomainSpec::linux_wm_probe(),
        ProtectionDomainSpec::bubblewrap([role]).unwrap(),
    ] {
        let program = std::env::current_exe().unwrap();
        let domain = domain.path(ProtectionPath::read_only(&program)).unwrap();
        let spec = ProcessLaunchSpec::new(&program).process_group();
        for reserved in [
            None,
            Some("SOPHIA_PIXEL_SOURCE_FD"),
            Some(LAUNCH_AUTH_FD_ENV),
            Some(GRANT_ISSUER_FD_ENV),
            Some("PROBE_ROLE_FD"),
        ] {
            let (_relay, channel) = LaunchChannel::reserve(1).unwrap();
            let (_owner, wm) = WmStreamHandoff::pair().unwrap();
            let mut channel = wm.attach(channel).unwrap();
            // Model a malformed internal handoff even though both public
            // attachment orders reject the second companion.
            channel.panel_source = Some(std::fs::File::open("/dev/null").unwrap().into());
            let mut launch = spec.clone();
            if let Some(name) = reserved {
                launch = launch.env(name, "9");
            }
            let result =
                spawn_protected_with_io(process, &launch, &domain, Some(channel), None, None, None);
            if reserved.is_some() {
                assert!(matches!(
                    result,
                    Err(ProtectionDomainLaunchError::ReservedEnvironment)
                ));
            } else {
                assert!(
                    matches!(result, Err(ProtectionDomainLaunchError::Spawn(ref reason)) if reason == "launch channel has multiple companions")
                );
            }
        }
    }
}

#[cfg(target_os = "linux")]
#[test]
fn only_a_provider_gets_the_host_network_and_nothing_beside_it() {
    let program = std::env::current_exe().unwrap();
    let launch = |role, process, name: Option<&str>, second: bool| {
        let domain = ProtectionDomainSpec::bubblewrap([role])
            .unwrap()
            .path(ProtectionPath::read_only(&program))
            .unwrap();
        let mut spec = ProcessLaunchSpec::new(&program).process_group();
        if let Some(name) = name {
            spec = spec.env(name, "9");
        }
        let (_relay, channel) = LaunchChannel::reserve(1).unwrap();
        let mut channel = HostNetwork::open().unwrap().attach(channel).unwrap();
        if second {
            channel.issuer = Some(std::fs::File::open("/dev/null").unwrap().into());
        }
        spawn_protected_with_io(process, &spec, &domain, Some(channel), None, None, None)
            .map(drop)
            .unwrap_err()
    };
    let provider = ProtectionDomainRole::ServiceProvider;
    let kind = SupervisedProcessKind::ServiceProvider;
    assert!(matches!(
        launch(
            ProtectionDomainRole::MetadataShell,
            SupervisedProcessKind::Shell,
            None,
            false
        ),
        ProtectionDomainLaunchError::RoleMismatch { required, .. } if required == provider
    ));
    // The reserved name is refused first, even beside a second companion.
    assert!(matches!(
        launch(provider, kind, Some(SERVICE_HOST_FD_ENV), true),
        ProtectionDomainLaunchError::ReservedEnvironment
    ));
    assert!(matches!(
        launch(provider, kind, None, true),
        ProtectionDomainLaunchError::Spawn(reason) if reason == "launch channel has multiple companions"
    ));
    let (_relay, channel) = LaunchChannel::reserve(2).unwrap();
    let channel = HostNetwork::open().unwrap().attach(channel).unwrap();
    assert!(HostNetwork::open().unwrap().attach(channel).is_err());
}

#[cfg(all(
    target_os = "linux",
    target_arch = "x86_64",
    feature = "experimental-linux-wm",
    feature = "experimental-resident-transfer"
))]
#[test]
fn the_host_network_shares_a_launch_with_neither_a_panel_nor_a_wm() {
    let reserve = || LaunchChannel::reserve(1).unwrap();
    let network = || HostNetwork::open().unwrap();
    let null = || std::fs::File::open("/dev/null").unwrap();
    // Attachment refuses a second companion in either order.
    let (_relay, mut channel) = reserve();
    channel.panel_source = Some(null().into());
    assert!(network().attach(channel).is_err());
    let (_owner, wm) = WmStreamHandoff::pair().unwrap();
    let channel = wm.attach(reserve().1).unwrap();
    assert!(network().attach(channel).is_err());
    let (_owner, wm) = WmStreamHandoff::pair().unwrap();
    assert!(wm.attach(network().attach(reserve().1).unwrap()).is_err());

    // The spawn refuses one that was put together in some other way.
    let program = std::env::current_exe().unwrap();
    for (role, process) in [
        (
            ProtectionDomainRole::ServiceProvider,
            SupervisedProcessKind::ServiceProvider,
        ),
        (
            ProtectionDomainRole::MetadataShell,
            SupervisedProcessKind::Shell,
        ),
        (
            ProtectionDomainRole::SpatialPolicy,
            SupervisedProcessKind::WindowManager,
        ),
    ] {
        let domain = ProtectionDomainSpec::bubblewrap([role])
            .unwrap()
            .path(ProtectionPath::read_only(&program))
            .unwrap();
        for panel in [true, false] {
            for reserved in [
                None,
                Some(SERVICE_HOST_FD_ENV),
                Some("SOPHIA_PIXEL_SOURCE_FD"),
                Some("PROBE_ROLE_FD"),
                Some(LAUNCH_AUTH_FD_ENV),
                Some(GRANT_ISSUER_FD_ENV),
            ] {
                let mut channel = network().attach(reserve().1).unwrap();
                let (_owner, stream) = std::os::unix::net::UnixStream::pair().unwrap();
                if panel {
                    channel.panel_source = Some(null().into());
                } else {
                    channel.role_stream = Some(stream);
                }
                let mut launch = ProcessLaunchSpec::new(&program).process_group();
                if let Some(name) = reserved {
                    launch = launch.env(name, "9");
                }
                let error = spawn_protected_with_io(
                    process,
                    &launch,
                    &domain,
                    Some(channel),
                    None,
                    None,
                    None,
                )
                .map(drop)
                .unwrap_err();
                match reserved {
                    Some(_) => assert!(matches!(
                        error,
                        ProtectionDomainLaunchError::ReservedEnvironment
                    )),
                    None => assert!(matches!(
                        error,
                        ProtectionDomainLaunchError::Spawn(reason)
                            if reason == "launch channel has multiple companions"
                    )),
                }
            }
        }
    }
}

#[cfg(all(target_os = "linux", feature = "experimental-linux-services"))]
#[test]
fn a_native_provider_reserves_the_entire_handoff_and_its_environment() {
    use sophia_protocol::service_files::ServiceId;
    let domain = ProtectionDomainSpec::linux_provider(ServiceId::Network).unwrap();
    for reserved in [
        None,
        Some(SERVICE_FD_ENV),
        Some(SERVICE_HOST_FD_ENV),
        Some("SOPHIA_PIXEL_SOURCE_FD"),
    ] {
        let (_, channel) = LaunchChannel::reserve(1).unwrap();
        let (mut channel, _stream) = channel.for_provider(ServiceId::Network).unwrap();
        assert_eq!(channel.companion_count(), 1);
        // An invalid internal request still fails before either owner can spawn.
        channel.issuer = Some(std::fs::File::open("/dev/null").unwrap().into());
        assert_eq!(channel.companion_count(), 2);
        let mut launch = ProcessLaunchSpec::new("/usr/bin/true").process_group();
        if let Some(name) = reserved {
            launch = launch.env(name, "9");
        }
        let result = spawn_protected_with_io(
            SupervisedProcessKind::ServiceProvider,
            &launch,
            &domain,
            Some(channel),
            None,
            None,
            None,
        );
        if reserved.is_some() {
            assert!(matches!(
                result,
                Err(ProtectionDomainLaunchError::ReservedEnvironment)
            ));
        } else {
            assert!(
                matches!(result, Err(ProtectionDomainLaunchError::Spawn(ref reason)) if reason == "launch channel has multiple companions")
            );
        }
    }
}
