// Real connection reservations and registry charges; no client or display launch.
use super::*;
use sophia_runtime::OwnedRingGeometry;

#[cfg(all(
    feature = "experimental-output-host",
    target_os = "linux",
    target_arch = "x86_64"
))]
#[test]
fn an_output_bar_keeps_only_its_profile_pointer_grants_and_never_downgrades() {
    use crate::live_session::c_sdk_fixture_process::Scratch;
    let root = Scratch::new();
    let mut owner = ShellComponentConnections::new().unwrap();
    let uid = rustix::process::geteuid().as_raw();
    let slot = owner
        .add("panel", ShellComponentRole::Bar, &root.0.join("panel"), uid)
        .unwrap();
    let mut selection = sophia_config::ShellComponentConfig {
        id: "panel".into(),
        role: ShellComponentRole::Bar,
        executable: "/absent/lom".into(),
        config: None,
        gpu: sophia_config::ShellGpuMode::Denied,
        transport: Default::default(),
        reservation: None,
        services: vec![],
        service_actions: vec![],
        pointer: Default::default(),
        each_output: true,
        preferred_output: None,
    };
    owner.select_bar_output(slot, &selection).unwrap();
    assert_eq!(owner.connections[slot].output_bar, Some(Default::default()));
    assert!(owner.enable_shell_r20(Default::default()).is_err());
    let key = owner.reserve_attempt(slot).unwrap();
    let evidence = ProtectionDomainEvidence {
        backend: sophia_runtime::ProtectionBackendKind::LinuxNamespace,
        supervisor_pid: std::process::id(),
        peer_pid: std::process::id(),
        roles: [sophia_runtime::ProtectionDomainRole::MetadataShell]
            .into_iter()
            .collect(),
    };
    let policy = ShellContentAdmissionPolicy::Granted {
        discrete_input: true,
    };
    assert!(matches!(
        owner.begin_negotiation(key, &evidence, Duration::from_secs(5), policy),
        Err(ComponentConnectionError::Transport(
            ShellTransportError::WrongContentGrant
        ))
    ));
    owner.close(key).unwrap();
    selection.each_output = false;
    owner.select_bar_output(slot, &selection).unwrap();
    assert!(owner.connections[slot].output_bar.is_none());
    selection.each_output = true;
    selection.pointer.press = true;
    owner.select_bar_output(slot, &selection).unwrap();
    assert_eq!(
        owner.connections[slot].output_bar,
        Some(sophia_runtime::ContentPointerPermissions {
            press: true,
            ..Default::default()
        })
    );
    assert!(owner.shell_r20.is_none());
}

#[cfg(feature = "experimental-native-frame-transaction")]
#[test]
fn frame_bar_leaves_room_for_the_edge_and_its_replacement() {
    use ShellComponentRole::{ApplicationLauncher, Bar, Dock, Edge};
    for roles in [
        &[Bar, ApplicationLauncher, Edge][..],
        &[Edge, Dock, ApplicationLauncher, Bar],
    ] {
        let root =
            std::env::temp_dir().join(format!("frame-edge-{}-{}", std::process::id(), roles.len()));
        std::fs::create_dir(&root).unwrap();
        let mut owner = ShellComponentConnections::new().unwrap();
        for (slot, &role) in roles.iter().enumerate() {
            owner
                .add(
                    &format!("role{slot}"),
                    role,
                    &root.join(slot.to_string()),
                    rustix::process::geteuid().as_raw(),
                )
                .unwrap();
        }
        owner.enable_frame_transactions().unwrap();
        let mut active = Vec::new();
        for (slot, &role) in roles.iter().enumerate() {
            let key = owner
                .reserve_attempt(slot)
                .unwrap_or_else(|err| panic!("{roles:?} {role:?} reservation: {err:?}"));
            let limits = owner.connections[slot].limits.as_ref().unwrap();
            let image = match role {
                Edge => MIB,
                _ if roles.len() == 4 => 3 * MIB,
                _ => 4 * MIB,
            };
            assert_eq!(limits.max_resource_bytes, image);
            let slots = if role == Bar { 2 } else { 1 };
            let geometry =
                OwnedRingGeometry::new(slots, limits.max_resource_bytes as usize).unwrap();
            let ring = owner
                .epochs
                .reserve_owned_ring_source(key.grant, geometry)
                .unwrap_or_else(|err| panic!("{roles:?} {role:?} image ring: {err:?}"));
            active.push((key, ring));
        }
        let charged = owner.accounting();
        #[cfg(all(
            target_os = "linux",
            target_pointer_width = "64",
            target_has_atomic = "64"
        ))]
        {
            let control = 2 * sophia_ring_transport::MAPPING_BYTES as u64;
            assert!(charged.reserved_bytes + control <= 64 * MIB);
            assert!(charged.reserved_backing_bytes + control <= 64 * MIB);
        }
        let slot = roles.iter().position(|role| *role == Edge).unwrap();
        let (old, source) = active.remove(slot);
        owner.close(old).unwrap();
        // The outstanding source and its header leave less than four images.
        assert!(matches!(
            owner.reserve_attempt(slot),
            Err(ComponentConnectionError::Transport(
                ShellTransportError::ContentStore(ContentStoreError::Budget)
            ))
        ));
        drop(source);
        let key = owner.reserve_attempt(slot).unwrap();
        assert_ne!(key.grant, old.grant);
        let geometry = OwnedRingGeometry::new(1, MIB as usize).unwrap();
        let ring = owner
            .epochs
            .reserve_owned_ring_source(key.grant, geometry)
            .unwrap();
        assert_eq!(owner.accounting().reserved_bytes, charged.reserved_bytes);
        active.push((key, ring));
        for (key, _) in active {
            owner.close(key).unwrap();
        }
        assert!(owner.collect().quiescent());
        drop(owner);
        std::fs::remove_dir_all(root).unwrap();
    }
}

