//! Bundled copy through real component transport; supplied projection and completion.
use super::super::super::content::reconnect_fixture::prepare_on;
use super::*;
use sophia_protocol::shell_files::{ShellFrameRecord, ShellFrameRetire, ShellFrameStreamKey};
use sophia_shell_client::{FrameStream, RingOfferState, RingUpload};

#[test]
fn bundled_copy_preserves_source_and_frame_credit_through_component_transport() {
    bundled_copy(false);
}

#[test]
fn cancelled_bundled_copy_returns_credit_and_releases_its_unpresented_image() {
    bundled_copy(true);
}

fn bundled_copy(cancel: bool) {
    let mut h = Harness::new();
    h.owner.enable_frame_transactions(false, false).unwrap();
    let (key, mut peer) = wire::connect_revision(&mut h.owner, 0, 13);
    h.owner
        .with_service(key, |_, t| wire::allocate_extent(t, &mut peer, 1))
        .unwrap();
    let binding = ShellFrameStreamKey {
        grant: key.grant,
        output: OUTPUT,
        allocation: ALLOCATION,
        facts_generation: 1,
        stream_id: 1,
    };
    let mut stream = FrameStream::new();
    stream
        .open(&mut peer, TransactionId::from_raw(30), binding)
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        peer.poll_io().unwrap();
        for failure in h.owner.processes.turn_connected() {
            assert!(failure.is_none(), "{failure:?}");
        }
        h.owner
            .with_service(key, |_, t| {
                let allocations = t.content_allocation_snapshots();
                t.service_content_candidates(
                    &[ContentCandidateContext {
                        output: OUTPUT,
                        facts_generation: 1,
                        interaction_generation: 1,
                        allocations: &allocations,
                    }],
                    crate::shell_component_connections::content_now_msec(),
                )
                .unwrap();
                t.poll_io().unwrap();
            })
            .unwrap();
        while let Some(event) = peer.take_frame().unwrap() {
            stream.observe(&event).unwrap();
        }
        if stream.has_credit() && ring_ready(&mut peer) {
            break;
        }
        assert!(Instant::now() < deadline, "stream/ring setup stalled");
        std::thread::yield_now();
    }
    let offer = submit(&mut peer, &mut stream, 1, None);
    let mut visits = 0;
    let mut wire_services = 0;
    let mut prepared = 0;
    let mut presented = 0;
    let mut cancelled = 0;
    let mut released = 0;
    let mut accepted = 0;
    let mut submitted = false;
    let mut admitted = false;
    loop {
        peer.poll_io().unwrap();
        let before = h.owner.processes.wire_turn_count(key);
        for failure in h.owner.processes.turn_connected() {
            assert!(failure.is_none(), "{failure:?}");
        }
        h.owner
            .with_service(key, |service, t| {
                let allocations = t.content_allocation_snapshots();
                let now = crate::shell_component_connections::content_now_msec();
                t.service_content_resources(now).unwrap();
                t.service_content_candidates(
                    &[ContentCandidateContext {
                        output: OUTPUT,
                        facts_generation: 1,
                        interaction_generation: 1,
                        allocations: &allocations,
                    }],
                    now,
                )
                .unwrap();
                if !admitted && t.next_content_submission() == Some((OUTPUT, 1)) {
                    if cancel {
                        t.cancel_pending_content(now).unwrap();
                        t.cancel_pending_content(now).unwrap();
                        assert_eq!(t.next_content_submission(), None);
                        t.poll_io().unwrap();
                        return;
                    }
                    let bundle = t.begin_content_submission(OUTPUT, 1, now).unwrap();
                    let ShellComponentService::Bar(bar) = service else {
                        panic!("bar required")
                    };
                    prepare(&mut bar.content, t, &mut h.backend, output(), bundle);
                    admitted = true;
                }
                t.poll_io().unwrap();
            })
            .unwrap();
        if submitted {
            h.owner
                .with_service(key, |service, t| {
                    let ShellComponentService::Bar(bar) = service else {
                        panic!("bar required")
                    };
                    if bar.observe_presentation(t, h.backend.runtime()).unwrap() {
                        t.poll_io().unwrap();
                    }
                })
                .unwrap();
        }
        visits += 1;
        wire_services += h.owner.processes.wire_turn_count(key) - before;
        while let Some(event) = peer.take_frame().unwrap() {
            stream.observe(&event).unwrap();
            if let ShellFrameRecord::Outcome { outcome, .. } = event {
                match outcome.kind {
                    1 => prepared += 1,
                    2 => presented += 1,
                    3 if cancel => {
                        assert_eq!(outcome.reason, ContentReason::Cancelled as u16);
                        assert_eq!(outcome.presentation_epoch, 0);
                        cancelled += 1;
                    }
                    _ => panic!("unexpected outcome: {outcome:?}"),
                }
            } else {
                panic!("unexpected frame event: {event:?}");
            }
        }
        while let Some((_, event)) = peer.take_content().unwrap() {
            if let ShellContentRecord::ResourceReleased(value) = &event {
                assert!(cancel);
                assert_eq!(
                    (value.grant, value.resource, value.reason),
                    (key.grant, RESOURCE, 0)
                );
                released += 1;
                continue;
            }
            assert!(
                matches!(&event, ShellContentRecord::ResourceStatus(status) if status.status == 2 && status.resource == RESOURCE),
                "{event:?}"
            );
            accepted += 1;
        }
        if prepared == 1 && !submitted {
            assert!(!stream.has_credit());
            h.backend.simulate_submit(output().id);
            h.backend.simulate_completion(output().id);
            submitted = true;
        }
        if presented + cancelled == 1
            && released == cancelled
            && peer.image_ring_offer(offer).unwrap().state == RingOfferState::Settled
        {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "bundled admission stalled: prepared={prepared} presented={presented} accepted={accepted}"
        );
        std::thread::yield_now();
    }
    assert_eq!(accepted, 1);
    assert_eq!(
        (prepared, presented, cancelled),
        if cancel { (0, 0, 1) } else { (1, 1, 0) }
    );
    assert!(stream.has_credit());
    h.owner
        .with_service(key, |_, t| {
            let lease = t.lease_content_resource(key.grant, RESOURCE);
            if cancel {
                assert!(lease.is_err());
            } else {
                assert_eq!(lease.unwrap().cpu_bytes().unwrap(), &[1, 2, 3, 255]);
            }
        })
        .unwrap();
    peer.image_forget(offer).unwrap();
    eprintln!(
        "bundled_transport_proof supplied_service_iterations={visits} wire_services={wire_services} physical_owner_passes=unmeasured worker_completion=asynchronous native_completion=simulated"
    );
}

