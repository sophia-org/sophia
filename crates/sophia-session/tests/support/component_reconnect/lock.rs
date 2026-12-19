use super::*;
use crate::live_session::LiveIndicatorAdmission;

pub(super) fn lock_cover() -> sophia_engine::SessionLockCover {
    sophia_engine::SessionLockCover::fill(
        sophia_engine::SessionLockEpoch::from_raw(1).unwrap(),
        sophia_engine::CompositorRgb8 {
            red: 0,
            green: 0,
            blue: 0,
        },
    )
}

#[test]
fn idle_panel_after_unlock_accepts_fresh_input_on_its_original_receipt() {
    let mut h = Harness::new();
    let (key, mut peer, _lease) = h.connect(0);
    h.candidate(key, &mut peer, 1);
    h.backend.simulate_submit(output().id);
    h.complete(key, &mut peer, 1);
    let before = h.backend.runtime().input_projections()[0].content[0].targets[0].clone();
    let bands = h.owner.work_area_bands();
    let issue_old = |h: &mut Harness| {
        component_service::issue_component_activation(
            &mut h.owner,
            before.clone(),
            h.backend.runtime(),
            &mut h.catalog,
        )
        .unwrap()
    };
    h.backend.queue_lock(Some(lock_cover()));
    // The old frame is still visible while the cover waits for its flip.
    assert_eq!(issue_old(&mut h), None);
    h.backend.simulate_submit(output().id);
    h.backend.simulate_completion(output().id);
    h.service_in(&[output()], ComponentPresentation::Covered);
    assert!(
        h.backend.runtime().input_projections()[0]
            .content
            .is_empty()
    );
    assert_eq!(h.owner.work_area_bands(), bands);

    h.backend.queue_lock(None);
    h.backend.simulate_submit(output().id);
    h.backend.simulate_completion(output().id);
    let after = &h.backend.runtime().input_projections()[0].content[0].targets[0];
    assert!(!sophia_engine::content_target_continues(&before, after));
    assert_eq!(after.presentation_epoch, before.presentation_epoch);
    assert_eq!(issue_old(&mut h), None);
    let action = h.issue_current(key, &mut peer);
    assert_eq!(action.presentation_epoch, before.presentation_epoch);
    assert_eq!(action.candidate_generation, 1);
}

#[test]
fn lock_cancels_only_unsubmitted_panel_work_and_preserves_the_grant() {
    let mut h = Harness::new();
    let (key, mut peer, _lease) = h.connect(0);
    h.candidate(key, &mut peer, 1);
    h.backend.simulate_submit(output().id);
    h.backend.queue_lock(Some(lock_cover()));
    h.owner
        .with_service(key, |_, t| {
            wire::pending_candidate_on(t, &mut peer, 2, OUTPUT, 1, RESOURCE);
        })
        .unwrap();
    h.service_in(&[output()], ComponentPresentation::Covered);
    h.service_in(&[output()], ComponentPresentation::Covered);
    h.owner
        .with_service(key, |_, t| {
            assert_eq!(t.next_content_submission(), None);
            let (_, ShellContentRecord::CandidateOutcome(cancel)) = wire::read(t, &mut peer) else {
                panic!("expected cancellation");
            };
            assert_eq!(
                cancel,
                ContentCandidateOutcome {
                    grant: key.grant,
                    output: OUTPUT,
                    candidate_generation: 2,
                    kind: 3,
                    reason: ContentReason::Cancelled as u16,
                    presentation_epoch: 0,
                    work_area_generation: 0,
                    wm_commit_generation: 0,
                }
            );
        })
        .unwrap();
    assert!(h.owner.work_area_bands().is_empty());
    // The earlier submission retires before the deferred cover. Only its
    // own completion can publish generation 1.
    h.complete(key, &mut peer, 1);
    assert!(h.backend.retry().unwrap());
    h.backend.simulate_submit(output().id);
    h.backend.simulate_completion(output().id);
    assert!(
        h.backend.runtime().input_projections()[0]
            .content
            .is_empty()
    );
    h.backend.queue_lock(None);
    h.backend.simulate_submit(output().id);
    h.backend.simulate_completion(output().id);
    h.candidate(key, &mut peer, 3);
    h.backend.simulate_submit(output().id);
    h.complete(key, &mut peer, 3);
    assert_eq!(h.owner.work_area_bands().len(), 1);
}