#[test]
fn every_configured_role_can_register_a_default_ring_without_raising_global_budget() {
    for has_dock in [false, true] {
        let root = std::env::temp_dir().join(format!(
            "sophia-ring-headroom-{}-{has_dock}",
            std::process::id()
        ));
        std::fs::create_dir(&root).unwrap();
        let mut owner = ShellComponentConnections::new().unwrap();
        let mut keys = Vec::new();
        let mut sources = Vec::new();
        let roles = [
            ShellComponentRole::Bar,
            ShellComponentRole::ApplicationLauncher,
            ShellComponentRole::Dock,
        ];
        for (slot, role) in roles
            .into_iter()
            .take(if has_dock { 3 } else { 2 })
            .enumerate()
        {
            owner
                .add_with_transport(
                    &format!("role{slot}"),
                    role,
                    &root.join(slot.to_string()),
                    rustix::process::geteuid().as_raw(),
                    ShellTransportSelection::NineP2000L,
                )
                .unwrap();
        }
        // Reserve every resource envelope before registering any ring, matching
        // simultaneous component startup rather than a convenient serial order.
        for slot in 0..owner.connections.len() {
            keys.push(owner.reserve_attempt(slot).unwrap());
        }
        let resources = owner.accounting().reserved_bytes;
        assert_eq!(resources, if has_dock { 51 * MIB } else { 48 * MIB });
        let geometry = OwnedRingGeometry::new(1, (4 * MIB) as usize).unwrap();
        for key in &keys {
            sources.push(
                owner
                    .epochs
                    .reserve_owned_ring_source(key.grant, geometry)
                    .unwrap(),
            );
        }
        let charged = owner.accounting();
        assert_eq!(
            charged.source_bytes,
            keys.len() as u64 * geometry.source_bytes() as u64
        );
        assert_eq!(charged.reserved_bytes, resources + charged.source_bytes);
        assert!(charged.reserved_bytes <= 64 * MIB);
        assert!(charged.reserved_backing_bytes <= 64 * MIB);
        assert!(matches!(
            owner.epochs.reserve_owned_ring_source(
                keys[0].grant,
                OwnedRingGeometry::new(4, (4 * MIB) as usize).unwrap()
            ),
            Err(ContentStoreError::Budget)
        ));
        assert_eq!(owner.accounting(), charged);

        owner.close(keys[0]).unwrap();
        assert_eq!(owner.collect().retired_epochs, 1); // source custody survives close
        if has_dock {
            assert!(matches!(
                owner.reserve_attempt(0),
                Err(ComponentConnectionError::Transport(
                    ShellTransportError::ContentStore(ContentStoreError::Budget)
                ))
            ));
        }
        drop(sources.remove(0));
        assert_eq!(owner.collect().retired_epochs, 0);
        let replacement = owner.reserve_attempt(0).unwrap();
        assert_ne!(replacement.grant, keys[0].grant);
        sources.push(
            owner
                .epochs
                .reserve_owned_ring_source(replacement.grant, geometry)
                .unwrap(),
        );
        assert_eq!(owner.accounting().reserved_bytes, charged.reserved_bytes);
        for key in keys.into_iter().skip(1).chain([replacement]) {
            owner.close(key).unwrap();
        }
        drop(sources);
        assert!(owner.collect().quiescent());
        drop(owner);
        std::fs::remove_dir_all(root).unwrap();
    }
}

