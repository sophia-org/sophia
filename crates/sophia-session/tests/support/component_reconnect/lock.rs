use super::*;
use crate::live_session::{LiveIndicatorAdmission, LiveOutputTopologyPhase};
use crate::session_lock::SessionLockState;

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
        let ack = wire::consumed(&action);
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
                    bar.service_indicator_activation(t, false, |action, output| {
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
                let (reply, outcome) = wire::activation_outcome(t, &mut peer);
                assert_eq!(
                    (reply, outcome.event_id, outcome.status),
                    (tx, action.event_id, expected)
                );
            })
            .unwrap();
        assert_eq!(queue.len(), usize::from(expected == Accepted));
        assert_eq!(next, 100 + u64::from(expected == Accepted));
    }
}

/// A WM owner whose committed publication offers one action. Bind the root
/// first: it must be released last.
fn wm_with_indicator() -> (impl Sized, LiveWmSession) {
    let (root, mut wm) = LiveWmSession::supplied();
    let public = wm.public.as_mut().unwrap();
    public.selected_capabilities |= SOPHIA_WM_CAPABILITY_OUTPUT_ACTIONS;
    let request = public.reducer.issue_request(vec![output().id]).unwrap();
    assert_eq!(
        public.reducer.apply_proposal(&PolicyProjectionProposal {
            transaction: TransactionId::from_raw(70),
            connection_epoch: request.connection_epoch,
            request_id: request.request_id,
            base_generation: request.scene_generation,
            active_output: output().id,
            outputs: vec![PolicyOutputProjection {
                output: output().id,
                placements: vec![],
                focus: None,
            }],
            presentation: None,
            launch_contexts: vec![],
            output_launch_contexts: vec![],
            translation_groups: vec![],
            tab_groups: vec![],
            indicators: Harness::publication().indicators,
            output_statuses: vec![],
        }),
        PolicyProjectionOutcome::Committed
    );
    (root, wm)
}

fn direct_activation(shown: &ShellIndicatorSnapshot, event_id: u64) -> ShellIndicatorActivation {
    let indicator = &shown.indicators[0];
    ShellIndicatorActivation {
        connection_epoch: shown.connection_epoch,
        snapshot_generation: shown.generation,
        output: indicator.output,
        indicator: indicator.indicator,
        action: indicator.action,
        event_id,
    }
}

/// A bar without content input activates directly, so no issued action is there
/// for the lock to revoke. The component pass and WM admission are Session's
/// own; the lock's cover pixels and the WM process are not run.
#[test]
fn locked_session_refuses_a_direct_bar_activation() {
    use ShellIndicatorActivationStatus::{Accepted, Stale};
    let (_root, wm) = wm_with_indicator();
    let mut h = Harness::inventory(1, None);
    h.owner.policy = ShellContentAdmissionPolicy::Granted {
        discrete_input: false,
    };
    h.wm = Some(wm);
    let (key, mut peer) = wire::connect(&mut h.owner, 0);
    h.service();
    let shown = h.read_indicators(key, &mut peer);

    // The unlocked row shows that this same request reaches the WM. Draining
    // hides the cover from the presentation, but not from the lock.
    for (event_id, locked, draining, expected) in [
        (1, false, false, Accepted),
        (2, true, false, Stale),
        (3, true, true, Stale),
    ] {
        if locked {
            h.lock.lock().unwrap();
            h.owner.revoke_pending_actions().unwrap();
        }
        let tx = TransactionId::from_raw(80 + event_id);
        let activation = direct_activation(&shown, event_id);
        let admission = peer
            .enqueue_indicator_activation_tracked(tx, &activation)
            .unwrap();
        h.owner
            .with_service(key, |_, t| wire::flush(t, &mut peer, admission))
            .unwrap();
        let presentation = ComponentPresentation::for_turn(
            true,
            LiveOutputTopologyPhase::Stable,
            h.lock.cover_epoch().is_some(),
            draining,
        );
        assert_eq!(presentation == ComponentPresentation::Draining, draining);
        h.service_in(&[output()], presentation);
        let queue = &mut h.wm.as_mut().unwrap().public.as_mut().unwrap().queue;
        assert_eq!(
            queue.drain(..).count(),
            usize::from(expected == Accepted),
            "WM causes queued with locked={locked}"
        );
        let (reply, outcome) = h
            .owner
            .with_service(key, |_, t| wire::activation_outcome(t, &mut peer))
            .unwrap();
        assert_eq!(
            (reply, outcome.event_id, outcome.status),
            (tx, event_id, expected)
        );
    }
}

/// The older single shell on the same direct path. Its owner-loop block is
/// inline, so this repeats that block's publication and activation calls. The
/// only lock fact that reaches this shell today is the revocation at lock start.
#[test]
fn locked_session_refuses_a_direct_activation_from_the_older_shell() {
    use ShellIndicatorActivationStatus::{Accepted, Stale};
    let (_root, mut wm) = wm_with_indicator();
    let (mut shell, mut peer) = connect_legacy(false);
    let publication = wm.indicator_publication();
    let active = wm.active_output();
    shell
        .service_indicators(publication.as_ref(), active)
        .unwrap();
    let shown = wire::indicators(&mut shell.transport.connection(), &mut peer);

    let mut lock = SessionLockState::new();
    for (event_id, locked, expected) in [(1, false, Accepted), (2, true, Stale)] {
        if locked {
            lock.lock().unwrap();
            shell.revoke_pending_actions();
        }
        assert_eq!(lock.holds_input(), locked);
        let tx = TransactionId::from_raw(80 + event_id);
        let admission = peer
            .enqueue_indicator_activation_tracked(tx, &direct_activation(&shown, event_id))
            .unwrap();
        wire::flush(&mut shell.transport.connection(), &mut peer, admission);
        shell
            .service_indicators(publication.as_ref(), active)
            .unwrap();
        assert!(
            shell
                .service_indicator_activation(lock.cover_epoch().is_some(), |action, output| {
                    wm.enqueue_indicator_action(action, output)
                })
                .unwrap()
        );
        assert_eq!(
            wm.public.as_mut().unwrap().queue.drain(..).count(),
            usize::from(expected == Accepted),
            "WM causes queued with locked={locked}"
        );
        let (reply, outcome) =
            wire::activation_outcome(&mut shell.transport.connection(), &mut peer);
        assert_eq!(
            (reply, outcome.event_id, outcome.status),
            (tx, event_id, expected)
        );
    }
}
