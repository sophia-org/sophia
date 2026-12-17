use super::*;

fn panel_heads() -> [HeadlessOutput; 2] {
    [
        output(),
        HeadlessOutput {
            id: OutputId::from_raw(2),
            ..output()
        },
    ]
}

fn allocate(
    h: &mut Harness,
    key: ComponentConnectionKey,
    peer: &mut ShellConnection,
    heads: &[HeadlessOutput],
    req: &ContentAllocationRequest,
) -> ContentAllocationResult {
    h.owner
        .with_service(key, |_, t| {
            wire::send(t, peer, ShellContentRecord::AllocationRequest(req.clone()))
        })
        .unwrap();
    h.service_on(heads);
    let record = h
        .owner
        .with_service(key, |_, t| wire::read(t, peer).1)
        .unwrap();
    let ShellContentRecord::AllocationResult(result) = record else {
        panic!("allocation result")
    };
    assert_eq!(
        (result.grant, result.output, result.allocation_request_id),
        (key.grant, req.output, req.allocation_request_id)
    );
    result
}

fn release_left(
    h: &mut Harness,
    key: ComponentConnectionKey,
    peer: &mut ShellConnection,
    heads: &[HeadlessOutput],
    prior: ContentAllocationId,
) {
    let request = ContentAllocationRequest {
        allocation_request_id: 3,
        operation: 3,
        prior,
        desired_width: 0,
        ..wire::panel_request(key.grant, OUTPUT, 0)
    };
    let released = allocate(h, key, peer, heads, &request);
    assert_eq!((released.status, released.allocation), (3, prior));
}

#[test]
fn scale_replacement_cannot_reuse_a_submitted_or_displayed_panel_grant() {
    for displayed in [false, true] {
        for (release, remove) in [(false, false), (true, false), (true, true)] {
            let mut h = Harness::new();
            let mut heads = panel_heads();
            let right = ContentOutputId { id: 2, ..OUTPUT };
            h.backend = SessionContentFixture::new(&heads).unwrap();
            let (key, mut peer) = wire::connect(&mut h.owner, 0);
            let (launcher, neighbor) = wire::connect(&mut h.owner, 1);
            h.owner
                .with_service(key, |_, t| {
                    wire::allocate_outputs(t, &mut peer, 1, &[OUTPUT, right])
                })
                .unwrap();
            let left_pixels = h.submit_panel(key, &mut peer, &heads, OUTPUT, 1, 1);
            let right_pixels = h.submit_panel(key, &mut peer, &heads, right, 2, 1);
            if displayed {
                h.complete(key, &mut peer, 1);
                h.issue_current(key, &mut peer);
            }
            if release {
                release_left(&mut h, key, &mut peer, &heads, ALLOCATION);
            }
            heads[0].scale = 2;
            h.service_on(if remove { &heads[1..] } else { &heads });
            assert_eq!(
                h.owner.phase(key).unwrap(),
                ComponentConnectionPhase::Revoked
            );
            h.owner.with_service(launcher, |_, _| ()).unwrap();
            drop(peer);
            let (fresh, mut peer) = wire::connect(&mut h.owner, 0);
            assert_ne!(fresh.grant, key.grant);
            h.service_on(&heads);
            h.owner
                .with_service(fresh, |_, t| {
                    let (_, ShellContentRecord::OutputFacts(facts)) = wire::read(t, &mut peer)
                    else {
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
            h.backend.simulate_completion(heads[1].id);
            h.service_on(&heads);
            assert!(h.owner.with_service(key, |_, _| ()).is_err());
            let bands = h.owner.work_area_bands();
            if displayed && !remove {
                assert_eq!(bands.len(), 1);
                assert_eq!((bands[0].span.end, bands[0].depth), (32, 1));
            } else {
                assert!(bands.is_empty());
            }
            let projections = h.backend.runtime().input_projections();
            assert_eq!(projections.len(), 2);
            for head in projections {
                let target = head.content[0].targets[0].clone();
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
            }
            h.owner.request_shutdown().unwrap();
            h.owner
                .settle_revocations(Some(h.backend.runtime_mut()))
                .unwrap();
            drop((peer, neighbor));
            h.backend.teardown();
            let backend =
                std::mem::replace(&mut h.backend, SessionContentFixture::new(&heads).unwrap());
            let (settled, accounting) = h
                .owner
                .finish_after_backend_drop(backend)
                .unwrap_or_else(|_| panic!("final fixture owner transfer"));
            assert_eq!(settled, 1 + usize::from(!displayed));
            assert_eq!(accounting.active_epochs, 0);
            assert_eq!(accounting.memory.backing, 8);
            drop(left_pixels);
            assert_eq!(h.owner.collect().memory.backing, 4);
            drop(right_pixels);
            assert!(h.owner.collect().quiescent());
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
    let mut heads = panel_heads();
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
    let old = allocate(&mut h, key, &mut peer, &heads, &request);
    assert_eq!(old.status, 1);
    request.output = right;
    request.allocation_request_id = 2;
    let slow = allocate(&mut h, key, &mut peer, &heads, &request);
    assert_eq!(slow.status, 1);
    let _right_pixels = h.submit_panel(key, &mut peer, &heads, right, 1, initial.facts_generation);

    // The right submission stays with the backend throughout the left scale change.
    request.output = OUTPUT;
    if release {
        release_left(&mut h, key, &mut peer, &heads, old.allocation);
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
    let fresh = allocate(&mut h, key, &mut peer, &heads, &request);
    assert_eq!(fresh.status, 1);
    assert_ne!(fresh.allocation, old.allocation);
    assert_eq!(fresh.scale_generation, left.scale_generation);
    assert_eq!((fresh.pixel.width, fresh.pixel.height), (64, 2));
    request.operation = 2;
    request.allocation_request_id = 5;
    request.prior = fresh.allocation;
    request.desired_height = 2;
    let resized = allocate(&mut h, key, &mut peer, &heads, &request);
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

#[test]
fn returning_output_rejects_requests_for_its_previous_generation() {
    let mut h = Harness::new();
    let heads = panel_heads();
    h.backend = SessionContentFixture::new(&heads).unwrap();
    let (key, mut peer) = wire::connect(&mut h.owner, 0);
    let mut publish = |outputs: &[HeadlessOutput]| {
        h.service_on(outputs);
        let record = h
            .owner
            .with_service(key, |_, t| wire::read(t, &mut peer).1)
            .unwrap();
        let ShellContentRecord::OutputFacts(facts) = record else {
            panic!("output facts")
        };
        assert_eq!(facts.grant, key.grant);
        facts.outputs
    };
    let initial = publish(&heads);
    let remaining = publish(&heads[1..]);
    assert_eq!(remaining, initial[1..]);
    let returned = publish(&heads);
    assert_eq!(returned[1], initial[1]);
    let mut request = wire::panel_request(key.grant, initial[0].output, 1);
    let stale = allocate(&mut h, key, &mut peer, &heads, &request);
    assert_eq!(
        (stale.status, stale.reason),
        (2, ContentReason::OutputLost as u16)
    );
    assert_eq!(returned[0].output.id, initial[0].output.id);
    assert!(returned[0].output.generation > initial[0].output.generation);
    request.output = returned[0].output;
    request.allocation_request_id += 1;
    let fresh = allocate(&mut h, key, &mut peer, &heads, &request);
    assert_eq!(fresh.status, 1);
    assert_eq!(fresh.scale_generation, returned[0].scale_generation);
}
