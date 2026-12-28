//! Supplied render identity and authenticated peers, real component revocation.
use super::*;

fn identity() -> LiveRenderDeviceIdentitySnapshot {
    LiveRenderDeviceIdentitySnapshot {
        node: "/fixture/renderD128".into(),
        device: 1,
        inode: 2,
        device_number: 3,
        physical_device: "/fixture/gpu".into(),
    }
}

#[test]
fn late_presentation_settles_only_the_revoked_candidate_and_keeps_its_backing() {
    let device = identity();
    let mut h = Harness::with_panel_device(false, Some(device.clone()));
    let (old, mut peer, pixels) = h.connect(0);
    let (neighbor, _neighbor_peer) = wire::connect(&mut h.owner, 1);
    h.candidate(old, &mut peer, 1);
    h.backend.simulate_submit(output().id);
    h.owner.observe_gpu_device(None).unwrap();
    drop(peer);
    h.service();
    assert_eq!(h.owner.accounting().candidates, 1);
    assert!(h.backend.claims().is_empty());

    h.backend.simulate_completion(output().id);
    assert!(
        h.backend
            .runtime()
            .shell_content_presentation_epoch(output().id, old.grant, 1)
            .is_some()
    );
    h.service();
    let shown = h.owner.collect();
    assert_eq!(shown.candidates, 0);
    assert_eq!(shown.retired_epochs, 1);
    assert_eq!(shown.memory.backing, 4);
    assert!(h.owner.with_service(old, |_, _| ()).is_err());

    h.owner.observe_gpu_device(Some(&device)).unwrap();
    let (fresh, mut peer, _fresh_pixels) = h.connect(0);
    h.candidate(fresh, &mut peer, 1);
    h.backend.simulate_submit(output().id);
    h.complete(fresh, &mut peer, 1);
    assert_eq!(h.owner.collect().memory.backing, 8);
    drop(pixels);
    let released = h.owner.collect();
    assert_eq!(released.retired_epochs, 0);
    assert_eq!(released.memory.backing, 4);
    h.owner.with_service(neighbor, |_, _| ()).unwrap();
}

#[test]
fn gpu_reconnect_at_the_retained_byte_limit_keeps_the_old_frame_until_replaced() {
    const MIB: u64 = 1 << 20;
    let device = identity();
    let mut h = Harness::with_panel_device(true, Some(device.clone()));
    let (old, mut peer, pixels) = h.connect(0);
    let (launcher, _launcher_peer) = wire::connect(&mut h.owner, 1);
    let (dock, _dock_peer) = wire::connect(&mut h.owner, 2);
    // A 17 MiB role needs 16 MiB to restart. This lease plus the submitted
    // pixel fills the remaining MiB exactly. A second pixel exceeds it.
    let mut owner = wire::Component(&mut h.owner, old);
    let held = wire::upload_sealed(
        &mut owner,
        &mut peer,
        OUTPUT,
        ContentResourceId { id: 2, ..RESOURCE },
        1,
        (511, 513),
        &vec![0; 511 * 513 * 4],
    );
    let extra = wire::upload_id(
        &mut owner,
        &mut peer,
        ContentResourceId { id: 3, ..RESOURCE },
    );
    h.candidate(old, &mut peer, 1);
    h.backend.simulate_submit(output().id);
    drop(pixels);
    h.owner.observe_gpu_device(None).unwrap();
    drop(peer);
    h.service();
    let before = h.owner.collect();
    assert_eq!(before.candidates, 1);
    assert_eq!(before.memory.backing, MIB + 4);
    assert_eq!(h.backend.copied_backings(), 1);
    h.owner.observe_gpu_device(Some(&device)).unwrap();
    let error = h.owner.start(0).unwrap_err();
    assert_eq!(
        crate::component_start_cause::classify(&error.to_string()).as_str(),
        "content_budget"
    );
    assert_eq!(h.owner.attempt(0), Some(old));
    assert_eq!(h.owner.collect(), before);

    drop(extra);
    assert_eq!(h.owner.collect().memory.backing, MIB);
    let (fresh, mut peer) = wire::connect(&mut h.owner, 0);
    assert_ne!(fresh.grant, old.grant);
    let admitted = h.owner.collect();
    assert_eq!(admitted.active_epochs, 3);
    assert_eq!(admitted.reserved_bytes, 51 * MIB + admitted.source_bytes);
    assert_eq!(
        admitted.reserved_backing_bytes,
        39 * MIB + admitted.source_bytes
    );
    assert!(admitted.reserved_bytes <= 64 * MIB);
    drop(held);
    assert_eq!(h.owner.collect().memory.backing, 4);
    h.backend.simulate_completion(output().id);
    let heads = [output()];
    let facts = scale::publish(&mut h, fresh, &mut peer, &heads, None);
    let late = h.owner.collect();
    assert_eq!(late.candidates, 0);
    assert_eq!(late.retired_epochs, 1);
    assert_eq!(late.memory.backing, 4);
    assert_eq!(h.backend.copied_backings(), 1);
    let request = wire::panel_request(fresh.grant, OUTPUT, 1);
    assert_eq!(
        scale::allocate(&mut h, fresh, &mut peer, &heads, &request).status,
        1
    );
    h.submit_panel(fresh, &mut peer, &heads, OUTPUT, 1, facts.facts_generation);
    // The old source has no readers, but its displayed copy still awaits the flip.
    let queued = h.owner.collect();
    assert_eq!(queued.retired_epochs, 0);
    assert_eq!(queued.memory.backing, 4);
    assert_eq!(h.backend.copied_backings(), 2);
    h.complete(fresh, &mut peer, 1);
    assert_eq!(h.backend.copied_backings(), 1);
    for key in [launcher, dock] {
        h.owner.with_service(key, |_, _| ()).unwrap();
    }
    h.owner.request_shutdown().unwrap();
    h.owner
        .settle_revocations(Some(h.backend.runtime_mut()))
        .unwrap();
    h.backend.teardown();
    assert_eq!(h.backend.copied_backings(), 0);
    let backend = std::mem::replace(&mut h.backend, SessionContentFixture::new(&heads).unwrap());
    let (settled, accounting) = h
        .owner
        .finish_after_backend_drop(backend)
        .unwrap_or_else(|_| panic!("backend still active"));
    assert_eq!(settled, 0);
    assert!(accounting.quiescent());
}

