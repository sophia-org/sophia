use super::*;

#[test]
fn final_flip_after_shutdown_retires_without_reopening_the_panel() {
    shutdown_with_submission(true, true);
    // Another head can time out even though this one completed.
    shutdown_with_submission(true, false);
    shutdown_with_submission(false, false);
}

fn shutdown_with_submission(completed: bool, drained: bool) {
    let mut h = Harness::new();
    let (key, mut peer, pixels) = h.connect(0);
    h.candidate(key, &mut peer, 1);
    h.backend.simulate_submit(output().id);
    drop(pixels);

    // Session stops component admission before draining the last native flip.
    h.owner.request_shutdown().unwrap();
    h.owner
        .settle_revocations(Some(h.backend.runtime_mut()))
        .unwrap();
    assert_eq!(h.owner.collect().candidates, 1);
    if completed {
        h.backend.simulate_completion(output().id);
    }
    assert_eq!(
        h.backend
            .runtime()
            .shell_content_presentation_epoch(output().id, key.grant, 1)
            .is_some(),
        completed
    );
    assert!(h.owner.with_service(key, |_, _| ()).is_err());
    let report = h.backend.finish_drain(
        drained,
        ShellComponentSession::before_detach(Some(&mut h.owner)),
    );
    assert_eq!(report.outcome.drained(), drained);
    assert_eq!(
        h.backend
            .runtime()
            .shell_content_presentation_epoch(output().id, key.grant, 1),
        None
    );
    h.backend.runtime_mut().shutdown_presentations().unwrap();
    h.owner
        .settle_revocations(Some(h.backend.runtime_mut()))
        .unwrap();
    // Only a submission without feedback needs the backend-drop fallback.
    let unresolved = usize::from(!completed);
    assert_eq!(h.owner.collect().candidates, unresolved);
    let backend = std::mem::replace(
        &mut h.backend,
        SessionContentFixture::new(&[output()]).unwrap(),
    );
    let (settled, accounting) = h
        .owner
        .finish_after_backend_drop(backend)
        .unwrap_or_else(|_| panic!("backend still active"));
    assert_eq!(settled, unresolved);
    assert!(accounting.quiescent());
}

