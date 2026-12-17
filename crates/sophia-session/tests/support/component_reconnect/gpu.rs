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