#[test]
fn device_loss_during_negotiation_revokes_the_attempt_before_readmission() {
    let device = identity();
    let mut h = Harness::with_panel_device(false, Some(device.clone()));
    let (pending, _) = h
        .owner
        .processes
        .reconnect_fixture_endpoint(0, h.owner.policy);
    h.owner.observe_gpu_device(None).unwrap();
    h.owner.observe_gpu_device(Some(&device)).unwrap();
    assert_eq!(
        h.owner.phase(pending).unwrap(),
        ComponentConnectionPhase::Revoked
    );
    assert_eq!(h.owner.pending_revocations(), 1);
    assert!(h.owner.start(0).is_err());
    assert_eq!(h.owner.attempt(0), Some(pending));
    assert_eq!(
        h.owner
            .settle_revocations(Some(h.backend.runtime_mut()))
            .unwrap(),
        1
    );
    let (fresh, _peer) = wire::connect(&mut h.owner, 0);
    assert_ne!(pending.grant, fresh.grant);
}

#[test]
fn direct_panel_follows_admission_without_revoking_cpu_peer_or_releasing_pixels() {
    let mut device = identity();
    let mut h = Harness::with_panel_device(false, Some(device.clone()));
    let (old, mut peer, pixels) = h.connect(0);
    let (neighbor, _neighbor_peer, neighbor_pixels) = h.connect(1);
    h.debt(old, &mut peer, neighbor_pixels);
    let target = h.backend.runtime().input_projections()[0].content[0].targets[0].clone();

    h.owner.observe_gpu_device(Some(&device)).unwrap();
    assert_eq!(
        h.owner.phase(old).unwrap(),
        ComponentConnectionPhase::Connected
    );
    h.owner.observe_gpu_device(None).unwrap();
    assert!(h.owner.with_service(old, |_, _| ()).is_err());
    assert_eq!(
        component_service::issue_component_activation(
            &mut h.owner,
            target,
            h.backend.runtime(),
            &mut h.catalog,
        )
        .unwrap(),
        None
    );
    assert_eq!(h.owner.pending_revocations(), 1);
    assert_eq!(h.owner.settle_revocations(None).unwrap(), 0);
    assert_eq!(h.backend.claims()[0].2, old.grant);
    h.service();
    assert!(h.backend.claims().is_empty());
    assert_eq!(pixels.cpu_bytes().unwrap(), &[1, 2, 3, 255]);
    h.owner.observe_gpu_device(None).unwrap();
    assert_eq!(h.owner.pending_revocations(), 0);
    assert!(h.owner.start(0).is_err());
    assert!(
        h.owner
            .start_next(Instant::now(), |_| true)
            .unwrap()
            .is_none()
    );
    assert_eq!(h.owner.attempt(0), Some(old));
    assert_eq!(h.owner.failures[0], 0);
    #[cfg(feature = "experimental-shell-capture")]
    assert!(h.owner.processes.capture_launch_ready(0));

    // Even readmission of the same node requires a new grant.
    h.owner.observe_gpu_device(Some(&device)).unwrap();
    assert!(h.owner.plans[0].gpu.available());
    #[cfg(feature = "experimental-shell-capture")]
    assert!(!h.owner.processes.capture_launch_ready(0));
    let (fresh, _fresh_peer, _) = h.connect(0);
    assert_ne!(fresh.grant, old.grant);
    assert!(h.owner.stop(old).is_err());

    // Reuse of the path and device number cannot hide a changed inode.
    device.inode += 1;
    h.owner.observe_gpu_device(Some(&device)).unwrap();
    assert_eq!(
        h.owner.phase(fresh).unwrap(),
        ComponentConnectionPhase::Revoked
    );
    assert_eq!(h.owner.pending_revocations(), 1);
    h.owner.with_service(neighbor, |_, _| ()).unwrap();
}