fn ring_ready(peer: &mut ShellConnection) -> bool {
    if peer.image_adapter().unwrap().ring_identity().is_none() {
        return false;
    }
    match peer.image_acquire_ring_fill(4, Instant::now()) {
        Ok(mut fill) => {
            peer.image_abort_ring_fill(&mut fill).unwrap();
            true
        }
        Err(
            sophia_shell_client::ImageAdapterError::Again
            | sophia_shell_client::ImageAdapterError::Busy,
        ) => false,
        Err(error) => panic!("ring setup: {error:?}"),
    }
}

fn submit(
    peer: &mut ShellConnection,
    stream: &mut FrameStream,
    generation: u64,
    retire: Option<ShellFrameRetire>,
) -> u64 {
    let binding = stream.key().unwrap();
    let resource = ContentResourceId {
        id: generation,
        ..RESOURCE
    };
    let mut commit = ShellFrameRecord::Commit(sophia_protocol::shell_files::ShellFrameCommit {
        transaction: TransactionId::from_raw(30 + generation),
        image: None,
        retire,
        candidate: ContentCandidate {
            grant: binding.grant,
            output: binding.output,
            candidate_generation: generation,
            facts_generation: 1,
            pacing_permit: binding.stream_id,
            interaction_generation: 1,
            surfaces: vec![ContentSurface {
                allocation: binding.allocation,
                scale_generation: 1,
                role: 1,
                edge: 1,
                margins: ContentMargins::default(),
                reservation_extent: 1,
                parent_surface_index: u16::MAX,
                anchor_parent_rect: ContentPixelRect::default(),
            }],
            placements: vec![ContentPlacement {
                resource,
                surface_index: 0,
                destination_x_px: 0,
                destination_y_px: 0,
            }],
            targets: vec![],
        },
    });
    let (_, offer) = stream
        .submit_ring(
            peer,
            &mut commit,
            RingUpload {
                resource: resource.id,
                resource_generation: 1,
                allocation: binding.allocation.id,
                allocation_generation: 1,
                output: binding.output.id,
                output_generation: 1,
                topology_generation: 1,
                width: 1,
                height: 1,
            },
            Instant::now(),
            |pixels| pixels.copy_from_slice(&[generation.try_into().unwrap(), 2, 3, 255]),
        )
        .unwrap();
    assert!(!stream.has_credit());
    assert!(offer > 0);
    offer
}

