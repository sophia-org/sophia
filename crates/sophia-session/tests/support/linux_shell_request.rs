//! Real reservation, role sockets and reader grants. No launch, devices or
//! cgroup required. No hand-written domain evidence or supplied peer PID.
use super::*;
use crate::live_session::c_sdk_fixture_process::Scratch;
use crate::live_session::metadata_shell::component_launch::ShellComponentLaunch;
use sophia_config::{
    ServiceName, ShellComponentConfig, ShellComponentEdge, ShellComponentReservation, ShellGpuMode,
};
use sophia_protocol::service_files::ServiceId;
use sophia_runtime::linux_shell::{ReservedSocket, ShellInputs};
use sophia_runtime::service_files::HostServices;
use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};

const GRANTED: ShellContentAdmissionPolicy = ShellContentAdmissionPolicy::Granted {
    discrete_input: true,
};

fn assert_socket(socket: &ReservedSocket, path: &Path) {
    assert_eq!(socket.path(), path);
    let meta = fs::symlink_metadata(path).unwrap();
    assert_eq!(socket.identity().unwrap(), (meta.dev(), meta.ino()));
}

struct Pair {
    owner: ShellComponentProcesses,
    launches: LaunchCoordinator,
    root: Scratch,
}

impl ShellComponentProcesses {
    pub(crate) fn reserve_linux_shell_fixture(
        &mut self,
        slot: usize,
    ) -> Option<ComponentConnectionKey> {
        use std::os::fd::AsFd;
        let (probe, _) = std::os::unix::net::UnixStream::pair().unwrap();
        if let Err(error) = sophia_linux_peer::byte_stream::restrict(probe.as_fd()) {
            assert_eq!(
                error.raw_os_error(),
                Some(rustix::io::Errno::NOPROTOOPT.raw_os_error())
            );
            assert!(self.connections.prepare_native_pull(slot).is_err());
            assert!(
                self.attempt(slot)
                    .is_none_or(|key| self.phase(key) == Ok(ComponentConnectionPhase::Revoked))
            );
            assert!(std::env::var_os("SOPHIA_T533_REQUIRE_PASSRIGHTS").is_none());
            eprintln!("SO_PASSRIGHTS unavailable, request refused before reservation");
            return None;
        }
        self.connections.prepare_native_pull(slot).unwrap();
        Some(self.reserve_start(slot).unwrap())
    }
}

impl Pair {
    fn new() -> Self {
        let root = Scratch::new();
        fs::write(root.0.join("panel.kdl"), b"").unwrap();
        fs::set_permissions(root.0.join("panel.kdl"), fs::Permissions::from_mode(0o600)).unwrap();
        let mut owner = ShellComponentProcesses::new().unwrap();
        let launches = LaunchCoordinator::new(Default::default(), factotum::namespaces());
        for (id, role, principal, name) in [
            ("panel", ShellComponentRole::Bar, 4, "bar"),
            (
                "menu",
                ShellComponentRole::ApplicationLauncher,
                6,
                "launcher",
            ),
        ] {
            let slot = owner
                .add(
                    id,
                    role,
                    &root.0.join(id),
                    rustix::process::geteuid().as_raw(),
                )
                .unwrap();
            owner
                .authenticate(
                    slot,
                    LaunchPolicy {
                        principal,
                        namespace: principal + 1,
                        audience: principal,
                        role: ProtectionDomainRole::MetadataShell,
                    },
                    name,
                    launches.endpoint(),
                )
                .unwrap();
        }
        owner.enable_frame_transactions().unwrap();
        Self {
            owner,
            launches,
            root,
        }
    }

    fn grant_reader(&mut self, slot: usize) {
        self.owner
            .grant_services(
                slot,
                ServiceGrant {
                    host: HostServices::new(false),
                    services: vec![ServiceId::Volume],
                    actions: vec![ServiceId::Volume],
                },
                &self.root.0.join(format!("services.{slot}")),
                self.launches.endpoint(),
            )
            .unwrap();
    }