#[cfg(feature = "experimental-native-frame-transaction")]
#[test]
fn expired_permit_retires_only_its_grant_while_another_output_awaits_completion() {
    let mut h = Harness::new();
    let heads = panel_heads();
    let right = ContentOutputId { id: 2, ..OUTPUT };
    let outputs = [OUTPUT, right];
    h.backend = SessionContentFixture::new(&heads).unwrap();
    h.owner.enable_frame_transactions(false, false).unwrap();
    let (launcher, _neighbor) = wire::connect(&mut h.owner, 1);
    let present = |h: &mut Harness, key, peer: &mut ShellConnection, extent| {
        h.owner
            .with_service(key, |_, t| {
                wire::allocate_outputs(t, peer, extent, &outputs)
            })
            .unwrap();
        for (head, output) in heads.iter().zip(outputs) {
            h.submit_panel(key, peer, &heads, output, output.id, 1);
            h.backend.simulate_completion(head.id);
            h.owner
                .with_service(key, |service, t| {
                    let ShellComponentService::Bar(bar) = service else {
                        panic!("panel")
                    };
                    assert!(bar.observe_presentation(t, h.backend.runtime()).unwrap());
                    wire::outcome(t, peer, output.id, 2);
                })
                .unwrap();
        }
    };
    let (old, mut peer) = wire::connect_revision(&mut h.owner, 0, 13);
    present(&mut h, old, &mut peer, 1);
    assert_eq!(h.owner.work_area_bands().len(), 2);
    h.submit_panel(old, &mut peer, &heads, OUTPUT, 3, 1);
    let resource = ContentResourceId { id: 4, ..RESOURCE };
    wire::upload_sealed(
        &mut wire::Component(&mut h.owner, old),
        &mut peer,
        right,
        resource,
        1,
        (1, 1),
        &[1, 2, 3, 255],
    );
    let error = h
        .owner
        .with_service(old, |_, t| {
            let deadline = wire::queue_candidate_on(t, &mut peer, 4, right, 1, resource);
            let allocations = t.content_allocation_snapshots();
            let context = ContentCandidateContext {
                output: right,
                facts_generation: 1,
                interaction_generation: 1,
                allocations: &allocations,
            };
            t.service_content_candidates(&[context], deadline)
                .unwrap_err()
        })
        .unwrap();
    assert_eq!(
        error,
        ShellTransportError::ContentCandidate(sophia_runtime::ContentCandidateError::Stale)
    );
    h.owner.fail_service_at(old, "bar", &error).unwrap();
    assert_eq!(
        h.owner.phase(old).unwrap(),
        ComponentConnectionPhase::Revoked
    );
    drop(peer);
    assert_eq!(
        h.owner
            .settle_revocations(Some(h.backend.runtime_mut()))
            .unwrap(),
        1
    );
    assert_eq!(h.owner.accounting().candidates, 1);

    // Losing the right head while disconnected withdraws its reservation.
    // Its return alone cannot restore the old panel's claim.
    h.owner.retry_at[old.slot] = Some(Instant::now() + Duration::from_secs(60));
    h.service_on(&heads[..1]);
    let left = h.owner.work_area_bands();
    assert_eq!(left.len(), 1);
    assert_eq!((left[0].band.span.start, left[0].band.depth), (0, 1));
    h.service_on(&heads);
    assert_eq!(h.owner.work_area_bands(), left);

    // Connect before the left flip. Its completion still belongs to the old grant.
    let (fresh, mut peer) = wire::connect_revision(&mut h.owner, 0, 13);
    assert_ne!(fresh.grant, old.grant);
    assert!(h.owner.with_service(old, |_, _| ()).is_err());
    assert_eq!(h.owner.accounting().candidates, 1);
    h.backend.simulate_completion(heads[0].id);
    assert_eq!(
        h.owner
            .settle_revocations(Some(h.backend.runtime_mut()))
            .unwrap(),
        0
    );
    assert_eq!(h.owner.work_area_bands(), left);
    assert_no_activation(&mut h);
    let shown = h.owner.collect();
    assert_eq!(shown.candidates, 0);
    assert_eq!(shown.retired_epochs, 1);
    assert_eq!(shown.memory.backing, 8);

    present(&mut h, fresh, &mut peer, 2);
    h.owner.with_service(launcher, |_, _| ()).unwrap();
    let bands = h.owner.work_area_bands();
    assert_eq!(
        bands
            .iter()
            .map(|claim| claim.band.depth)
            .collect::<Vec<_>>(),
        [2, 2]
    );
    let replaced = h.owner.collect();
    assert_eq!(replaced.retired_epochs, 0);
    assert_eq!(replaced.memory.backing, 8);
}

#[test]
fn component_root_includes_heads_above_and_left_of_zero() {
    use crate::live_session::wm_root_bounds;
    let left = Rect {
        x: -64,
        y: -8,
        width: 64,
        height: 32,
    };
    let right = Rect {
        x: 0,
        y: 0,
        width: 32,
        height: 16,
    };
    let bounds = [(output().id, left), (OutputId::from_raw(2), right)];
    let root = wm_root_bounds(&bounds).unwrap();
    assert_eq!(root, Rect { width: 96, ..left });
    let band = sophia_engine::shell_reservation_band(
        ShellV1WorkAreaReservation {
            edge: ShellV1ReservationEdge::Top,
            thickness_px: 2,
        },
        root,
        left,
    )
    .unwrap();
    assert_eq!((band.span.start, band.span.end, band.depth), (-64, 0, 2));
    assert_eq!(
        wm_root_bounds(&[
            (
                output().id,
                Rect {
                    x: i32::MIN,
                    ..left
                }
            ),
            bounds[1]
        ]),
        None
    );
}