#[test]
fn covered_panel_cannot_send_an_old_action_to_the_wm_after_unlock() {
    use ShellIndicatorActivationStatus::{Accepted, Stale};
    let mut h = Harness::new();
    let heads = panel_heads();
    let right = ContentOutputId { id: 2, ..OUTPUT };
    h.backend = SessionContentFixture::new(&heads).unwrap();
    let (key, mut peer) = wire::connect(&mut h.owner, 0);
    h.owner
        .with_service(key, |_, t| {
            wire::allocate_outputs(t, &mut peer, 1, &[OUTPUT, right])
        })
        .unwrap();
    let _left = h.submit_panel(key, &mut peer, &heads, OUTPUT, 1, 1);
    let _right = h.submit_panel(key, &mut peer, &heads, right, 2, 1);
    h.complete(key, &mut peer, 1);
    let old = h.issue_current(key, &mut peer);

    // The lock owns input before any replacement pixels retire.
    h.owner.revoke_pending_actions().unwrap();
    h.service_in(&heads, ComponentPresentation::Covered);
    h.backend.simulate_completion(heads[1].id);
    h.service_on(&heads);

    h.owner
        .with_service(key, |_, t| {
            let (_, ShellContentRecord::Action(cancel)) = wire::read(t, &mut peer) else {
                panic!("expected Cancel")
            };
            assert_eq!(
                cancel,
                ContentAction {
                    kind: 3,
                    ..old.clone()
                }
            );
            wire::outcome(t, &mut peer, 2, 2);
        })
        .unwrap();
    assert_eq!(h.owner.work_area_bands().len(), 2);
    let fresh = h.issue_published(key, &mut peer);
    assert!(fresh.event_id > old.event_id);
    let mut queue = std::collections::VecDeque::new();
    let mut next = 100;
    for (action, expected) in [(old, Stale), (fresh, Accepted)] {
        let ack = ContentActionAck {
            grant: action.grant,
            output: action.output,
            candidate_generation: action.candidate_generation,
            presentation_epoch: action.presentation_epoch,
            interaction_generation: action.interaction_generation,
            allocation: action.allocation,
            target_id: action.target_id,
            target_generation: action.target_generation,
            action_id: action.action_id,
            event_id: action.event_id,
            disposition: 1,
        };
        let publication = Harness::publication();
        let activation = ShellIndicatorActivation {
            connection_epoch: key.grant.connection_epoch,
            snapshot_generation: publication.generation,
            output: heads[0].id,
            indicator: action.target_id,
            action: action.action_id,
            event_id: action.event_id,
        };
        let tx = TransactionId::from_raw(80 + 2 * action.event_id);
        let response = peer
            .enqueue_indicator_action_response_tracked(
                TransactionId::from_raw(tx.raw() - 1),
                &ack,
                Some((tx, &activation)),
            )
            .unwrap();
        h.owner
            .with_service(key, |service, t| {
                let ShellComponentService::Bar(bar) = service else {
                    panic!("panel")
                };
                wire::flush(t, &mut peer, response);
                let presented = h
                    .backend
                    .runtime()
                    .input_projections()
                    .iter()
                    .flat_map(|p| p.content.iter());
                bar.service_actions_from(t, presented).unwrap();
                assert!(
                    bar.service_indicator_activation(t, |action, output| {
                        LiveIndicatorAdmission {
                            policy_connection_epoch: 1,
                            publication: &publication,
                            outputs: &heads,
                            output_generations: &heads.iter().map(|o| (o.id, 1)).collect(),
                            capabilities: SOPHIA_WM_CAPABILITY_OUTPUT_ACTIONS,
                            next_transaction: &mut next,
                            queue: &mut queue,
                            in_flight_source: None,
                            in_flight: false,
                        }
                        .enqueue(action, output)
                    })
                    .unwrap()
                );
                let deadline = Instant::now() + Duration::from_secs(5);
                loop {
                    t.poll_io().unwrap();
                    if let Some((reply, outcome)) =
                        peer.poll_indicator_activation_outcome().unwrap()
                    {
                        assert_eq!(
                            (reply, outcome.event_id, outcome.status),
                            (tx, action.event_id, expected)
                        );
                        break;
                    }
                    assert!(Instant::now() < deadline, "indicator outcome missing");
                    std::thread::yield_now();
                }
            })
            .unwrap();
        assert_eq!(queue.len(), usize::from(expected == Accepted));
        assert_eq!(next, 100 + u64::from(expected == Accepted));
    }
}