    #[track_caller]
    fn refused(&self, selection: ShellComponentConfig, key: ComponentConnectionKey) {
        let plan = plan(selection);
        assert!(plan.linux_request(&self.owner, key, GRANTED).is_err());
    }

    fn panel(&self) -> ShellComponentConfig {
        ShellComponentConfig {
            id: "panel".into(),
            role: ShellComponentRole::Bar,
            executable: "/opt/bin/lom".into(),
            config: Some(self.root.0.join("panel.kdl")),
            gpu: ShellGpuMode::Denied,
            transport: ShellTransportSelection::NineP2000L,
            reservation: Some(ShellComponentReservation {
                edge: ShellComponentEdge::Top,
                max_thickness: 24,
            }),
            services: vec![],
            service_actions: vec![],
            pointer: Default::default(),
            each_output: false,
            preferred_output: None,
        }
    }
}

fn menu() -> ShellComponentConfig {
    ShellComponentConfig {
        id: "menu".into(),
        role: ShellComponentRole::ApplicationLauncher,
        executable: "/opt/bin/bemenu-sophia".into(),
        config: None,
        gpu: ShellGpuMode::Denied,
        transport: ShellTransportSelection::NineP2000L,
        reservation: None,
        services: vec![],
        service_actions: vec![],
        pointer: Default::default(),
        each_output: false,
        preferred_output: None,
    }
}

fn plan(selection: ShellComponentConfig) -> ShellComponentLaunch {
    ShellComponentLaunch::new(selection, Some(40), None).unwrap()
}

#[test]
fn paired_requests_select_only_their_reserved_byte_stream_and_leave_the_grant_untouched() {
    let mut pair = Pair::new();
    let panel = plan(pair.panel());
    let menu = plan(menu());
    let Some(bar) = pair.owner.reserve_linux_shell_fixture(0) else {
        return;
    };
    let Some(launcher) = pair.owner.reserve_linux_shell_fixture(1) else {
        return;
    };
    let bar_request = panel.linux_request(&pair.owner, bar, GRANTED).unwrap();
    assert_eq!(bar_request.key, bar);
    assert_eq!(bar_request.executable, Path::new("/opt/bin/lom"));
    assert_socket(
        bar_request.inputs.shell(),
        &pair.root.0.join("panel/t533.9p"),
    );
    let details = bar_request.inputs.panel().unwrap();
    assert_eq!(details.config(), pair.root.0.join("panel.kdl"));
    assert_eq!(details.thickness().get(), 24);
    assert!(details.reader().is_none());
    bar_request.inputs.check_before_spawn().unwrap();
    let menu_request = menu.linux_request(&pair.owner, launcher, GRANTED).unwrap();
    assert_eq!(menu_request.key, launcher);
    assert_eq!(menu_request.executable, Path::new("/opt/bin/bemenu-sophia"));
    assert_socket(
        menu_request.inputs.shell(),
        &pair.root.0.join("menu/t533.9p"),
    );
    assert!(menu_request.inputs.panel().is_none());
    menu_request.inputs.check_before_spawn().unwrap();
    assert!(panel.linux_request(&pair.owner, launcher, GRANTED).is_err());
    assert!(menu.linux_request(&pair.owner, bar, GRANTED).is_err());
    for key in [bar, launcher] {
        use crate::launch_authentication::startup::preparation::PullProfile;
        let (grant, _, profile) = pair.owner.connections.native_pull_plan(key).unwrap();
        assert_eq!(grant.scope.connection, key.grant.connection_epoch);
        assert_eq!(grant.scope.channel, key.grant.content_grant_epoch);
        assert_eq!((grant.max_width, grant.max_height), (3840, 2160));
        let expected = if key == bar && cfg!(feature = "native-pixel-popout") {
            PullProfile::BarWithPopout
        } else {
            PullProfile::Single
        };
        assert_eq!(profile, expected);
        assert!(!pair.owner.process_retained(key));
    }
}