#[cfg(all(
    feature = "experimental-panel-loan",
    target_os = "linux",
    target_pointer_width = "64",
    target_has_atomic = "64"
))]
#[test]
fn panel_sheet_uses_only_its_launch_device_and_one_output() {
    let mut node = identity();
    node.device_number = rustix::fs::makedev(226, 128);
    let h = Harness::with_panel_device(false, Some(node.clone()));
    let policy = &h.owner.plans[0].gpu;
    let evidence = ComponentGpuLaunchEvidence {
        epoch: 4,
        major: 226,
        minor: 128,
        render_node: "/dev/dri/renderD128".into(),
        pci_bus_id: None,
        pci_vendor_id: None,
        pci_device_id: None,
    };
    let open = |epoch, grant: &ComponentGpuLaunchEvidence, outputs: &[HeadlessOutput]| {
        policy.panel_target(epoch, grant, outputs)
    };
    assert_eq!(open(4, &evidence, &[output()]).unwrap(), (node, output()));
    assert!(open(4, &evidence, &[]).is_err());
    assert!(open(4, &evidence, &[output(), output()]).is_err());
    assert!(open(5, &evidence, &[output()]).is_err());
    for index in 0..3 {
        let mut wrong = evidence.clone();
        match index {
            0 => wrong.major += 1,
            1 => wrong.minor += 1,
            _ => wrong.render_node = "/dev/dri/renderD129".into(),
        }
        assert!(open(4, &wrong, &[output()]).is_err());
    }
}

#[cfg(all(
    feature = "experimental-panel-loan",
    target_os = "linux",
    target_pointer_width = "64",
    target_has_atomic = "64"
))]
#[test]
fn sheet_binding_receipt_is_exact_and_failed_recording_cannot_create_one() {
    let mut h = Harness::new();
    let (key, _peer, _lease) = h.connect(0);
    let evidence = ComponentGpuLaunchEvidence {
        epoch: key.grant.connection_epoch,
        major: 226,
        minor: 128,
        render_node: "/fixture/renderD128".into(),
        pci_bus_id: None,
        pci_vendor_id: None,
        pci_device_id: None,
    };
    // The reconnect fixture supplies a wire and no authenticated supervisor.
    // Only a successful record for this exact key can avoid the second lookup.
    let check = || h.owner.ensure_sheet_binding(key, &evidence);
    for _ in 0..2 {
        assert_eq!(
            check().unwrap_err().to_string(),
            "missing authenticated GPU component"
        );
        assert_eq!(h.owner.sheet_gpu_binding.get(), None);
    }
    for (index, mut wrong) in [key; 3].into_iter().enumerate() {
        match index {
            0 => wrong.slot += 1,
            1 => wrong.grant.connection_epoch += 1,
            _ => wrong.grant.content_grant_epoch += 1,
        }
        h.owner.sheet_gpu_binding.set(Some(wrong));
        assert!(check().is_err());
        assert_eq!(h.owner.sheet_gpu_binding.get(), Some(wrong));
    }
    h.owner.sheet_gpu_binding.set(Some(key));
    check().unwrap();
    check().unwrap();
}

#[cfg(all(
    feature = "experimental-panel-loan",
    target_os = "linux",
    target_pointer_width = "64",
    target_has_atomic = "64"
))]
#[test]
fn prejoin_cover_pauses_only_the_selected_attempt_without_restarting_the_budget() {
    let mut h = Harness::new();
    let owner = &mut h.owner;
    let start = Instant::now();
    let at = |seconds| start + Duration::from_secs(seconds);
    let key = owner.processes.reserve_sheet_for_clock(0);
    owner.started_at[0] = Some(start);
    for (elapsed, locked) in [(2, true), (4, true), (7, false), (8, true)] {
        owner.cover_panel_sheets(locked, at(elapsed));
    }
    let (current, clock) = owner.sheet_clocks[0].as_ref().unwrap();
    assert_eq!(*current, key);
    assert!(clock.locked());
    assert_eq!(clock.deadline(), None);
    owner.cover_panel_sheets(false, at(10));
    owner.cover_panel_sheets(false, at(12));
    let (_, clock) = owner.sheet_clocks[0].as_ref().unwrap();
    assert_eq!(clock.deadline(), Some(at(17)));
    assert_eq!(clock.expired(at(16)), None);
    assert_eq!(clock.expired(at(17)), Some("first_shown"));
    assert!(!owner.sheet_attempted);
    owner.stop(key).unwrap();
}

#[cfg(all(
    feature = "experimental-panel-loan",
    target_os = "linux",
    target_pointer_width = "64",
    target_has_atomic = "64"
))]
#[test]
fn ordinary_bar_never_starts_a_sheet_or_requests_its_wake() {
    let mut h = Harness::new();
    let (key, _peer, _lease) = h.connect(0);
    h.owner
        .join_selected_sheet(key, &[output()], || {
            panic!("ordinary bar requested a sheet wake")
        })
        .unwrap();
    h.owner.stop(key).unwrap();
    assert!(
        h.owner
            .join_selected_sheet(key, &[output()], || panic!(
                "retired bar requested a sheet wake"
            ))
            .is_err()
    );
}