#[test]
fn replacement_preserves_each_output_until_its_own_presentation() {
    let mut h = Harness::new();
    let heads = panel_heads();
    let outputs = [OUTPUT, ContentOutputId { id: 2, ..OUTPUT }];
    h.backend = SessionContentFixture::new(&heads).unwrap();
    let (launcher, launcher_peer) = wire::connect(&mut h.owner, 1);
    for extent in [1, 2, 3] {
        let (key, mut peer) = wire::connect(&mut h.owner, 0);
        h.owner
            .with_service(key, |_, t| {
                wire::allocate_outputs(t, &mut peer, extent, &outputs)
            })
            .unwrap();
        for (index, output) in outputs.into_iter().enumerate() {
            let before = h.owner.work_area_bands();
            let _pixels = h.submit_panel(key, &mut peer, &heads, output, output.id, 1);
            assert_eq!(h.owner.work_area_bands(), before);
            if (extent, index) == (2, 1) {
                // The second peer disconnects with only its left frame presented.
                break;
            }
            h.backend.simulate_completion(heads[index].id);
            h.owner
                .with_service(key, |service, t| {
                    let ShellComponentService::Bar(bar) = service else {
                        panic!("panel")
                    };
                    assert!(bar.observe_presentation(t, h.backend.runtime()).unwrap());
                    wire::outcome(t, &mut peer, output.id, 2);
                })
                .unwrap();
            let bands = h.owner.work_area_bands();
            let observed: Vec<_> = bands
                .iter()
                .map(|b| (b.band.span.start, b.band.depth))
                .collect();
            let expected = match (extent, index) {
                (1, 0) => vec![(0, 1)],
                (1, 1) => vec![(0, 1), (64, 1)],
                (2, 0) => vec![(0, 2), (64, 1)],
                (3, 0) => vec![(0, 3), (64, 1)],
                (3, 1) => vec![(0, 3), (64, 3)],
                _ => unreachable!(),
            };
            assert_eq!(observed, expected);
        }
        h.owner.stop(key).unwrap();
        drop(peer);
        assert_eq!(
            h.owner
                .settle_revocations(Some(h.backend.runtime_mut()))
                .unwrap(),
            1
        );
        assert!(h.backend.claims().is_empty());
        if extent == 2 {
            let before = h.owner.work_area_bands();
            h.backend.simulate_completion(heads[1].id);
            assert_eq!(h.owner.work_area_bands(), before);
            assert!(h.owner.with_service(key, |_, _| ()).is_err());
            assert_no_activation(&mut h);
        }
        h.owner.with_service(launcher, |_, _| ()).unwrap();
    }
    // Removing the left head moves the surviving reservation to the root origin.
    assert_eq!(h.owner.work_area_bands().len(), 2);
    h.service_on(&heads[1..]);
    let bands = h.owner.work_area_bands();
    assert_eq!(bands.len(), 1);
    assert_eq!((bands[0].band.span.start, bands[0].band.depth), (0, 3));
    // The removed head's old claim must not reappear when it returns.
    h.service();
    assert!(h.owner.work_area_bands().is_empty());
    h.owner.request_shutdown().unwrap();
    h.owner
        .settle_revocations(Some(h.backend.runtime_mut()))
        .unwrap();
    drop(launcher_peer);
    h.backend.teardown();
    let backend = std::mem::replace(&mut h.backend, SessionContentFixture::new(&heads).unwrap());
    let (settled, accounting) = h
        .owner
        .finish_after_backend_drop(backend)
        .unwrap_or_else(|_| panic!("final fixture owner transfer"));
    assert_eq!(settled, 1);
    assert!(accounting.quiescent());
}

fn assert_no_activation(h: &mut Harness) {
    let projections = h.backend.runtime().input_projections();
    assert_eq!(projections.len(), 2);
    for head in projections {
        let target = head.content[0].targets[0].clone();
        assert_eq!(
            component_service::issue_component_activation(
                &mut h.owner,
                target,
                h.backend.runtime(),
                &mut h.catalog
            )
            .unwrap(),
            None
        );
    }
}

#[test]
fn hotplug_debounce_reports_the_last_flip_without_starting_another() {
    use crate::live_session::{LiveOutputTopologyPhase, LiveOutputTopologyQuarantine};

    let phase = LiveOutputTopologyPhase::Quarantined(LiveOutputTopologyQuarantine::Hotplug);
    drain_last_flip(ComponentPresentation::for_turn(true, phase, false, false));
}

#[test]
fn shutdown_reports_the_last_flip_without_starting_another() {
    let phase = crate::live_session::LiveOutputTopologyPhase::Stable;
    drain_last_flip(ComponentPresentation::for_turn(true, phase, false, true));
}

