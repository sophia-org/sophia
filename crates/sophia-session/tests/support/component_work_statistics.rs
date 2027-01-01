use super::*;
use std::ffi::OsStr;

#[test]
fn bar_time_zone_only_uses_a_name_in_the_system_zone_database() {
    for zone in ["America/New_York", "Etc/GMT+5", "UTC"] {
        let path = Path::new("/usr/share/zoneinfo").join(zone);
        assert_eq!(zoneinfo_name(&path), Some(zone));
    }
    for other in [
        "/etc/localtime",
        "/usr/share/zoneinfo",
        "/usr/share/zoneinfo-old/UTC",
        "/usr/share/zoneinfo/../UTC",
        "/usr/share/zoneinfo/zone.tab",
        "/usr/share/zoneinfo/bad name",
    ] {
        assert_eq!(zoneinfo_name(Path::new(other)), None);
    }
}

#[test]
fn shell_work_statistics_forward_only_the_exact_opt_in() {
    let spec = ProcessLaunchSpec::new("/usr/bin/true")
        .arg("--serve")
        .env("SOPHIA_SHELL_9P_SOCKET", "/private/shell.sock")
        .protection_domain(
            ProtectionDomainSpec::linux_namespace([ProtectionDomainRole::MetadataShell]).unwrap(),
        );
    for value in [
        None,
        Some(""),
        Some("0"),
        Some("true"),
        Some("01"),
        Some("1 "),
    ] {
        assert_eq!(
            with_work_statistics(spec.clone(), value.map(OsStr::new)),
            spec,
        );
    }
    assert_eq!(
        with_work_statistics(spec.clone(), Some(OsStr::new("1"))),
        spec.env(WORK_STATS_ENV, "1"),
    );
}

#[cfg(all(
    feature = "experimental-panel-loan",
    target_os = "linux",
    target_pointer_width = "64",
    target_has_atomic = "64"
))]
#[test]
fn only_sheet_selection_omits_serve() {
    let executable = Path::new("/opt/example/component");
    let socket = Path::new("/private/shell.sock");
    let plan = ShellComponentLaunch::new(
        ShellComponentConfig {
            id: "bar".into(),
            role: ShellComponentRole::Bar,
            executable: executable.to_owned(),
            config: None,
            gpu: sophia_config::ShellGpuMode::Denied,
            reservation: None,
            transport: sophia_config::ShellTransportSelection::NineP2000L,
            services: Vec::new(),
            service_actions: Vec::new(),
            pointer: Default::default(),
            each_output: false,
            preferred_output: None,
        },
        Some(24),
        None,
    )
    .unwrap();
    let key = ComponentConnectionKey {
        slot: 0,
        grant: sophia_protocol::ContentGrant {
            connection_epoch: 11,
            content_grant_epoch: 12,
        },
    };
    let (ordinary, _) = plan.prepare(key, socket).unwrap();
    assert_eq!(ordinary.args, [OsStr::new("--serve")]);
    let (transfer, _) = plan
        .prepare_program(key, socket, ComponentProgram::Serve(executable))
        .unwrap();
    assert_eq!(transfer, ordinary);
    let (sheet, _) = plan
        .prepare_program(key, socket, ComponentProgram::Sheet(executable))
        .unwrap();
    assert!(sheet.args.is_empty(), "{:?}", sheet.args);
    let mut expected = ordinary;
    expected.args.clear();
    expected.protection_domain = Some(
        expected
            .protection_domain
            .take()
            .unwrap()
            .path(ProtectionPath::read_only("/run/sophia-panel"))
            .unwrap(),
    );
    assert_eq!(sheet, expected);
}