#[cfg(feature = "experimental-output-bindings")]
#[test]
fn each_output_fixes_two_helpers_only_for_the_selected_bar() {
    use crate::launch_authentication::startup::preparation::PullProfile;
    let mut pair = Pair::new();
    let mut selected = pair.panel();
    selected.each_output = true;
    assert!(pair.owner.select_bar_output(1, &selected).is_err());
    pair.owner.select_bar_output(0, &selected).unwrap();
    assert!(pair.owner.select_bar_output(0, &selected).is_err());
    assert!(pair.owner.enable_shell_r20(Default::default()).is_err());
    assert_eq!(
        pair.owner.connections.pull_profile(0),
        Ok(PullProfile::EachOutput)
    );
    assert_eq!(
        PullProfile::EachOutput.projection(),
        2 * PullProfile::BarWithPopout.projection()
    );
    assert_eq!(
        pair.owner.connections.pull_profile(1),
        Ok(PullProfile::Single)
    );
    // No placement queue was selected. Do not reserve or start a legacy bar.
    let result = pair
        .owner
        .start(0, |_, _| panic!("unexpected launch"), GRANTED);
    assert!(result.unwrap_err().contains("protected pixel placement"));
    assert!(pair.owner.attempt(0).is_none());

    let bar = pair.owner.connections.reserve_attempt(0).unwrap();
    let (grant, _, profile) = pair.owner.connections.native_pull_plan(bar).unwrap();
    assert_eq!(grant.capacity, 4 << 20);
    assert_eq!(profile, PullProfile::EachOutput);
    assert_eq!(
        pair.owner.select_bar_output(0, &selected),
        Err(ComponentConnectionError::Busy)
    );
    pair.owner.connections.close(bar).unwrap();
    let next = pair.owner.connections.reserve_attempt(0).unwrap();
    let (replacement, _, profile) = pair.owner.connections.native_pull_plan(next).unwrap();
    assert_eq!(profile, PullProfile::EachOutput);
    assert_ne!(replacement.scope.connection, grant.scope.connection);
    assert_ne!(replacement.scope.grant, grant.scope.grant);
}

#[test]
fn service_reader_belongs_to_the_panel_that_requested_it() {
    let mut pair = Pair::new();
    pair.grant_reader(0);
    let Some(bar) = pair.owner.reserve_linux_shell_fixture(0) else {
        return;
    };
    let Some(launcher) = pair.owner.reserve_linux_shell_fixture(1) else {
        return;
    };
    pair.refused(pair.panel(), bar);
    let mut config = pair.panel();
    config.services.push(ServiceName::Volume);
    config.service_actions.push(ServiceName::Volume);
    let panel = plan(config);
    let reader = pair.root.0.join("services.0/service-reader.sock");
    let request = panel.linux_request(&pair.owner, bar, GRANTED).unwrap();
    let details = request.inputs.panel().unwrap();
    let socket = details.reader().unwrap();
    assert_socket(socket, &reader);
    assert!(ShellInputs::launcher(socket).is_err());
    assert!(
        ShellInputs::bar(
            request.inputs.shell(),
            details.config(),
            details.thickness(),
            Some(request.inputs.shell())
        )
        .is_err()
    );
    fs::set_permissions(&reader, fs::Permissions::from_mode(0o660)).unwrap();
    assert!(panel.linux_request(&pair.owner, bar, GRANTED).is_err());
    fs::remove_file(&reader).unwrap();
    fs::hard_link(pair.root.0.join("panel/t533.9p"), &reader).unwrap();
    assert!(panel.linux_request(&pair.owner, bar, GRANTED).is_err());
    let mut config = menu();
    config.services.push(ServiceName::Volume);
    pair.refused(config, launcher);
    assert!(
        plan(menu())
            .linux_request(&pair.owner, launcher, GRANTED)
            .is_ok()
    );
}