#[cfg(all(target_os = "linux", feature = "experimental-panel-transfer"))]
#[test]
fn shell_source_limits_survive_attempts_and_share_one_session_total() {
    use ShellComponentRole::{ApplicationLauncher, Bar, Dock};
    let root = std::env::temp_dir().join(format!("panel-sources-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let mut owner = ShellComponentConnections::new().unwrap();
    for (slot, role) in [Bar, ApplicationLauncher, Dock].into_iter().enumerate() {
        owner
            .add(
                &format!("role{slot}"),
                role,
                &root.join(slot.to_string()),
                rustix::process::geteuid().as_raw(),
            )
            .unwrap();
    }
    let old = owner.reserve_attempt(0).unwrap();
    let prior = owner.connections[0].panel_budget.clone();
    let bytes = prior.bytes.reserve(64 * MIB - 1).unwrap();
    let bar = prior.sources.reserve(16).unwrap();
    assert!(prior.sources.reserve(1).is_err());
    owner.close(old).unwrap();
    let new = owner.reserve_attempt(0).unwrap();
    assert_ne!(old.grant, new.grant);

    let next = &owner.connections[0].panel_budget;
    let second = &owner.connections[1].panel_budget;
    let third = &owner.connections[2].panel_budget;
    let last = second.bytes.reserve(1).unwrap();
    assert!(next.bytes.reserve(1).is_err());
    drop(bytes);
    assert!(next.bytes.reserve(64 * MIB).is_err());
    drop(last);
    assert!(next.bytes.reserve(64 * MIB).is_ok());

    assert!(next.sources.reserve(1).is_err());
    let launcher = second.sources.reserve(16).unwrap();
    assert!(third.sources.reserve(1).is_err());
    drop(bar);
    let dock = third.sources.reserve(1).unwrap();
    let replacement = next.sources.reserve(15).unwrap();
    assert!(next.sources.reserve(1).is_err());
    drop((replacement, dock, launcher));
    owner.close(new).unwrap();
    drop(owner);
    std::fs::remove_dir_all(root).unwrap();
}

#[cfg(all(
    feature = "experimental-target-pointer",
    target_os = "linux",
    target_arch = "x86_64"
))]
#[test]
fn revision_20_is_the_operators_choice_and_raises_only_the_bar() {
    use ShellComponentRole::{ApplicationLauncher, Bar};
    let ceilings = |owner: &ShellComponentConnections, slot: usize| {
        let limits = owner.connections[slot].limits.as_ref().unwrap();
        (limits.max_candidate_targets, limits.max_popout_extent_px)
    };
    let root = std::env::temp_dir().join(format!("bar-r20-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let uid = rustix::process::geteuid().as_raw();
    for enabled in [false, true] {
        let mut owner = ShellComponentConnections::new().unwrap();
        for (slot, role) in [Bar, ApplicationLauncher].into_iter().enumerate() {
            let path = root.join(format!("{enabled}{slot}"));
            owner.add(&format!("role{slot}"), role, &path, uid).unwrap();
        }
        if enabled {
            owner.enable_shell_r20(Default::default()).unwrap();
        }
        let bar = owner.reserve_attempt(0).unwrap();
        owner.reserve_attempt(1).unwrap();
        let raised = if enabled { (128, 2048) } else { (64, 1024) };
        assert_eq!(ceilings(&owner, 0), raised);
        assert_eq!(ceilings(&owner, 1), (64, 1024));
        // Never under a running attempt.
        assert!(matches!(
            owner.enable_shell_r20(Default::default()),
            Err(ComponentConnectionError::Busy)
        ));
        if enabled {
            // Without the paired source there is no revision 20 to serve, and
            // the bar gets no other.
            let evidence = ProtectionDomainEvidence {
                backend: sophia_runtime::ProtectionBackendKind::LinuxNamespace,
                supervisor_pid: std::process::id(),
                peer_pid: std::process::id(),
                roles: [sophia_runtime::ProtectionDomainRole::MetadataShell]
                    .into_iter()
                    .collect(),
            };
            let policy = ShellContentAdmissionPolicy::Granted {
                discrete_input: true,
            };
            assert!(matches!(
                owner.begin_negotiation(bar, &evidence, Duration::from_secs(5), policy),
                Err(ComponentConnectionError::Transport(
                    ShellTransportError::UnsupportedRevision
                ))
            ));
        }
    }
    std::fs::remove_dir_all(root).unwrap();
}

#[cfg(all(
    feature = "native-pixel-pull",
    target_os = "linux",
    target_arch = "x86_64"
))]
mod bar_selection {
    use super::*;
    use crate::launch_authentication::startup::preparation::{NativePull, PullProfile};
    use crate::live_session::{c_sdk_fixture_process::Scratch, tests::shell_file_peer::Peer};
    use sophia_protocol::{ShellV1ClientHello, shell_files::*};
    #[cfg(feature = "experimental-output-host")]
    use sophia_runtime::private_transfer::OutputPullPanels;
    use sophia_runtime::private_transfer::PullPanel;
    use std::time::Instant;

