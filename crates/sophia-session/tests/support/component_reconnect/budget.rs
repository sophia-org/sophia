//! Repeated and saturated grants at the actual component service/transport join.
use super::*;

#[test]
fn permit_lifetime_starts_after_output_publication_and_demand_intake() {
    check_permit_lifetime(10);
}

#[cfg(feature = "experimental-native-frame-transaction")]
#[test]
fn permit_lifetime_starts_at_issue_for_revision_13_demand_pacing() {
    check_permit_lifetime(13);
}

fn check_permit_lifetime(revision: u16) {
    use crate::shell_component_connections::{content_now_msec, images::advance_content_clock};

    let mut h = Harness::new();
    let heads = panel_heads();
    h.backend = SessionContentFixture::new(&heads).unwrap();
    #[cfg(feature = "experimental-native-frame-transaction")]
    if revision == 13 {
        h.owner.enable_frame_transactions(false, false).unwrap();
    }
    let (key, mut peer) = wire::connect_revision(&mut h.owner, 0, revision);
    scale::publish(&mut h, key, &mut peer, &heads[..1], None);
    let bounds = crate::live_session::wm_output_bounds(&heads);
    let root = crate::live_session::wm_root_bounds(&bounds).unwrap();
    h.owner
        .with_service(key, |service, t| {
            let ShellComponentService::Bar(bar) = service else {
                panic!("panel")
            };
            wire::send(
                t,
                &mut peer,
                ShellContentRecord::FrameDemand(ContentFrameDemand {
                    grant: key.grant,
                    output: OUTPUT,
                    allocation: ContentAllocationId::default(),
                    demand_id: 1,
                    reason: 1,
                }),
            );
            let ttl = t.content_limits().unwrap().permit_timeout_ms;
            // Publishing the second head stalls this turn for a full permit
            // lifetime before the owner takes the first head's demand.
            bar.content
                .service(
                    t,
                    h.backend.runtime_mut(),
                    &LiveProductionCpuScene::new(output().size),
                    None,
                    &heads,
                    &bounds,
                    root,
                    &mut || {
                        advance_content_clock(u64::from(ttl));
                        Ok(TransactionId::from_raw(11))
                    },
                )
                .unwrap();
            t.service_content_candidates(&[], content_now_msec())
                .unwrap();
            assert_eq!(t.content_accounting().epochs.permits, 1);

            advance_content_clock(u64::from(ttl));
            t.service_content_candidates(&[], content_now_msec())
                .unwrap();
            assert_eq!(t.content_accounting().epochs.permits, 0);
            assert!(matches!(
                wire::read(t, &mut peer).1,
                ShellContentRecord::OutputFacts(_)
            ));
            for (state, reason, ttl_ms) in [(1, 0, ttl), (2, ContentReason::Timeout as u16, 0)] {
                let ShellContentRecord::FramePermit(p) = wire::read(t, &mut peer).1 else {
                    panic!("expected permit and revocation")
                };
                assert_eq!((p.output, p.demand_id, p.permit_id), (OUTPUT, 1, 1));
                assert_eq!((p.state, p.reason, p.ttl_ms), (state, reason, ttl_ms));
            }
        })
        .unwrap();
}

#[test]
fn growth_to_sixteen_outputs_leaves_room_to_grant_and_cancel() {
    check_saturated_reconnect(10);
}

#[cfg(feature = "experimental-native-frame-transaction")]
#[test]
fn revision_13_reconnect_recovers_every_credit_after_saturated_growth() {
    check_saturated_reconnect(13);
}

fn check_saturated_reconnect(revision: u16) {
    let mut h = Harness::new();
    let heads: Vec<_> = (1..=16)
        .map(|id| HeadlessOutput {
            id: OutputId::from_raw(id),
            ..output()
        })
        .collect();
    h.backend = SessionContentFixture::new(&heads).unwrap();
    #[cfg(feature = "experimental-native-frame-transaction")]
    if revision == 13 {
        h.owner.enable_frame_transactions(false, false).unwrap();
    }
    let mut previous = ContentGrant::default();
    for _ in 0..3 {
        let (key, peer) = wire::connect_revision(&mut h.owner, 0, revision);
        assert!(key.grant.connection_epoch > previous.connection_epoch);
        assert!(key.grant.content_grant_epoch > previous.content_grant_epoch);
        previous = key.grant;
        saturate_panel(&mut h, &heads, key, peer);
        h.service_until_revoked(key);
        assert!(h.owner.collect().quiescent());
        assert!(h.owner.with_service(key, |_, _| ()).is_err());
    }
}