#[test]
fn a_configured_reader_does_not_extend_the_native_launcher_profile() {
    let mut pair = Pair::new();
    pair.grant_reader(1);
    let Some(key) = pair.owner.reserve_linux_shell_fixture(1) else {
        return;
    };
    let mut config = menu();
    config.services.push(ServiceName::Volume);
    config.service_actions.push(ServiceName::Volume);
    pair.refused(config, key);
}

#[test]
fn another_private_socket_cannot_replace_either_listener_before_the_first_request() {
    for replace_reader in [false, true] {
        let mut pair = Pair::new();
        pair.grant_reader(0);
        let mut config = pair.panel();
        config.services.push(ServiceName::Volume);
        let panel = plan(config);
        let Some(bar) = pair.owner.reserve_linux_shell_fixture(0) else {
            return;
        };
        let Some(menu_key) = pair.owner.reserve_linux_shell_fixture(1) else {
            return;
        };
        let target = if replace_reader {
            pair.root.0.join("services.0/service-reader.sock")
        } else {
            pair.root.0.join("panel/t533.9p")
        };
        // Bind first so the kernel cannot reuse the original inode.
        let other = pair.root.0.join("replacement.sock");
        let _listener = std::os::unix::net::UnixListener::bind(&other).unwrap();
        fs::set_permissions(&other, fs::Permissions::from_mode(0o600)).unwrap();
        fs::rename(&other, target).unwrap();
        assert!(
            panel.linux_request(&pair.owner, bar, GRANTED).is_err(),
            "reader={replace_reader}"
        );
        assert!(
            plan(menu())
                .linux_request(&pair.owner, menu_key, GRANTED)
                .is_ok()
        );
    }
}

#[test]
fn ordinary_revoked_replaced_and_forged_reservations_are_refused() {
    let mut pair = Pair::new();
    let menu = plan(menu());
    let ordinary = pair.owner.reserve_start(1).unwrap();
    assert!(menu.linux_request(&pair.owner, ordinary, GRANTED).is_err());
    pair.owner.connections.close(ordinary).unwrap();
    let Some(first) = pair.owner.reserve_linux_shell_fixture(1) else {
        return;
    };
    assert!(menu.linux_request(&pair.owner, first, GRANTED).is_ok());
    pair.owner.connections.close(first).unwrap();
    assert!(menu.linux_request(&pair.owner, first, GRANTED).is_err());
    pair.owner.connections.cancel_panel_listener(1);
    let Some(next) = pair.owner.reserve_linux_shell_fixture(1) else {
        return;
    };
    assert!(menu.linux_request(&pair.owner, first, GRANTED).is_err());
    let mut wrong = next;
    wrong.grant.content_grant_epoch = first.grant.content_grant_epoch;
    assert!(menu.linux_request(&pair.owner, wrong, GRANTED).is_err());
    let mut wrong = next;
    wrong.grant.connection_epoch = first.grant.connection_epoch;
    assert!(menu.linux_request(&pair.owner, wrong, GRANTED).is_err());
    assert!(menu.linux_request(&pair.owner, next, GRANTED).is_ok());
}

