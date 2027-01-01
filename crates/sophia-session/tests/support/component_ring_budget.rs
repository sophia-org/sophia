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