    fn bar(root: &Scratch, each: bool) -> ShellComponentConnections {
        let mut owner = ShellComponentConnections::new().unwrap();
        let slot = owner
            .add(
                "bar",
                ShellComponentRole::Bar,
                &root.0.join("bar"),
                rustix::process::geteuid().as_raw(),
            )
            .unwrap();
        assert_eq!(slot, 0);
        #[cfg(feature = "experimental-output-host")]
        if each {
            owner
                .select_bar_output(
                    slot,
                    &sophia_config::ShellComponentConfig {
                        id: "bar".into(),
                        role: ShellComponentRole::Bar,
                        executable: "/absent/bar".into(),
                        config: None,
                        gpu: sophia_config::ShellGpuMode::Denied,
                        transport: Default::default(),
                        reservation: None,
                        services: vec![],
                        service_actions: vec![],
                        pointer: Default::default(),
                        each_output: each,
                        preferred_output: None,
                    },
                )
                .unwrap();
        }
        #[cfg(not(feature = "experimental-output-host"))]
        assert!(!each);
        owner
    }

    #[cfg(feature = "experimental-output-host")]
    #[test]
    fn m26_no_source_for_first_bar() {
        use sophia_runtime::private_transfer::Failure;
        let root = Scratch::new();
        let mut owner = bar(&root, true);
        for (sources, bytes) in [
            (panel::COMPONENT_SOURCES, 0),
            (panel::COMPONENT_SOURCES - 1, 0),
            (0, 64 * MIB - 41_984_000 + 1),
        ] {
            let key = owner.reserve_attempt(0).unwrap();
            let (grant, budget, profile) = owner.native_pull_plan(key).unwrap();
            assert_eq!(profile, PullProfile::EachOutput);
            let held_sources = (sources > 0).then(|| budget.sources.reserve(sources).unwrap());
            let held_bytes = (bytes > 0).then(|| budget.bytes.reserve(bytes).unwrap());
            assert_eq!(
                OutputPullPanels::prepare(grant, &budget).err(),
                Some(Failure::Budget)
            );
            assert_eq!(
                (budget.sources.used(), budget.bytes.used()),
                (sources, bytes)
            );
            assert_eq!(
                owner.phase(key).unwrap(),
                ComponentConnectionPhase::Reserved
            );
            owner.close(key).unwrap();
            drop((held_sources, held_bytes));
            assert_eq!((budget.sources.used(), budget.bytes.used()), (0, 0));
        }
    }

