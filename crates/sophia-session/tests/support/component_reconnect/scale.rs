use super::*;

pub(super) fn publish(
    h: &mut Harness,
    key: ComponentConnectionKey,
    peer: &mut ShellConnection,
    heads: &[HeadlessOutput],
    loss: Option<(&ContentAllocationResult, ContentReason)>,
) -> ContentOutputFacts {
    h.service_on(heads);
    assert_eq!(
        h.owner.phase(key).unwrap(),
        ComponentConnectionPhase::Connected
    );
    h.owner
        .with_service(key, |_, t| {
            if let Some((old, reason)) = loss {
                let ShellContentRecord::AllocationResult(lost) = wire::read(t, peer).1 else {
                    panic!("invalidation must precede replacement facts")
                };
                assert_eq!(
                    (lost.grant, lost.output, lost.allocation),
                    (key.grant, old.output, old.allocation)
                );
                assert_eq!(
                    (lost.allocation_request_id, lost.status, lost.reason),
                    (0, 4, reason as u16)
                );
            }
            let ShellContentRecord::OutputFacts(facts) = wire::read(t, peer).1 else {
                panic!("output facts")
            };
            assert_eq!(facts.grant, key.grant);
            assert_eq!(facts.outputs.len(), heads.len());
            facts
        })
        .unwrap()
}

