use super::*;

#[test]
fn scale_replacement_cannot_reuse_a_submitted_or_displayed_panel_grant() {
    for displayed in [false, true] {
        let mut h = Harness::new();
        let (key, mut peer, _pin) = h.connect(0);
        let (launcher, _neighbor) = wire::connect(&mut h.owner, 1);
        h.candidate(key, &mut peer, 1);
        h.backend.simulate_submit(output().id);
        if displayed {
            h.complete(key, &mut peer, 1);
        }
        let heads = [HeadlessOutput {
            scale: 2,
            ..output()
        }];
        h.service_on(&heads);
        assert_eq!(
            h.owner.phase(key).unwrap(),
            ComponentConnectionPhase::Revoked
        );
        h.owner.with_service(launcher, |_, _| ()).unwrap();
        let (fresh, mut peer) = wire::connect(&mut h.owner, 0);
        assert_ne!(fresh.grant, key.grant);
        h.service_on(&heads);
        h.owner
            .with_service(fresh, |_, t| {
                let (_, ShellContentRecord::OutputFacts(facts)) = wire::read(t, &mut peer) else {
                    panic!("replacement facts")
                };
                assert_eq!(
                    (facts.grant, facts.outputs[0].scale_numerator),
                    (fresh.grant, 2)
                );
            })
            .unwrap();
        if !displayed {
            h.backend.simulate_completion(output().id);
        }
        assert!(h.owner.with_service(key, |_, _| ()).is_err());
        let bands = h.owner.work_area_bands();
        if displayed {
            assert_eq!(bands.len(), 1);
            assert_eq!((bands[0].span.end, bands[0].depth), (32, 1));
        } else {
            assert!(bands.is_empty());
        }
    }
}

#[test]
fn scale_replacement_after_release_keeps_the_other_output_in_flight() {
    scale_replacement(true);
}

#[test]
fn scale_replacement_invalidates_only_the_unused_allocation() {
    scale_replacement(false);
}

fn scale_replacement(release: bool) {
    let mut h = Harness::new();
    let mut heads = [
        output(),
        HeadlessOutput {
            id: OutputId::from_raw(2),
            ..output()
        },
    ];
    let right = ContentOutputId { id: 2, ..OUTPUT };
    h.backend = SessionContentFixture::new(&heads).unwrap();
    let (key, mut peer) = wire::connect(&mut h.owner, 0);
    let read = |h: &mut Harness, peer: &mut ShellConnection| {
        h.owner
            .with_service(key, |_, t| wire::read(t, peer).1)
            .unwrap()
    };
    h.service_on(&heads);
    let ShellContentRecord::OutputFacts(initial) = read(&mut h, &mut peer) else {
        panic!("initial output facts")
    };
    let mut request = wire::panel_request(key.grant, OUTPUT, 1);
    let allocate = |h: &mut Harness,
                    peer: &mut ShellConnection,
                    heads: &[HeadlessOutput],
                    req: &ContentAllocationRequest| {
        h.owner
            .with_service(key, |_, t| {
                wire::send(t, peer, ShellContentRecord::AllocationRequest(req.clone()))
            })
            .unwrap();
        h.service_on(heads);
        let ShellContentRecord::AllocationResult(result) = read(h, peer) else {
            panic!("allocation result")
        };
        assert_eq!(
            (result.grant, result.output, result.allocation_request_id),
            (key.grant, req.output, req.allocation_request_id)
        );
        result
    };
    let old = allocate(&mut h, &mut peer, &heads, &request);
    assert_eq!(old.status, 1);
    request.output = right;
    request.allocation_request_id = 2;
    let slow = allocate(&mut h, &mut peer, &heads, &request);
    assert_eq!(slow.status, 1);
    let _right_pixels = h.submit_panel(key, &mut peer, &heads, right, 1, initial.facts_generation);

    // The right submission stays with the backend throughout the left scale change.
    request.output = OUTPUT;
    if release {
        request.allocation_request_id = 3;
        request.operation = 3;
        request.prior = old.allocation;
        request.desired_width = 0;
        request.desired_height = 0;
        let released = allocate(&mut h, &mut peer, &heads, &request);
        assert_eq!((released.status, released.allocation), (3, old.allocation));
    }
    heads[0].scale = 2;
    h.service_on(&heads);
    assert_eq!(
        h.owner.phase(key).unwrap(),
        ComponentConnectionPhase::Connected
    );
    if !release {
        let ShellContentRecord::AllocationResult(lost) = read(&mut h, &mut peer) else {
            panic!("invalidation must precede replacement facts")
        };
        assert_eq!(
            (lost.grant, lost.output, lost.allocation),
            (key.grant, OUTPUT, old.allocation)
        );
        assert_eq!(
            (lost.allocation_request_id, lost.status, lost.reason),
            (0, 4, ContentReason::AllocationLost as u16)
        );
    }
    let ShellContentRecord::OutputFacts(changed) = read(&mut h, &mut peer) else {
        panic!("changed output facts")
    };
    assert!(changed.facts_generation > initial.facts_generation);
    assert_eq!(changed.outputs[1], initial.outputs[1]);
    let left = &changed.outputs[0];
    assert_eq!(
        (left.local_width, left.local_height, left.scale_numerator),
        (32, 16, 2)
    );
    assert!(left.scale_generation > old.scale_generation);
    request.allocation_request_id = 4;
    request.operation = 1;
    request.prior = ContentAllocationId::default();
    request.desired_width = left.local_width;
    request.desired_height = 1;
    let fresh = allocate(&mut h, &mut peer, &heads, &request);
    assert_eq!(fresh.status, 1);
    assert_ne!(fresh.allocation, old.allocation);
    assert_eq!(fresh.scale_generation, left.scale_generation);
    assert_eq!((fresh.pixel.width, fresh.pixel.height), (64, 2));
    request.operation = 2;
    request.allocation_request_id = 5;
    request.prior = fresh.allocation;
    request.desired_height = 2;
    let resized = allocate(&mut h, &mut peer, &heads, &request);
    assert_eq!(resized.status, 1);
    assert_eq!(resized.allocation.id, fresh.allocation.id);
    assert!(resized.allocation.generation > fresh.allocation.generation);
    assert_eq!(resized.scale_generation, left.scale_generation);
    let _left_pixels = h.submit_panel(key, &mut peer, &heads, OUTPUT, 2, changed.facts_generation);
    assert!(h.owner.work_area_bands().is_empty());
    h.backend.simulate_completion(heads[0].id);
    h.service_on(&heads);
    h.owner
        .with_service(key, |_, t| wire::outcome(t, &mut peer, 2, 2))
        .unwrap();
    let action = h.issue_current(key, &mut peer);
    assert_eq!(
        (action.output, action.allocation),
        (OUTPUT, resized.allocation)
    );
    let bands = h.owner.work_area_bands();
    assert_eq!(bands.len(), 1);
    assert_eq!((resized.allowed_reservation_extent, bands[0].depth), (4, 2));
    h.backend.simulate_completion(heads[1].id);
    h.service_on(&heads);
    h.owner
        .with_service(key, |_, t| wire::outcome(t, &mut peer, 1, 2))
        .unwrap();
    assert_eq!(h.owner.work_area_bands().len(), 2);
    let projection = &h.backend.runtime().input_projections()[1];
    assert_eq!(projection.content[0].targets[0].allocation, slow.allocation);
}