#[test]
fn second_output_keeps_its_frame_while_first_receipt_is_unread() {
    two_output_receipts(false);
}

#[test]
fn first_output_presents_again_while_second_output_awaits_its_flip() {
    two_output_receipts(true);
}

fn two_output_receipts(delay_fourth: bool) {
    let mut h = Harness::new();
    let heads = panel_heads();
    h.backend = SessionContentFixture::new(&heads).unwrap();
    h.owner.enable_frame_transactions(true, true).unwrap();
    let (key, mut peer) = wire::connect_lane(&mut h.owner, 0);
    let (launcher, _neighbor) = wire::connect(&mut h.owner, 1);
    let outputs = [OUTPUT, ContentOutputId { id: 2, ..OUTPUT }];
    h.owner
        .with_service(key, |_, t| {
            wire::allocate_outputs(t, &mut peer, 1, &outputs)
        })
        .unwrap();
    let mut streams = outputs.map(|output| {
        let mut stream = FrameStream::new();
        stream
            .open(
                &mut peer,
                TransactionId::from_raw(20 + output.id),
                ShellFrameStreamKey {
                    grant: key.grant,
                    output,
                    allocation: ContentAllocationId {
                        id: output.id,
                        ..ALLOCATION
                    },
                    facts_generation: 1,
                    stream_id: output.id,
                },
            )
            .unwrap();
        stream
    });
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut presented = Vec::new();
    let mut released = Vec::new();
    let mut offers = Vec::new();
    let mut sent = 0;
    let mut submitted = 0;
    let mut fourth_held = false;
    let frames = if delay_fourth { 5 } else { 4 };
    loop {
        assert!(
            Instant::now() < deadline,
            "sent={sent} submitted={submitted} fourth_held={fourth_held} presented={presented:?} released={released:?}"
        );
        if submitted != 3 {
            peer.poll_io().unwrap();
            // A free ring slot does not free its producer offer record.
            offers.retain(|&offer| {
                if peer.image_ring_offer(offer).unwrap().state != RingOfferState::Settled {
                    return true;
                }
                peer.image_forget(offer).unwrap();
                false
            });
        }
        for failure in h.owner.processes.turn_connected() {
            assert!(failure.is_none(), "{failure:?}");
        }
        h.owner
            .with_service(key, |service, t| {
                let ShellComponentService::Bar(bar) = service else {
                    panic!("bar required")
                };
                let allocations = t.content_allocation_snapshots();
                let contexts = outputs.map(|output| ContentCandidateContext {
                    output,
                    facts_generation: 1,
                    interaction_generation: 1,
                    allocations: &allocations,
                });
                let now = crate::shell_component_connections::content_now_msec();
                t.service_content_resources(now).unwrap();
                t.service_content_candidates(&contexts, now).unwrap();
                // Complete 3 while 4 still belongs to the candidate store.
                // The next owner turn must submit 4 without a peer read of 3.
                let both = outputs
                    .iter()
                    .all(|o| t.next_content_submission_for(|a| a == *o).is_some());
                if (submitted != 2 || both)
                    && let Some((output, generation)) =
                        t.next_content_submission_for(|o| o == outputs[(submitted % 2) as usize])
                {
                    assert_eq!(generation, submitted + 1);
                    let bundle = t.begin_content_submission(output, generation, now).unwrap();
                    prepare_on(&mut bar.content, t, &mut h.backend, &heads, bundle);
                    let id = OutputId::from_raw(output.id);
                    h.backend.simulate_submit(id);
                    submitted = generation;
                    // Hold the second output until the first reuses its returned credit.
                    if delay_fourth && generation == 4 {
                        fourth_held = true;
                    } else {
                        h.backend.simulate_completion(id);
                        assert!(bar.observe_presentation(t, h.backend.runtime()).unwrap());
                    }
                }
                if fourth_held && presented.len() == 4 && released.len() == 2 {
                    assert_eq!(presented, [1, 2, 3, 5]);
                    assert!(streams[0].has_credit());
                    assert!(!streams[1].has_credit());
                    assert_eq!(h.backend.copied_backings(), 3);
                    h.backend.simulate_completion(heads[1].id);
                    assert!(bar.observe_presentation(t, h.backend.runtime()).unwrap());
                    assert!(!bar.observe_presentation(t, h.backend.runtime()).unwrap());
                    fourth_held = false;
                }
                t.poll_io().unwrap();
            })
            .unwrap();
        if submitted != 3 {
            while let Some(event) = peer.take_frame().unwrap() {
                let output = match &event {
                    ShellFrameRecord::Opened { key, .. } => key.output,
                    ShellFrameRecord::Outcome { outcome, .. } => {
                        assert_eq!(outcome.kind, 2);
                        assert_eq!(
                            outcome.output,
                            outputs[((outcome.candidate_generation - 1) % 2) as usize]
                        );
                        presented.push(outcome.candidate_generation);
                        outcome.output
                    }
                    _ => panic!("unexpected frame event {event:?}"),
                };
                streams[usize::from(output != OUTPUT)]
                    .observe(&event)
                    .unwrap();
            }
            while let Some((_, event)) = peer.take_content().unwrap() {
                match event {
                    ShellContentRecord::ResourceReleased(r) => {
                        assert_eq!((r.grant, r.reason), (key.grant, 0));
                        assert_eq!(r.resource.generation, RESOURCE.generation);
                        assert!(submitted >= r.resource.id + 2);
                        assert!(!fourth_held || r.resource.id != 2);
                        released.push(r.resource.id);
                    }
                    ShellContentRecord::ResourceStatus(s) => assert_eq!(s.status, 2),
                    other => panic!("unexpected content event {other:?}"),
                }
            }
        }
        if presented.len() == frames && released.len() == frames - 2 && offers.is_empty() {
            break;
        }
        if (sent == submitted || sent == 3)
            && sent < frames as u64
            && streams[(sent % 2) as usize].has_credit()
            && (sent < 2 || presented.len() >= 2)
            && ring_ready(&mut peer)
        {
            let retire = (sent >= 2).then(|| ShellFrameRetire {
                transaction: TransactionId::from_raw(50 + sent),
                resource: ContentResourceId {
                    id: sent - 1,
                    ..RESOURCE
                },
            });
            offers.push(submit(
                &mut peer,
                &mut streams[(sent % 2) as usize],
                sent + 1,
                retire,
            ));
            sent += 1;
        }
        std::thread::yield_now();
    }
    released.sort_unstable();
    if delay_fourth {
        assert_eq!(presented, [1, 2, 3, 5, 4]);
        assert_eq!(released, [1, 2, 3]);
    } else {
        assert_eq!(presented, [1, 2, 3, 4]);
        assert_eq!(released, [1, 2]);
    }
    assert!(streams.iter().all(FrameStream::has_credit));
    assert_eq!(h.backend.copied_backings(), 2);
    h.owner.with_service(launcher, |_, _| ()).unwrap();
}