    #[cfg(feature = "experimental-output-host")]
    #[test]
    #[ignore = "requires sophia-intake and 64 MiB pin allowance"]
    fn launcher_and_two_bar_sources_refuse_unfunded_replacements() {
        use sophia_runtime::{LaunchChannel, private_transfer::Failure};

        let root = Scratch::new();
        let mut owner = bar(&root, true);
        let slot = owner
            .add(
                "launcher",
                ShellComponentRole::ApplicationLauncher,
                &root.0.join("launcher"),
                rustix::process::geteuid().as_raw(),
            )
            .unwrap();
        let launcher = owner.reserve_attempt(slot).unwrap();
        let (grant, budget, profile) = owner.native_pull_plan(launcher).unwrap();
        assert_eq!(profile, PullProfile::Single);
        let (panel, launcher_exit) = PullPanel::prepare(grant, &budget).unwrap();
        owner
            .bind_native_pull(launcher, NativePull::Single(Box::new(panel)))
            .unwrap();
        assert_eq!(
            (budget.bytes.used(), budget.sources.used()),
            (12_595_200, 1)
        );

        let account = |owner: &ShellComponentConnections| {
            (
                owner.panel_accounts.bytes.used(),
                owner.panel_accounts.sources.used(),
                owner.connections[0].panel_budget.sources.used(),
                budget.sources.used(),
            )
        };
        let refuse = |owner: &mut ShellComponentConnections| {
            let before = account(owner);
            let key = owner.reserve_attempt(0).unwrap();
            let (grant, funds, profile) = owner.native_pull_plan(key).unwrap();
            assert_eq!(profile, PullProfile::EachOutput);
            assert_eq!(
                OutputPullPanels::prepare(grant, &funds).err(),
                Some(Failure::Budget)
            );
            assert_eq!(account(owner), before);
            owner.close(key).unwrap();
            assert_eq!(account(owner), before);
            assert!(!launcher_exit.reaped());
        };

        for (lost, remaining) in [(2, 46_116_864), (4, 37_720_064)] {
            let key = owner.reserve_attempt(0).unwrap();
            let (grant, funds, profile) = owner.native_pull_plan(key).unwrap();
            assert_eq!(profile, PullProfile::EachOutput);
            let (mut pair, exits) = OutputPullPanels::prepare(grant, &funds).unwrap();
            let (relay, mut channel) = LaunchChannel::reserve(key.grant.connection_epoch).unwrap();
            pair.attach(&mut channel).unwrap();
            // Keep the launch worker's prepared set across revocation. Neither
            // closing the attempt nor dropping the channel proves writer exit.
            owner.close(key).unwrap();
            let used = 54_579_200 + (lost - 2) * 4_198_400;
            assert_eq!(account(&owner), (used, lost + 1, lost, 1));
            drop(funds.bytes.reserve(64 * MIB - used).unwrap());
            assert!(funds.bytes.reserve(64 * MIB - used + 1).is_err());
            refuse(&mut owner);
            drop((pair, channel, relay));

            let deadline = Instant::now() + Duration::from_secs(5);
            while exits.iter().any(|exit| !exit.reaped())
                || funds.bytes.used() > 64 * MIB - remaining
            {
                assert!(Instant::now() < deadline, "bar destinations did not settle");
                funds.bytes.check_disposals();
                std::thread::yield_now();
            }
            assert_eq!(funds.bytes.take_disposal_fault(), None);
            assert_eq!(account(&owner), (64 * MIB - remaining, lost + 1, lost, 1));
        }
        refuse(&mut owner);
        owner.close(launcher).unwrap();
    }

    fn refused_peer(path: &Path, epoch: u64, hello: ShellV1ClientHello) {
        let mut peer = Peer::connect(path);
        peer.authenticate();
        let bytes = encode_shell_file_negotiate(
            ShellFileHeader {
                kind: ShellFileKind::Negotiate,
                connection_epoch: epoch,
                submission_id: 1,
                sequence: 0,
            },
            hello,
        )
        .unwrap();
        assert_eq!(peer.submit(&bytes).0, 119);
        // The journal can deliver Submitted before closing. No Welcome is legal.
        let closed = match peer.try_next_event() {
            Err(error) => error,
            Ok(entry) => {
                assert_eq!(
                    decode_shell_file_submitted(&entry).unwrap().submission_id,
                    1
                );
                let _ = peer.try_ack(&entry);
                peer.try_next_event().unwrap_err()
            }
        };
        use std::io::ErrorKind::{BrokenPipe, ConnectionReset, UnexpectedEof};
        assert!(
            matches!(closed.kind(), UnexpectedEof | BrokenPipe | ConnectionReset),
            "{closed}"
        );
    }