pub(super) fn allocate(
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
fn standing_withdrawal_waits_for_its_permit_without_blocking_another_output() {
    let mut h = Harness::new();
    let heads = panel_heads();
    let right = ContentOutputId { id: 2, ..OUTPUT };
    h.backend = SessionContentFixture::new(&heads).unwrap();
    let (key, mut peer) = wire::connect(&mut h.owner, 0);
    publish(&mut h, key, &mut peer, &heads, None);
    let unbound = ContentAllocationId::default();
    let demand = |output, demand_id, reason, allocation| {
        ShellContentRecord::FrameDemand(ContentFrameDemand {
            grant: key.grant,
            output,
            allocation,
            demand_id,
            reason,
        })
    };
    let permit = |h: &mut Harness, peer: &mut ShellConnection| {
        let (_, ShellContentRecord::FramePermit(p)) = h
            .owner
            .with_service(key, |_, t| wire::read(t, peer))
            .unwrap()
        else {
            panic!("expected a frame permit")
        };
        assert_eq!(p.grant, key.grant);
        (p.output, p.demand_id, p.permit_id, p.state)
    };
    h.owner
        .with_service(key, |_, t| {
            wire::send(t, &mut peer, demand(OUTPUT, 1, 1, unbound))
        })
        .unwrap();
    h.service_on(&heads);
    assert_eq!(permit(&mut h, &mut peer), (OUTPUT, 1, 1, 1));
    h.owner
        .with_service(key, |_, t| {
            wire::send(t, &mut peer, demand(OUTPUT, 2, 3, unbound));
            wire::send(t, &mut peer, demand(right, 3, 1, unbound));
        })
        .unwrap();
    h.service_on(&heads);
    assert_eq!(
        h.owner.phase(key).unwrap(),
        ComponentConnectionPhase::Connected
    );
    assert_eq!(permit(&mut h, &mut peer), (right, 3, 2, 1));
    h.owner
        .with_service(key, |_, t| {
            wire::send(
                t,
                &mut peer,
                ShellContentRecord::FrameDemandCancel(ContentFrameDemandCancel {
                    grant: key.grant,
                    output: OUTPUT,
                    demand_id: 1,
                    permit_id: 1,
                }),
            );
        })
        .unwrap();
    h.service_on(&heads);
    assert_eq!(permit(&mut h, &mut peer), (OUTPUT, 1, 1, 3));
    assert_eq!(permit(&mut h, &mut peer), (OUTPUT, 2, 3, 1));

    // A queued request must not earn a permit after its output disappears.
    h.owner
        .with_service(key, |_, t| {
            wire::send(t, &mut peer, demand(right, 4, 1, unbound))
        })
        .unwrap();
    h.service_on(&heads);
    assert_eq!(h.owner.accounting().demands, 1);
    publish(&mut h, key, &mut peer, &heads[..1], None);
    assert_eq!(h.owner.accounting().demands, 0);
    assert_eq!(permit(&mut h, &mut peer), (right, 4, 0, 3));

    let left = &heads[..1];
    let request = wire::panel_request(key.grant, OUTPUT, 1);
    let panel = allocate(&mut h, key, &mut peer, left, &request);
    assert_eq!(panel.status, 1);
    let waiting = demand(OUTPUT, 5, 1, panel.allocation);
    h.owner
        .with_service(key, |_, t| wire::send(t, &mut peer, waiting))
        .unwrap();
    h.service_on(left);
    assert_eq!(h.owner.accounting().demands, 1);
    release_left(&mut h, key, &mut peer, left, panel.allocation);
    assert_eq!(permit(&mut h, &mut peer), (OUTPUT, 5, 0, 3));
}

#[test]
fn stale_presentation_records_both_outputs_before_revocation() {
    const MODE: &str = "SOPHIA_TEST_STALE_PRESENTATION";
    if std::env::var_os(MODE).is_none() {
        let name = std::thread::current().name().unwrap().to_owned();
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", &name, "--nocapture"])
            .env(MODE, "1")
            .output()
            .unwrap();
        let log = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{log}");
        let rows: Vec<_> = log
            .lines()
            .filter(|line| line.starts_with("sophia_shell_component "))
            .filter_map(crate::diagnostics::reduced_record)
            .collect();
        assert_eq!(
            rows,
            [
                "sophia_shell_component schema=1 status=candidate_stale slot=0 connection_epoch=1 content_grant_epoch=1 source=bar stage=presentation",
                "sophia_shell_component schema=1 status=panel_feedback slot=0 connection_epoch=1 content_grant_epoch=1 output=1 output_generation=1 pending_generation=0 presented_generation=1",
                "sophia_shell_component schema=1 status=panel_feedback slot=0 connection_epoch=1 content_grant_epoch=1 output=2 output_generation=1 pending_generation=2 presented_generation=0",
                "sophia_shell_component schema=1 status=service_failed slot=0 connection_epoch=1 content_grant_epoch=1 source=bar stage=presentation cause=candidate_stale",
            ],
            "{log}"
        );
        return;
    }
    crate::install_session_output(crate::SessionOutput::new(|_| {}, |s| eprintln!("{s}"))).unwrap();
    let mut h = Harness::new();
    let heads = panel_heads();
    let right = ContentOutputId { id: 2, ..OUTPUT };
    h.backend = SessionContentFixture::new(&heads).unwrap();
    let (key, mut peer) = wire::connect(&mut h.owner, 0);
    let (launcher, _neighbor) = wire::connect(&mut h.owner, 1);
    h.owner
        .with_service(key, |_, t| {
            wire::allocate_outputs(t, &mut peer, 1, &[OUTPUT, right])
        })
        .unwrap();
    h.submit_panel(key, &mut peer, &heads, OUTPUT, 1, 1);
    h.submit_panel(key, &mut peer, &heads, right, 2, 1);
    h.complete(key, &mut peer, 1);
    h.backend.simulate_completion(heads[1].id);
    // Settle only the store so Session's pending right frame gets a real Stale.
    let epoch = h
        .backend
        .runtime()
        .shell_content_presentation_epoch(heads[1].id, key.grant, 2)
        .unwrap();
    h.owner
        .with_service(key, |_, t| {
            t.content_presented(key.grant, right, 2, epoch, 1, 1)
                .unwrap();
        })
        .unwrap();
    h.service_on(&heads);
    assert_eq!(
        h.owner.phase(key).unwrap(),
        ComponentConnectionPhase::Revoked
    );
    h.owner.with_service(launcher, |_, _| ()).unwrap();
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
            assert_eq!(h.owner.accounting().candidates, 1 + usize::from(!displayed));
            if !displayed {
                h.backend.simulate_completion(output().id);
                h.service_on(&heads);
                assert_eq!(h.owner.accounting().candidates, 1);
            }
            h.backend.simulate_completion(heads[1].id);
            h.service_on(&heads);
            assert_eq!(h.owner.accounting().candidates, 0);
            assert!(h.owner.with_service(key, |_, _| ()).is_err());
            let bands = h.owner.work_area_bands();
            if displayed && !remove {
                assert_eq!(bands.len(), 1);
                assert_eq!((bands[0].band.span.end, bands[0].band.depth), (32, 1));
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
            assert_eq!(settled, 0, "each late presentation already settled once");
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
    let initial = publish(&mut h, key, &mut peer, &heads, None);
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
    let loss = (!release).then_some((&old, ContentReason::AllocationLost));
    let changed = publish(&mut h, key, &mut peer, &heads, loss);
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
    assert_eq!(
        (resized.allowed_reservation_extent, bands[0].band.depth),
        (4, 2)
    );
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
fn idle_panel_resize_then_removal_preserves_the_other_submission() {
    let mut h = Harness::new();
    let mut heads = panel_heads();
    let right = ContentOutputId { id: 2, ..OUTPUT };
    h.backend = SessionContentFixture::new(&heads).unwrap();
    let (key, mut peer) = wire::connect(&mut h.owner, 0);
    let initial = publish(&mut h, key, &mut peer, &heads, None);
    let mut request = wire::panel_request(key.grant, OUTPUT, 1);
    let left = allocate(&mut h, key, &mut peer, &heads, &request);
    let neighbor = allocate(
        &mut h,
        key,
        &mut peer,
        &heads,
        &wire::panel_request(key.grant, right, 1),
    );
    assert_eq!((left.status, neighbor.status), (1, 1));
    let _pixels = h.submit_panel(key, &mut peer, &heads, right, 1, initial.facts_generation);

    heads[0].size.width = 32;
    let changed = publish(
        &mut h,
        key,
        &mut peer,
        &heads,
        Some((&left, ContentReason::AllocationLost)),
    );
    assert_eq!(changed.outputs[1], initial.outputs[1]);
    assert_eq!(changed.outputs[0].local_width, 32);
    assert_eq!(changed.outputs[0].scale_generation, left.scale_generation);
    request.desired_width = 32;
    request.allocation_request_id = 3;
    let fresh = allocate(&mut h, key, &mut peer, &heads, &request);
    assert_eq!(fresh.status, 1);
    assert_ne!(fresh.allocation, left.allocation);

    let remaining = publish(
        &mut h,
        key,
        &mut peer,
        &heads[1..],
        Some((&fresh, ContentReason::OutputLost)),
    );
    assert_eq!(remaining.outputs, initial.outputs[1..]);
    h.backend.simulate_completion(heads[1].id);
    h.service_on(&heads[1..]);
    h.owner
        .with_service(key, |_, t| wire::outcome(t, &mut peer, 1, 2))
        .unwrap();
    let projection = &h.backend.runtime().input_projections()[1];
    assert_eq!(
        projection.content[0].targets[0].allocation,
        neighbor.allocation
    );
}

#[test]
fn returning_output_rejects_stale_requests_and_replaces_its_reservation_on_reconnect() {
    let mut h = Harness::new();
    let heads = panel_heads();
    h.backend = SessionContentFixture::new(&heads).unwrap();
    let (key, mut peer) = wire::connect(&mut h.owner, 0);
    let initial = publish(&mut h, key, &mut peer, &heads, None).outputs;
    let remaining = publish(&mut h, key, &mut peer, &heads[1..], None);
    assert_eq!(remaining.outputs, initial[1..]);
    let facts = publish(&mut h, key, &mut peer, &heads, None);
    let returned = facts.outputs;
    assert_eq!(returned[1], initial[1]);
    let mut request = wire::panel_request(key.grant, initial[0].output, 2);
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

    let _old = h.submit_panel(
        key,
        &mut peer,
        &heads,
        request.output,
        1,
        facts.facts_generation,
    );
    h.complete(key, &mut peer, 1);
    let inherited = h.owner.work_area_bands();
    assert_eq!(inherited.len(), 1);
    assert_eq!(inherited[0].band.depth, 2);
    h.owner.stop(key).unwrap();
    drop(peer);
    h.owner
        .settle_revocations(Some(h.backend.runtime_mut()))
        .unwrap();

    let (next, mut peer) = wire::connect(&mut h.owner, 0);
    assert_ne!(next.grant, key.grant);
    let facts = publish(&mut h, next, &mut peer, &heads, None);
    let output = facts.outputs[0].output;
    assert_eq!(output.id, request.output.id);
    assert_ne!(output.generation, request.output.generation);
    let request = wire::panel_request(next.grant, output, 1);
    assert_eq!(
        allocate(&mut h, next, &mut peer, &heads, &request).status,
        1
    );
    let _new = h.submit_panel(next, &mut peer, &heads, output, 1, facts.facts_generation);
    assert_eq!(h.owner.work_area_bands(), inherited);
    h.complete(next, &mut peer, 1);
    let replaced = h.owner.work_area_bands();
    let bounds = crate::live_session::wm_output_bounds(&heads);
    let root = crate::live_session::wm_root_bounds(&bounds).unwrap();
    let areas = sophia_engine::reduce_output_work_areas(root, bounds, &[], &replaced);
    assert_eq!(areas[0].work.unwrap().height, heads[0].size.height - 1);
    assert_eq!(areas[1].work, Some(areas[1].full));
    assert_eq!(replaced.len(), 1);
    assert_eq!(replaced[0].band.depth, 1);
}