#[test]
fn no_role_downgrade_or_unrequested_authority() {
    let mut pair = Pair::new();
    let Some(bar) = pair.owner.reserve_linux_shell_fixture(0) else {
        return;
    };
    let Some(launcher) = pair.owner.reserve_linux_shell_fixture(1) else {
        return;
    };
    let mut direct = pair.panel();
    direct.gpu = ShellGpuMode::Direct;
    let device = sophia_backend_live::LiveRenderDeviceIdentitySnapshot {
        node: "/absent/renderD128".into(),
        device: 1,
        inode: 2,
        device_number: 3,
        physical_device: "/absent/device".into(),
    };
    let direct = ShellComponentLaunch::new(direct, Some(24), Some(device)).unwrap();
    assert!(direct.linux_request(&pair.owner, bar, GRANTED).is_err());
    for policy in [
        ShellContentAdmissionPolicy::Unavailable,
        ShellContentAdmissionPolicy::Denied,
        ShellContentAdmissionPolicy::Granted {
            discrete_input: false,
        },
    ] {
        assert!(
            plan(pair.panel())
                .linux_request(&pair.owner, bar, policy)
                .is_err()
        );
        assert!(
            plan(menu())
                .linux_request(&pair.owner, launcher, policy)
                .is_err()
        );
    }
    let mut config = pair.panel();
    config.reservation.as_mut().unwrap().edge = ShellComponentEdge::Bottom;
    pair.refused(config, bar);
    let mut config = pair.panel();
    config.reservation.as_mut().unwrap().max_thickness = 0;
    pair.refused(config, bar);
    let mut config = pair.panel();
    config.config = None;
    pair.refused(config, bar);
    let mut config = menu();
    config.config = pair.panel().config;
    pair.refused(config, launcher);
    let mut config = menu();
    config.reservation = pair.panel().reservation;
    pair.refused(config, launcher);
    let mut config = pair.panel();
    config.service_actions.push(ServiceName::Volume);
    pair.refused(config, bar);
    let mut config = pair.panel();
    config.id = "other".into();
    pair.refused(config, bar);
}

#[test]
fn stale_or_absent_authentication_is_not_a_launch_grant() {
    let mut pair = Pair::new();
    let Some(bar) = pair.owner.reserve_linux_shell_fixture(0) else {
        return;
    };
    let panel = plan(pair.panel());
    let auth = &mut pair.owner.slots[bar.slot].authentication;
    auth.as_mut().unwrap().recipe.policy.audience = 6;
    assert!(panel.linux_request(&pair.owner, bar, GRANTED).is_err());
    pair.owner.slots[bar.slot].authentication = None;
    assert!(panel.linux_request(&pair.owner, bar, GRANTED).is_err());
}

#[test]
fn panel_selection_refuses_a_directory_and_preserves_a_missing_file_error() {
    let pair = Pair::new();
    let prepare = |path| {
        let mut config = pair.panel();
        config.config = Some(path);
        ShellComponentLaunch::new(config, Some(40), None)
            .err()
            .expect("invalid configuration must fail before reservation")
    };
    let directory = prepare(pair.root.0.clone());
    assert!(
        directory.to_string().contains("not a regular file"),
        "{directory}"
    );
    let missing = prepare(pair.root.0.join("missing.kdl"));
    assert_eq!(
        missing.downcast_ref::<std::io::Error>().unwrap().kind(),
        std::io::ErrorKind::NotFound
    );
}

#[test]
fn the_resolved_config_cannot_be_replaced_by_a_directory_or_another_link() {
    let mut pair = Pair::new();
    let Some(bar) = pair.owner.reserve_linux_shell_fixture(0) else {
        return;
    };
    let path = pair.root.0.join("panel.kdl");
    let alias = pair.root.0.join("selected.kdl");
    let other = pair.root.0.join("other.kdl");
    fs::write(&other, b"replacement").unwrap();
    fs::set_permissions(&other, fs::Permissions::from_mode(0o600)).unwrap();
    symlink(&path, &alias).unwrap();
    let mut config = pair.panel();
    config.config = Some(alias.clone());
    let panel = plan(config);

    // The operator's link resolves once. Changing the alias cannot redirect
    // the approved path to a second regular file.
    fs::remove_file(&alias).unwrap();
    symlink(&other, &alias).unwrap();
    let request = panel.linux_request(&pair.owner, bar, GRANTED).unwrap();
    assert_eq!(request.inputs.panel().unwrap().config(), path);

    fs::remove_file(&path).unwrap();
    assert!(panel.linux_request(&pair.owner, bar, GRANTED).is_err());
    fs::create_dir(&path).unwrap();
    assert!(panel.linux_request(&pair.owner, bar, GRANTED).is_err());
    assert!(request.inputs.check_before_spawn().is_err());
    fs::remove_dir(&path).unwrap();
    symlink(&other, &path).unwrap();
    assert!(panel.linux_request(&pair.owner, bar, GRANTED).is_err());
    assert!(request.inputs.check_before_spawn().is_err());
}