fn saturate_panel(
    h: &mut Harness,
    heads: &[HeadlessOutput],
    key: ComponentConnectionKey,
    mut peer: ShellConnection,
) {
    scale::publish(h, key, &mut peer, &heads[..1], None);
    let request = wire::panel_request(key.grant, OUTPUT, 1);
    scale::allocate(h, key, &mut peer, &heads[..1], &request);
    // These releases survive the topology change. Accepting all 16
    // demands at once would leave only one credit for the first grant.
    for id in 1..=47 {
        wire::upload_id(
            &mut wire::Component(&mut h.owner, key),
            &mut peer,
            ContentResourceId { id, ..RESOURCE },
        );
    }
    let facts = scale::publish(h, key, &mut peer, heads, None);
    let last = facts.outputs.last().unwrap().output;
    let demand = |output, demand_id, reason| {
        ShellContentRecord::FrameDemand(ContentFrameDemand {
            grant: key.grant,
            output,
            allocation: ContentAllocationId::default(),
            demand_id,
            reason,
        })
    };
    h.owner
        .with_service(key, |_, t| {
            for item in facts.outputs {
                wire::send(t, &mut peer, demand(item.output, item.output.id, 1));
            }
        })
        .unwrap();
    h.service_on(heads);
    assert_eq!(
        h.owner.phase(key).unwrap(),
        ComponentConnectionPhase::Connected
    );
    let read = |t: &mut ShellTransportConnection<'_>, peer: &mut ShellConnection| {
        let (_, ShellContentRecord::FramePermit(p)) = wire::read(t, peer) else {
            panic!("expected a permit record")
        };
        assert_eq!(p.grant, key.grant);
        (p.output, p.demand_id, p.permit_id, p.state)
    };
    h.owner
        .with_service(key, |_, t| {
            assert_eq!(read(t, &mut peer), (OUTPUT, 1, 1, 1));
        })
        .unwrap();
    // The deferred demand now fills the last slot. Replacing it with
    // withdrawal and cancelling permit 1 both use existing credits.
    h.service_on(heads);
    h.owner
        .with_service(key, |_, t| {
            assert_eq!(t.content_accounting().response_records, 64);
            wire::send(t, &mut peer, demand(last, 17, 3));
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
    h.service_on(heads);
    h.owner
        .with_service(key, |_, t| {
            assert_eq!(read(t, &mut peer), (OUTPUT, 1, 1, 3));
            assert_eq!(read(t, &mut peer), (last, 17, 2, 1));
        })
        .unwrap();
    let a = h.owner.accounting();
    assert_eq!((a.resources, a.permits, a.demands), (47, 1, 14));
}

#[test]
fn two_demands_share_the_last_five_reply_credits_without_losing_the_connection() {
    two_demands(59);
}

#[test]
fn two_demands_share_the_last_four_credits_by_settling_the_first_permit() {
    two_demands(60);
}

fn two_demands(images: usize) {
    let mut h = Harness::new();
    let heads = panel_heads();
    let outputs = [OUTPUT, ContentOutputId { id: 2, ..OUTPUT }];
    h.backend = SessionContentFixture::new(&heads).unwrap();
    let (key, mut peer) = wire::connect(&mut h.owner, 0);
    scale::publish(&mut h, key, &mut peer, &heads, None);
    let request = wire::panel_request(key.grant, OUTPUT, 1);
    let allocation = scale::allocate(&mut h, key, &mut peer, &heads, &request);
    assert_eq!(allocation.status, 1);

    // Each accepted image still owns its release after the status was read.
    for id in 1..=images as u64 {
        wire::upload_id(
            &mut wire::Component(&mut h.owner, key),
            &mut peer,
            ContentResourceId { id, ..RESOURCE },
        );
    }
    h.owner
        .with_service(key, |_, t| {
            assert_eq!(t.content_accounting().response_records, images);
            for output in outputs {
                wire::send(
                    t,
                    &mut peer,
                    ShellContentRecord::FrameDemand(ContentFrameDemand {
                        grant: key.grant,
                        output,
                        allocation: ContentAllocationId::default(),
                        demand_id: output.id,
                        reason: 1,
                    }),
                );
            }
        })
        .unwrap();
    for (index, output) in outputs.into_iter().enumerate() {
        let cancel_first = images == 60 && index == 1;
        if cancel_first {
            // Even after handoff, the first permit owns two future replies.
            h.service_on(&heads);
            h.owner
                .with_service(key, |_, t| {
                    assert_eq!(t.content_accounting().response_records, 63);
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
        }
        h.service_on(&heads);
        assert_eq!(
            h.owner.phase(key).unwrap(),
            ComponentConnectionPhase::Connected
        );
        let held = h.owner.accounting();
        assert_eq!(
            (held.resources, held.permits, held.demands),
            (images, index + 1 - usize::from(cancel_first), 1 - index)
        );
        h.owner
            .with_service(key, |_, t| {
                if cancel_first {
                    let (_, ShellContentRecord::FramePermit(p)) = wire::read(t, &mut peer) else {
                        panic!("expected the first permit's cancellation")
                    };
                    assert_eq!((p.grant, p.output), (key.grant, OUTPUT));
                    assert_eq!((p.demand_id, p.permit_id, p.state), (1, 1, 3));
                }
                let (_, ShellContentRecord::FramePermit(p)) = wire::read(t, &mut peer) else {
                    panic!("expected a permit")
                };
                assert_eq!((p.grant, p.output), (key.grant, output));
                assert_eq!(
                    (p.demand_id, p.permit_id, p.state),
                    (output.id, output.id, 1)
                );
            })
            .unwrap();
    }
}

#[test]
fn repeated_reduced_successors_keep_every_predecessor_until_its_consumer_ends() {
    let mut h = Harness::new();
    let (neighbor, _neighbor_peer, _neighbor_pixels) = h.connect(1);
    let mut pins = Vec::new();
    let mut previous = None;
    for round in 0..4 {
        let (key, mut peer, pixels) = h.connect_extent(0, 1 + round);
        let limits = h
            .owner
            .with_service(key, |_, transport| {
                transport.content_limits().unwrap().clone()
            })
            .unwrap();
        assert_eq!(
            limits.max_retiring_bytes,
            8 * 1024 * 1024 - 4 * u64::from(round)
        );
        assert_eq!(limits.max_resource_bytes, 4 * 1024 * 1024);
        if let Some(old) = previous {
            assert!(h.owner.with_service(old, |_, _| ()).is_err());
        }
        let bands = h.owner.work_area_bands();
        h.candidate(key, &mut peer, 1);
        assert_eq!(h.owner.work_area_bands(), bands);
        h.backend.simulate_submit(output().id);
        h.complete(key, &mut peer, 1);
        assert_ne!(h.owner.work_area_bands(), bands);
        h.owner.retry_at[0] = Some(Instant::now() + Duration::from_secs(60));
        drop(peer);
        h.service_until_revoked(key);
        pins.push(pixels);
        assert_eq!(h.owner.collect().retired_epochs, pins.len());
        assert_eq!(
            h.owner.phase(neighbor).unwrap(),
            ComponentConnectionPhase::Connected
        );
        previous = Some(key);
    }
    // The backend retains the final displayed image; it no longer needs the
    // three replaced source images. Only their independent pins keep them alive.
    let last = pins.pop().unwrap();
    drop(pins);
    assert_eq!(h.owner.collect().retired_epochs, 1);
    assert_eq!(last.cpu_bytes().unwrap(), &[1, 2, 3, 255]);
}

#[test]
fn component_budget_refusal_is_named_and_recovers_after_real_collection() {
    let mut h = Harness::new();
    let (old, mut peer, retained) = h.connect(0);
    let (neighbor, _neighbor_peer, _neighbor_pixels) = h.connect(1);
    h.candidate(old, &mut peer, 1);
    h.backend.simulate_submit(output().id);
    h.complete(old, &mut peer, 1);
    let bands = h.owner.work_area_bands();
    let mut pins = Vec::new();
    for id in 2..=3 {
        let pin = wire::upload_maximum(&mut wire::Component(&mut h.owner, old), &mut peer, id);
        pins.push(
            h.owner
                .with_service(old, |_, transport| {
                    if id == 2 {
                        wire::send(
                            transport,
                            &mut peer,
                            ShellContentRecord::ResourceRetire(ContentResourceRetire {
                                grant: old.grant,
                                resource: pin.description().resource,
                            }),
                        );
                        transport
                            .service_content_resources(
                                crate::shell_component_connections::content_now_msec(),
                            )
                            .unwrap();
                        transport.poll_io().unwrap();
                    }
                    pin
                })
                .unwrap(),
        );
    }
    h.owner.retry_at[0] = Some(Instant::now() + Duration::from_secs(60));
    drop(peer);
    h.service_until_revoked(old);
    let before = h.owner.collect();
    assert_eq!(
        before.memory.resident + before.memory.retiring,
        8 * 1024 * 1024 + 8
    );
    let error = h.owner.start(0).unwrap_err();
    assert_eq!(
        crate::component_start_cause::classify(&error.to_string()).as_str(),
        "content_budget"
    );
    assert_eq!(h.owner.attempt(0), Some(old));
    assert_eq!(
        h.owner.pending_revocations(),
        0,
        "a refused reservation must not reopen cleanup for the previous grant"
    );
    assert_eq!(h.owner.collect(), before);
    assert_eq!(h.owner.work_area_bands(), bands);
    drop(pins.pop());
    h.owner.collect();
    let (fresh, _fresh_peer, _fresh_pixels) = h.connect(0);
    assert_ne!(fresh.grant, old.grant);
    assert!(h.owner.with_service(old, |_, _| ()).is_err());
    assert_eq!(
        h.owner.phase(neighbor).unwrap(),
        ComponentConnectionPhase::Connected
    );
    assert_eq!(h.owner.work_area_bands(), bands);
    assert_eq!(retained.cpu_bytes().unwrap(), &[1, 2, 3, 255]);
    assert!(h.owner.accounting().reserved_bytes <= 64 * 1024 * 1024);
}