fn shell_snapshot(
    h: &Harness,
    at_visit: u64,
    before_deadline: bool,
) -> crate::session_shutdown::SessionQuiescenceSnapshot {
    let mut snapshot = crate::session_shutdown::SessionQuiescenceSnapshot::default();
    let outstanding = crate::live_session::account_shell_feedback(
        &mut snapshot,
        Some(at_visit),
        Some(h.backend.runtime()),
        None,
        Some(&h.owner),
        before_deadline,
    );
    assert_eq!(outstanding, h.owner.outcome_ack_pending());
    snapshot
}

#[test]
fn shutdown_counts_a_queued_receipt_only_while_the_role_can_publish_it() {
    let mut h = Harness::new();
    let (key, mut peer, _pixels) = h.connect(0);
    h.candidate(key, &mut peer, 1);
    h.backend.simulate_submit(output().id);
    h.backend.simulate_completion(output().id);
    let at_visit = h.backend.runtime().shell_retirement_serial();
    assert_eq!(
        shell_snapshot(&h, at_visit, false).pending_coordinator_work,
        0
    );
    h.owner
        .with_service(key, |service, t| {
            let ShellComponentService::Bar(bar) = service else {
                panic!("panel")
            };
            assert!(bar.observe_presentation(t, h.backend.runtime()).unwrap());
        })
        .unwrap();
    assert_eq!(
        shell_snapshot(&h, at_visit, false).pending_coordinator_work,
        1
    );
    h.owner.request_shutdown().unwrap();
    assert_eq!(
        shell_snapshot(&h, at_visit, true).pending_coordinator_work,
        0
    );
}

fn drain_last_flip(presentation: ComponentPresentation) {
    use crate::session_shutdown::{
        SessionQuiescence,
        SessionQuiescenceDecision::{Complete, Pending, TimedOut},
    };

    let now = Instant::now();
    let mut drain = SessionQuiescence::new("test", now, Duration::from_secs(2));
    drain.mark_frontend_authority_drained();
    let mut h = Harness::new();
    let (key, mut peer, pixels) = h.connect(0);
    h.candidate(key, &mut peer, 1);
    h.backend.simulate_submit(output().id);
    h.owner
        .with_service(key, |_, t| {
            wire::pending_candidate_on(t, &mut peer, 2, OUTPUT, 1, RESOURCE);
        })
        .unwrap();
    h.service_in(&[output()], presentation);
    assert!(h.owner.work_area_bands().is_empty());
    let at_visit = h.backend.runtime().shell_retirement_serial();
    h.backend.simulate_completion(output().id);
    let after = h.backend.runtime().shell_retirement_serial();
    assert_eq!(after, at_visit.wrapping_add(1));
    let late = shell_snapshot(&h, at_visit, false);
    assert_eq!(drain.decision(now, late), Pending);
    assert_eq!(drain.decision(drain.deadline, late), TimedOut);
    h.service_in(&[output()], presentation);
    assert_eq!(h.owner.work_area_bands().len(), 1);
    if h.owner.output_pending() {
        h.service_in(&[output()], presentation);
    }
    assert!(!h.owner.output_pending());
    assert!(h.owner.outcome_ack_pending());
    assert_eq!(
        drain.decision(now, shell_snapshot(&h, after, true)),
        Pending
    );
    assert_eq!(
        drain.decision(drain.deadline, shell_snapshot(&h, after, false)),
        Complete
    );
    assert_eq!(h.backend.runtime().shell_retirement_serial(), after);
    h.owner
        .with_service(key, |_, t| {
            wire::outcome(t, &mut peer, 1, 2);
            assert_eq!(t.next_content_submission(), Some((OUTPUT, 2)));
        })
        .expect("the old grant must still be able to report its last flip");
    peer.poll_io().unwrap();
    h.service_in(&[output()], presentation);
    assert_eq!(
        drain.decision(now, shell_snapshot(&h, after, true)),
        Complete
    );
    drop(pixels);
    h.owner.set_presentation_available(false).unwrap();
    h.owner
        .settle_revocations(Some(h.backend.runtime_mut()))
        .unwrap();
    assert_eq!(h.owner.collect().candidates, 0);
    assert!(h.owner.with_service(key, |_, _| ()).is_err());
}
