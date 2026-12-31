use super::*;
use crate::live_session::{LiveIndicatorAdmission, LiveOutputTopologyPhase};
use crate::session_lock::{SessionLockState, SessionUnlockVerdict};

#[path = "indicator_stall.rs"]
mod indicator_stall;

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

/// A candidate Session accepted must get its outcome while the cover is up. A
/// client waits a bounded time for it, and a lock has no bound.
#[test]
fn a_candidate_accepted_before_the_lock_is_answered_under_the_cover() {
    for repaint_queued in [true, false] {
        let mut h = Harness::new();
        let (key, mut peer, _lease) = h.connect(0);
        let (_menu, _menu_peer, neighbor) = h.connect(1);
        if repaint_queued {
            h.candidate(key, &mut peer, 1);
            h.backend.simulate_submit(output().id);
            h.complete(key, &mut peer, 1);
            h.candidate(key, &mut peer, 2);
            assert!(h.backend.claims().is_empty());
        } else {
            // Another frame is in flight, so the repaint is still owed.
            h.debt(key, &mut peer, neighbor);
        }
        let receipt = h.backend.runtime().input_projections()[0]
            .content
            .iter()
            .find(|b| b.grant == key.grant)
            .unwrap()
            .presentation_epoch;
        h.backend.queue_lock(Some(lock_cover()));
        h.service_in(&[output()], ComponentPresentation::Covered);
        if repaint_queued {
            h.backend.simulate_submit(output().id);
        }
        h.backend.simulate_completion(output().id);
        h.service_in(&[output()], ComponentPresentation::Covered);
        assert!(h.backend.retry().unwrap());
        h.backend.simulate_submit(output().id);
        h.backend.simulate_completion(output().id);
        assert!(
            h.backend.runtime().input_projections()[0]
                .content
                .is_empty(),
            "the cover is what the output shows"
        );
        let mut answer = None;
        for _ in 0..200 {
            h.service_in(&[output()], ComponentPresentation::Covered);
            h.owner
                .with_service(key, |_, t| t.poll_io().unwrap())
                .unwrap();
            if let Some((_, ShellContentRecord::CandidateOutcome(outcome))) =
                peer.poll_content().unwrap()
            {
                answer = Some((outcome.candidate_generation, outcome.kind, outcome.reason));
                break;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        let expected = if repaint_queued {
            (2, 2, 0)
        } else {
            (2, 3, ContentReason::Cancelled as u16)
        };
        assert_eq!(answer, Some(expected), "repaint_queued={repaint_queued}");
        assert_eq!(h.owner.work_area_bands().len(), 1);

        // Unlock shows the last picture the client was told is presented.
        h.backend.queue_lock(None);
        h.backend.simulate_submit(output().id);
        h.backend.simulate_completion(output().id);
        let shown = &h.backend.runtime().input_projections()[0].content;
        let shown = shown.iter().find(|b| b.grant == key.grant).unwrap();
        assert!(shown.authority_current);
        assert_eq!(
            shown.candidate_generation,
            if repaint_queued { 2 } else { 1 }
        );
        if !repaint_queued {
            assert_eq!(shown.presentation_epoch, receipt);
        }
        h.candidate(key, &mut peer, 3);
        h.backend.simulate_submit(output().id);
        h.complete(key, &mut peer, 3);
    }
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
                    bar.service_indicator_activation(t, &h.lock, |action, output| {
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
            indicator_steps: vec![],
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

/// Session accepts one request for an issued event. Nothing is admitted yet.
fn send_linked(
    h: &mut Harness,
    key: ComponentConnectionKey,
    peer: &mut ShellConnection,
    transaction: u64,
    activation: &ShellIndicatorActivation,
) {
    let admission = peer
        .enqueue_indicator_activation_tracked(TransactionId::from_raw(transaction), activation)
        .unwrap();
    h.owner
        .with_service(key, |_, t| wire::flush(t, peer, admission))
        .unwrap();
}

/// One unlocked component pass answers it.
fn serve_linked(
    h: &mut Harness,
    key: ComponentConnectionKey,
    peer: &mut ShellConnection,
    event_id: u64,
    expected: ShellIndicatorActivationStatus,
    case: &str,
) {
    h.service();
    let accepted = expected == ShellIndicatorActivationStatus::Accepted;
    let queue = &mut h.wm.as_mut().unwrap().public.as_mut().unwrap().queue;
    assert_eq!(
        queue.drain(..).count(),
        usize::from(accepted),
        "{case}: WM causes queued for event {event_id}"
    );
    let (_, outcome) = h
        .owner
        .with_service(key, |_, t| wire::activation_outcome(t, peer))
        .unwrap();
    let reason = if accepted {
        0
    } else {
        ContentReason::Stale as u16
    };
    assert_eq!(
        (outcome.event_id, outcome.status, outcome.reason),
        (event_id, expected, reason),
        "{case}"
    );
}

/// With ordinary input the lock revokes the issued event itself, so its answer
/// does not depend on a pass having seen the lock. The unlocked rows show that
/// the same records reach the WM. The cover's pixels are not run.
#[test]
fn linked_requests_queued_across_an_unseen_lock_are_refused_for_good() {
    use ShellIndicatorActivationStatus::{Accepted, Stale};
    for (name, ack_first, ack_last) in [
        ("ack, request", true, false),
        ("request, ack", false, true),
        ("request without an ack", false, false),
    ] {
        for locked in [false, true] {
            let case = format!("{name}, locked={locked}");
            let (_root, wm) = wm_with_indicator();
            let mut h = Harness::new();
            let (key, mut peer, _lease) = h.connect(0);
            h.candidate(key, &mut peer, 1);
            h.backend.simulate_submit(output().id);
            h.complete(key, &mut peer, 1);
            h.wm = Some(wm);
            h.service();
            let shown = h.read_indicators(key, &mut peer);

            let old = h.issue_published(key, &mut peer);
            let request = direct_activation(&shown, old.event_id);
            let ack = |h: &mut Harness, peer: &mut ShellConnection, action: &ContentAction| {
                let record = ShellContentRecord::ActionAck(wire::consumed(action));
                h.owner
                    .with_service(key, |_, t| wire::send(t, peer, record))
                    .unwrap();
            };
            if ack_first {
                ack(&mut h, &mut peer, &old);
            }
            send_linked(&mut h, key, &mut peer, 80, &request);
            if ack_last {
                ack(&mut h, &mut peer, &old);
            }
            if locked {
                // No pass runs between these.
                h.lock.lock().unwrap();
                h.owner.revoke_pending_actions().unwrap();
                unlock(&mut h.lock);
            }
            let expected = if locked { Stale } else { Accepted };
            serve_linked(&mut h, key, &mut peer, old.event_id, expected, &case);
            if locked && !ack_first && !ack_last {
                let (_, record) = h
                    .owner
                    .with_service(key, |_, t| wire::read(t, &mut peer))
                    .unwrap();
                let cancel = ContentAction {
                    kind: 3,
                    ..old.clone()
                };
                assert_eq!(record, ShellContentRecord::Action(cancel), "{case}");
            }

            // The event is spent either way, and a new click works at once. Its
            // Action is the next content record, so no other Cancel was sent.
            send_linked(&mut h, key, &mut peer, 81, &request);
            serve_linked(&mut h, key, &mut peer, old.event_id, Stale, &case);
            let fresh = h.issue_published(key, &mut peer);
            assert!(fresh.event_id > old.event_id, "{case}");
            ack(&mut h, &mut peer, &fresh);
            let request = direct_activation(&shown, fresh.event_id);
            send_linked(&mut h, key, &mut peer, 82, &request);
            serve_linked(&mut h, key, &mut peer, fresh.event_id, Accepted, &case);
        }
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
/// inline, so this repeats that block's publication and activation calls.
#[test]
fn locked_session_refuses_a_direct_activation_from_the_older_shell() {
    use ShellIndicatorActivationStatus::{Accepted, Stale};
    let (_root, mut wm) = wm_with_indicator();
    let (mut shell, mut peer) = connect_legacy(false);
    let publication = wm.indicator_publication();
    let active = wm.active_output();
    let mut lock = SessionLockState::new();
    shell
        .service_indicators(publication.as_ref(), active, &lock)
        .unwrap();
    let shown = wire::indicators(&mut shell.transport.connection(), &mut peer);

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
            .service_indicators(publication.as_ref(), active, &lock)
            .unwrap();
        assert!(
            shell
                .service_indicator_activation(&lock, |action, output| {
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

fn unlock(lock: &mut SessionLockState) {
    let attempt = lock.begin_attempt().unwrap();
    lock.settle(attempt, SessionUnlockVerdict::Accepted);
    assert!(lock.observe_unlocked(true));
}

/// A direct bar over Session's component pass, one step at a time.
struct DirectBar {
    h: Harness,
    key: ComponentConnectionKey,
    peer: ShellConnection,
    shown: ShellIndicatorSnapshot,
}

impl DirectBar {
    fn new(wm: LiveWmSession) -> Self {
        let mut h = Harness::inventory(1, None);
        h.owner.policy = ShellContentAdmissionPolicy::Granted {
            discrete_input: false,
        };
        h.wm = Some(wm);
        let (key, mut peer) = wire::connect(&mut h.owner, 0);
        h.service();
        let shown = h.read_indicators(key, &mut peer);
        Self {
            h,
            key,
            peer,
            shown,
        }
    }

    /// Session accepts the submission. Nothing is published or admitted.
    fn submit(&mut self, event_id: u64, generation: u64) {
        let activation = ShellIndicatorActivation {
            snapshot_generation: generation,
            ..direct_activation(&self.shown, event_id)
        };
        let peer = &mut self.peer;
        let admission = peer
            .enqueue_indicator_activation_tracked(
                TransactionId::from_raw(80 + event_id),
                &activation,
            )
            .unwrap();
        self.h
            .owner
            .with_service(self.key, |_, t| wire::flush(t, peer, admission))
            .unwrap();
    }

    /// One component pass takes the oldest request.
    fn serve(&mut self, event_id: u64, expected: ShellIndicatorActivationStatus) {
        let presentation = ComponentPresentation::for_turn(
            true,
            LiveOutputTopologyPhase::Stable,
            self.h.lock.cover_epoch().is_some(),
            false,
        );
        self.h.service_in(&[output()], presentation);
        let queue = &mut self.h.wm.as_mut().unwrap().public.as_mut().unwrap().queue;
        assert_eq!(
            queue.drain(..).count(),
            usize::from(expected == ShellIndicatorActivationStatus::Accepted),
            "WM causes queued for event {event_id}"
        );
        let peer = &mut self.peer;
        let (_, outcome) = self
            .h
            .owner
            .with_service(self.key, |_, t| wire::activation_outcome(t, peer))
            .unwrap();
        assert_eq!(
            (outcome.event_id, outcome.status, outcome.reason),
            (event_id, expected, 0)
        );
    }

    /// The set that opens an interval is the same set under the next number.
    fn read_opening_set(&mut self) -> u64 {
        let opening = self.h.read_indicators(self.key, &mut self.peer);
        self.shown.generation += 1;
        assert_eq!(opening, self.shown);
        opening.generation
    }

    fn lock(&mut self) {
        self.h.lock.lock().unwrap();
        self.h.owner.revoke_pending_actions().unwrap();
    }
}

/// Naming the number that the opening set will have does not help: the request
/// was accepted before that set was committed.
#[test]
fn direct_request_accepted_during_a_lock_stays_refused_and_a_fresh_press_works() {
    use ShellIndicatorActivationStatus::{Accepted, Stale};
    let (_root, wm) = wm_with_indicator();
    let mut bar = DirectBar::new(wm);
    let first = bar.shown.generation;
    bar.submit(1, first);
    bar.serve(1, Accepted);

    bar.lock();
    bar.submit(2, first + 1);
    unlock(&mut bar.h.lock);
    bar.serve(2, Stale);
    let second = bar.read_opening_set();
    // The refused event stays spent. A higher one works at once.
    bar.submit(2, second);
    bar.serve(2, Stale);
    bar.submit(3, second);
    bar.serve(3, Accepted);
}

#[test]
fn direct_request_accepted_between_unlock_and_the_opening_set_is_refused() {
    use ShellIndicatorActivationStatus::{Accepted, Stale};
    let (_root, wm) = wm_with_indicator();
    let mut bar = DirectBar::new(wm);
    bar.lock();
    unlock(&mut bar.h.lock);
    bar.submit(1, bar.shown.generation + 1);
    bar.serve(1, Stale);
    let opened = bar.read_opening_set();
    bar.submit(2, opened);
    bar.serve(2, Accepted);
}

#[test]
fn direct_requests_queued_across_an_unseen_lock_are_all_refused() {
    use ShellIndicatorActivationStatus::{Accepted, Stale};
    let (_root, wm) = wm_with_indicator();
    let mut bar = DirectBar::new(wm);
    let open = bar.shown.generation;
    bar.submit(1, open);
    bar.submit(2, open + 1);
    // No pass sees this lock.
    bar.lock();
    unlock(&mut bar.h.lock);
    bar.serve(1, Stale);
    bar.serve(2, Stale);
    let opened = bar.read_opening_set();
    bar.submit(3, opened);
    bar.serve(3, Accepted);
}

/// The older shell again, where publication and activation can be stepped
/// separately, as they are when a full journal defers the opening set.
#[test]
fn deferred_opening_set_keeps_the_interval_closed_and_spends_no_number() {
    use ShellIndicatorActivationStatus::{Accepted, Stale};
    let (_root, mut wm) = wm_with_indicator();
    let (mut shell, mut peer) = connect_legacy(false);
    let publication = wm.indicator_publication().unwrap();
    let active = wm.active_output();
    let mut lock = SessionLockState::new();
    shell
        .service_indicators(Some(&publication), active, &lock)
        .unwrap();
    let mut shown = wire::indicators(&mut shell.transport.connection(), &mut peer);
    let mut press = |shell: &mut LiveMetadataShell,
                     peer: &mut ShellConnection,
                     lock: &SessionLockState,
                     shown: &ShellIndicatorSnapshot,
                     event_id: u64,
                     expected: ShellIndicatorActivationStatus| {
        let admission = peer
            .enqueue_indicator_activation_tracked(
                TransactionId::from_raw(80 + event_id),
                &direct_activation(shown, event_id),
            )
            .unwrap();
        wire::flush(&mut shell.transport.connection(), peer, admission);
        assert!(
            shell
                .service_indicator_activation(lock, |action, output| {
                    wm.enqueue_indicator_action(action, output)
                })
                .unwrap()
        );
        assert_eq!(
            wm.public.as_mut().unwrap().queue.drain(..).count(),
            usize::from(expected == Accepted),
            "WM causes queued for event {event_id}"
        );
        let (_, outcome) = wire::activation_outcome(&mut shell.transport.connection(), peer);
        assert_eq!((outcome.event_id, outcome.status), (event_id, expected));
    };

    // The opening set is still owed, so stamp and set agree with each other
    // but not with the latest lock.
    lock.lock().unwrap();
    unlock(&mut lock);
    press(&mut shell, &mut peer, &lock, &shown, 1, Stale);

    // The peer acknowledges nothing here, so the journal fills.
    let full = (0..400).any(|index| {
        match shell
            .transport
            .connection()
            .publish_indicators(TransactionId::from_raw(1000 + index), &shown)
        {
            Ok(()) => false,
            Err(ShellTransportError::ActivationQueueSaturated) => true,
            Err(error) => panic!("publish: {error}"),
        }
    });
    assert!(full, "the journal never filled");
    for _ in 0..2 {
        shell
            .service_indicators(Some(&publication), active, &lock)
            .unwrap();
        assert_eq!(shell.transport.indicator_interval(), Some(0));
    }

    // The peer reads and acknowledges, and a later pass commits the set.
    let deadline = Instant::now() + Duration::from_secs(5);
    while shell.transport.indicator_interval() != Some(lock.last_lock_epoch()) {
        assert!(Instant::now() < deadline, "the opening set never committed");
        while peer.poll_indicators().unwrap().is_some() {}
        let mut transport = shell.transport.connection();
        transport.service_owner_turn().unwrap();
        transport.poll_io().unwrap();
        shell
            .service_indicators(Some(&publication), active, &lock)
            .unwrap();
        std::thread::yield_now();
    }
    let opening = loop {
        let read = wire::indicators(&mut shell.transport.connection(), &mut peer);
        if read.generation != shown.generation {
            break read;
        }
    };
    shown.generation += 1;
    assert_eq!(opening, shown);
    press(&mut shell, &mut peer, &lock, &shown, 2, Accepted);
}

#[test]
fn direct_generation_is_the_connections_own_checked_count() {
    let (_root, wm) = wm_with_indicator();
    let (mut shell, mut peer) = connect_legacy(false);
    let mut publication = wm.indicator_publication().unwrap();
    publication.generation = 40;
    let active = wm.active_output();
    let mut lock = SessionLockState::new();
    // A new set, only the active output, then a new policy generation.
    for (policy, active, expected) in [(40, active, 1), (40, None, 1), (41, None, 2)] {
        publication.generation = policy;
        shell
            .service_indicators(Some(&publication), active, &lock)
            .unwrap();
        let read = wire::indicators(&mut shell.transport.connection(), &mut peer);
        assert_eq!((read.generation, read.active_output), (expected, active));
    }

    // At the limit nothing is published, reused or opened.
    let last = shell.indicators.last_published.as_mut().unwrap();
    last.generation = u64::MAX;
    let last = last.clone();
    lock.lock().unwrap();
    unlock(&mut lock);
    assert!(
        shell
            .service_indicators(Some(&publication), None, &lock)
            .is_err()
    );
    assert_eq!(shell.transport.indicator_interval(), Some(0));
    assert_eq!(shell.indicators.last_published.as_ref(), Some(&last));
}

#[cfg(all(
    feature = "experimental-panel-loan",
    target_os = "linux",
    target_pointer_width = "64",
    target_has_atomic = "64"
))]
#[test]
fn sheet_unlock_without_a_fresh_picture_cannot_activate_the_retained_target() {
    // As in the ordinary bar control above, supply retained pixels and a real
    // Presented receipt. Only the sheet needs a new picture after unlocking.
    let mut h = Harness::new();
    let (key, mut peer, _lease) = h.connect(0);
    h.candidate(key, &mut peer, 1);
    h.backend.simulate_submit(output().id);
    h.complete(key, &mut peer, 1);
    let wake = sophia_wake::Wake::new().unwrap();
    h.owner
        .with_service(key, |service, _| {
            let ShellComponentService::Bar(bar) = service else {
                panic!("bar")
            };
            bar.content
                .supply_sheet_for_cover(key.grant, output(), wake.notifier());
        })
        .unwrap();
    h.owner.cover_panel_sheets(true, Instant::now());
    h.owner.revoke_pending_actions().unwrap();
    h.backend.queue_lock(Some(lock_cover()));
    h.backend.simulate_submit(output().id);
    h.backend.simulate_completion(output().id);
    h.backend.queue_lock(None);
    h.owner.cover_panel_sheets(false, Instant::now());
    h.backend.simulate_submit(output().id);
    h.backend.simulate_completion(output().id);
    let Some(target) = h.backend.runtime().input_projections()[0]
        .content
        .iter()
        .flat_map(|binding| &binding.targets)
        .next()
        .cloned()
    else {
        return;
    };
    assert_eq!(target.grant, key.grant);
    assert_eq!(target.candidate_generation, 1);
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

#[cfg(all(
    feature = "experimental-panel-loan",
    target_os = "linux",
    target_pointer_width = "64",
    target_has_atomic = "64"
))]
#[test]
fn cover_retires_a_prepared_sheet_once_even_if_its_flip_arrives_later() {
    let mut h = Harness::new();
    let (key, mut peer, _lease) = h.connect(0);
    h.candidate(key, &mut peer, 1);
    h.backend.simulate_submit(output().id);
    let wake = sophia_wake::Wake::new().unwrap();
    h.owner
        .with_service(key, |service, _| {
            let ShellComponentService::Bar(bar) = service else {
                panic!("bar")
            };
            bar.content
                .supply_sheet_for_cover(key.grant, output(), wake.notifier());
        })
        .unwrap();
    h.owner.cover_panel_sheets(true, Instant::now());
    h.backend.queue_lock(Some(lock_cover()));
    h.owner
        .with_service(key, |service, t| {
            let ShellComponentService::Bar(bar) = service else {
                panic!("bar")
            };
            assert!(bar.observe_presentation(t, h.backend.runtime()).unwrap());
            let (_, ShellContentRecord::CandidateOutcome(outcome)) = wire::read(t, &mut peer)
            else {
                panic!("missing terminal")
            };
            assert_eq!(outcome.grant, key.grant);
            assert_eq!(outcome.output, OUTPUT);
            assert_eq!(outcome.candidate_generation, 1);
            assert_eq!(outcome.kind, 3);
            assert_eq!(outcome.reason, ContentReason::RendererFailed as u16);
            assert_eq!(outcome.presentation_epoch, 0);
        })
        .unwrap();
    h.backend.simulate_completion(output().id);
    h.owner
        .with_service(key, |service, t| {
            let ShellComponentService::Bar(bar) = service else {
                panic!("bar")
            };
            assert!(!bar.observe_presentation(t, h.backend.runtime()).unwrap());
        })
        .unwrap();
    assert!(h.owner.work_area_bands().is_empty());
}