#[test]
fn changed_inputs_are_refused_after_preparation_without_affecting_the_other_slot() {
    for name in [
        "panel/t533.9p",
        "services.0/service-reader.sock",
        "panel.kdl",
    ] {
        let mut pair = Pair::new();
        pair.grant_reader(0);
        let mut config = pair.panel();
        config.services.push(ServiceName::Volume);
        let panel = plan(config);
        let launcher = plan(menu());
        let Some(bar) = pair.owner.reserve_linux_shell_fixture(0) else {
            return;
        };
        let Some(menu_key) = pair.owner.reserve_linux_shell_fixture(1) else {
            return;
        };
        let request = panel.linux_request(&pair.owner, bar, GRANTED).unwrap();
        let neighbor = launcher
            .linux_request(&pair.owner, menu_key, GRANTED)
            .unwrap();
        request.inputs.check_before_spawn().unwrap();
        let target = pair.root.0.join(name);
        // Remove the name first. A pin keeps the old inode allocated.
        let original = fs::symlink_metadata(&target).unwrap();
        fs::remove_file(&target).unwrap();
        let _replacement = if name == "panel.kdl" {
            fs::write(&target, b"changed").unwrap();
            None
        } else {
            Some(std::os::unix::net::UnixListener::bind(&target).unwrap())
        };
        fs::set_permissions(&target, original.permissions()).unwrap();
        let replaced = fs::symlink_metadata(&target).unwrap();
        assert_eq!(replaced.uid(), original.uid());
        assert_eq!(replaced.mode(), original.mode());
        assert_ne!(replaced.ino(), original.ino());
        assert_eq!(
            request.inputs.check_before_spawn().unwrap_err().kind(),
            std::io::ErrorKind::InvalidData,
            "{name}"
        );
        neighbor.inputs.check_before_spawn().unwrap();
        assert!(!pair.owner.process_retained(bar));
        assert!(!pair.owner.process_retained(menu_key));
    }
}

#[test]
fn a_pin_does_not_preserve_permission_to_a_now_shared_input() {
    let mut pair = Pair::new();
    pair.grant_reader(0);
    let mut config = pair.panel();
    config.services.push(ServiceName::Volume);
    let panel = plan(config);
    let Some(bar) = pair.owner.reserve_linux_shell_fixture(0) else {
        return;
    };
    let request = panel.linux_request(&pair.owner, bar, GRANTED).unwrap();
    for name in [
        "panel/t533.9p",
        "services.0/service-reader.sock",
        "panel.kdl",
    ] {
        let path = pair.root.0.join(name);
        fs::set_permissions(&path, fs::Permissions::from_mode(0o660)).unwrap();
        assert_eq!(
            request.inputs.check_before_spawn().unwrap_err().kind(),
            std::io::ErrorKind::PermissionDenied,
            "{name}"
        );
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        request.inputs.check_before_spawn().unwrap();
    }
}

#[cfg(feature = "experimental-linux-shell")]
#[test]
fn direct_start_requires_placement_before_reserving_or_starting_a_component() {
    let mut pair = Pair::new();
    let err = pair
        .owner
        .start_linux_shell(1, &plan(menu()), GRANTED)
        .unwrap_err();
    assert!(err.contains("protected pixel placement"), "{err}");
    assert!(pair.owner.attempt(1).is_none());
}

#[cfg(feature = "experimental-linux-shell")]
#[path = "linux_shell_guest.rs"]
mod guest;