    // The Session owner prepares real helpers, but the sources stay local.
    // This tests refusal and unexposed cleanup, not post-exec writer custody.
    fn refuse(profile: PullProfile, revision: u16, mask: u64, error: ShellTransportError) {
        let root = Scratch::new();
        #[cfg(feature = "experimental-output-bindings")]
        let each = profile == PullProfile::EachOutput;
        #[cfg(not(feature = "experimental-output-bindings"))]
        let each = false;
        let mut owner = bar(&root, each);
        let mut previous = None;
        for _ in 0..2 {
            owner.prepare_native_pull(0).unwrap();
            let key = owner.reserve_attempt(0).unwrap();
            assert_ne!(previous, Some(key.grant));
            previous = Some(key.grant);
            let (grant, budget, selected) = owner.native_pull_plan(key).unwrap();
            assert_eq!(selected, profile);
            assert_eq!(grant.queue_bytes, 4_198_400);
            let (pull, exits, images) = match selected {
                PullProfile::Single => {
                    let (panel, exit) = PullPanel::prepare(grant, &budget).unwrap();
                    (NativePull::Single(Box::new(panel)), vec![exit], 3)
                }
                PullProfile::BarWithPopout => {
                    let (panel, exit) = PullPanel::prepare_with_popout(grant, &budget).unwrap();
                    (NativePull::Single(Box::new(panel)), vec![exit], 5)
                }
                #[cfg(feature = "experimental-output-bindings")]
                PullProfile::EachOutput => {
                    let (panels, exits) =
                        sophia_runtime::private_transfer::OutputPullPanels::prepare(grant, &budget)
                            .unwrap();
                    (NativePull::Outputs(Box::new(panels)), Vec::from(exits), 10)
                }
            };
            owner.bind_native_pull(key, pull).unwrap();
            let evidence = ProtectionDomainEvidence {
                backend: sophia_runtime::ProtectionBackendKind::LinuxNamespace,
                supervisor_pid: std::process::id(),
                peer_pid: std::process::id(),
                roles: [sophia_runtime::ProtectionDomainRole::MetadataShell]
                    .into_iter()
                    .collect(),
            };
            let timeout = Duration::from_secs(5);
            owner
                .begin_authenticated_negotiation(
                    key,
                    &evidence,
                    timeout,
                    ShellContentAdmissionPolicy::Granted {
                        discrete_input: true,
                    },
                    Box::new(crate::test_image_authority::Factory),
                )
                .unwrap();
            assert_eq!(
                (budget.sources.used(), budget.bytes.used()),
                (exits.len() as u64, images * grant.queue_bytes)
            );
            let path = owner.socket_path(0).unwrap().to_owned();
            let worker = std::thread::spawn(move || {
                refused_peer(
                    &path,
                    key.grant.connection_epoch,
                    ShellV1ClientHello {
                        minimum_revision: revision,
                        maximum_revision: revision,
                        required_capabilities: mask,
                    },
                )
            });
            let deadline = Instant::now() + timeout;
            loop {
                if let Some((received, result)) =
                    owner.poll_negotiations(65536).into_iter().flatten().next()
                {
                    assert_eq!(received, key);
                    assert_eq!(result.unwrap_err(), error);
                    break;
                }
                assert!(Instant::now() < deadline);
                std::thread::yield_now();
            }
            worker.join().unwrap();
            assert_eq!(owner.phase(key).unwrap(), ComponentConnectionPhase::Revoked);
            let deadline = Instant::now() + timeout;
            while exits.iter().any(|exit| !exit.reaped())
                || budget.sources.used() != 0
                || budget.bytes.used() != 0
            {
                assert!(
                    Instant::now() < deadline,
                    "unexposed launch failed to drain"
                );
                budget.bytes.check_disposals();
                std::thread::yield_now();
            }
            assert_eq!(budget.bytes.take_disposal_fault(), None);
        }
    }

    #[cfg(feature = "experimental-output-host")]
    #[test]
    #[ignore = "requires sophia-intake and 32 MiB of locked destinations"]
    fn m27_legacy_client_multi_selection() {
        refuse(
            PullProfile::EachOutput,
            19,
            0x3004_0781,
            ShellTransportError::MissingCapability,
        );
    }

    fn legacy() -> PullProfile {
        if cfg!(feature = "native-pixel-popout") {
            PullProfile::BarWithPopout
        } else {
            PullProfile::Single
        }
    }

    #[test]
    #[ignore = "requires sophia-intake and up to 16 MiB of locked destinations"]
    fn m28_capable_client_existing_entry() {
        refuse(
            legacy(),
            22,
            0x4_3004_0781,
            ShellTransportError::UnsupportedRevision,
        );
    }

    #[test]
    #[ignore = "requires sophia-intake and up to 16 MiB of locked destinations"]
    fn m30_legacy_on_other_build() {
        let opposite = if cfg!(feature = "native-pixel-popout") {
            0x1004_0781
        } else {
            0x3004_0781
        };
        refuse(
            legacy(),
            19,
            opposite,
            ShellTransportError::MissingCapability,
        );
    }
}
