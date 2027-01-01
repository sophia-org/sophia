use super::*;
use output_loss_policy::occupied_outputs;
use sophia_protocol::{
    OutputId, PolicyOutputProjection, PolicyProjectionOutcome, PolicyProjectionProposal,
    PolicySurfacePlacement, PolicyTransform,
};

/// A question about moved outputs, and a second notice before its answer is
/// looked at. The owner loop has no device-free driver: this repeats its two
/// decisions about a publication, on the real WM owner and topology owner.
struct AskedTwice {
    fixture: ReloadFixture,
    layout: PersistentLiveLayout,
    outputs: [sophia_engine::HeadlessOutput; 2],
    bounds: Vec<(OutputId, Rect)>,
    owner: LiveOutputTopologyOwner,
    commands: std::sync::mpsc::Receiver<policy_transport_worker::PolicyTransportCommand>,
    events: std::sync::mpsc::SyncSender<policy_transport_worker::PolicyTransportEvent>,
    baseline: u64,
}

impl AskedTwice {
    /// The first topology is published and its question is with the WM.
    fn new() -> Self {
        let (mut fixture, layout, outputs) = occupied_outputs();
        let (worker, commands, events) =
            policy_transport_worker::worker_capture::capturing_worker();
        fixture.wm.public.as_mut().unwrap().worker = Some(worker);
        let heads = outputs.iter().map(|output| (output.id, 1)).collect();
        let mut asked = Self {
            owner: LiveOutputTopologyOwner::new_at_generation(outputs.to_vec(), heads, 1).unwrap(),
            bounds: wm_output_bounds(&outputs),
            fixture,
            layout,
            outputs,
            commands,
            events,
            baseline: 0,
        };
        asked.owner.begin_rescan(1).unwrap();
        asked.bounds[1].1.y += 20;
        assert!(asked.publish());
        asked
    }

    /// As `topology_phase.rs` does; returns whether the WM was asked.
    fn publish(&mut self) -> bool {
        let heads = self.outputs.iter().map(|output| (output.id, 1)).collect();
        self.owner
            .observe_resolved_rebuild(self.outputs.to_vec(), heads, true)
            .unwrap();
        let wm = &mut self.fixture.wm;
        let admission = wm
            .update_output_work_areas_at(&self.layout, &self.outputs, &self.bounds, self.outputs[0])
            .unwrap();
        let policy_required = admission != LiveWmRequestAdmission::Duplicate
            || wm.has_current_relayout_request(&self.layout);
        self.baseline = LiveOutputTopologyOwner::policy_answer_baseline(
            policy_required,
            self.baseline,
            wm.topology_policy_commit_serial(),
        );
        self.owner.mark_published(0, policy_required).unwrap();
        policy_required
    }

    /// The WM answers the oldest question and Session commits its layout.
    fn answer(&mut self) {
        let wm = &mut self.fixture.wm;
        let left = self.outputs[0];
        let before = wm.topology_policy_commit_serial();
        assert!(
            wm.poll_request(&mut self.layout, left, true)
                .unwrap()
                .is_none()
        );
        let policy_transport_worker::PolicyTransportCommand::Cycle { request, scene, .. } =
            self.commands.try_recv().expect("the question goes out")
        else {
            panic!("expected a policy cycle");
        };
        let reply = PolicyProjectionProposal {
            indicator_steps: vec![],
            transaction: TransactionId::from_raw(71),
            connection_epoch: request.connection_epoch,
            request_id: request.request_id,
            base_generation: request.scene_generation,
            active_output: scene.active_output,
            outputs: scene
                .outputs
                .iter()
                .map(|output| PolicyOutputProjection {
                    output: output.output,
                    placements: scene
                        .surfaces
                        .iter()
                        .filter(|s| s.current_output == Some(output.output))
                        .map(|s| PolicySurfacePlacement {
                            surface: s.surface,
                            surface_generation: s.generation,
                            geometry: Rect {
                                x: output.bounds.x,
                                y: output.bounds.y,
                                ..s.geometry
                            },
                            requested_size: None,
                            crop: None,
                            transform: PolicyTransform::Identity,
                            presentation: s.current_state,
                        })
                        .collect(),
                    focus: None,
                })
                .collect(),
            presentation: None,
            launch_contexts: vec![],
            output_launch_contexts: vec![],
            translation_groups: vec![],
            tab_groups: vec![],
            indicators: vec![],
            output_statuses: vec![],
        };
        self.events
            .send(policy_transport_worker::PolicyTransportEvent::Projection(
                Box::new(reply),
            ))
            .unwrap();
        let proposal = wm
            .poll_request(&mut self.layout, left, true)
            .unwrap()
            .expect("the answer stages");
        let result = self.layout.commit_proposal(proposal);
        wm.apply_commit_result(result, None, left.id).unwrap();
        assert_eq!(wm.topology_policy_commit_serial(), before + 1);
        // The transport takes the receipt and is ready for the next question.
        assert!(matches!(
            self.commands.try_recv(),
            Ok(
                policy_transport_worker::PolicyTransportCommand::ProjectionOutcome {
                    outcome: PolicyProjectionOutcome::Committed,
                    ..
                }
            )
        ));
        self.events
            .send(policy_transport_worker::PolicyTransportEvent::ReadyForCycle { capabilities: 0 })
            .unwrap();
    }

    /// How the wait stands right after the publication, just before its time
    /// is over, and then.
    fn wait(&self) -> [Option<LivePolicyWaitEnd>; 3] {
        let start = Instant::now();
        let end = start + OUTPUT_TOPOLOGY_POLICY_TIMEOUT;
        let mut deadline = None;
        [start, end - Duration::from_millis(1), end].map(|now| {
            self.owner.policy_wait_end(
                self.fixture.wm.topology_policy_commit_serial(),
                self.baseline,
                true,
                &mut deadline,
                now,
            )
        })
    }
}

const SILENT: [Option<LivePolicyWaitEnd>; 3] = [None, None, Some(LivePolicyWaitEnd::Silent)];

/// Seen in a guest (t297): the answer came while the second notice held the
/// outputs, the same outputs were published again, and Session then waited ten
/// seconds for an answer to a question it had not asked.
#[test]
fn an_answer_during_a_second_notice_settles_the_same_outputs() {
    let mut asked = AskedTwice::new();
    asked.owner.begin_rescan(2).unwrap();
    asked.answer();
    assert!(!asked.publish(), "the same outputs ask nothing new");
    assert_eq!(asked.owner.phase, LiveOutputTopologyPhase::Published);
    assert_eq!(asked.wait(), [Some(LivePolicyWaitEnd::Answered); 3]);
}

/// The same two notices without an answer: the full time still passes.
#[test]
fn a_silent_wm_is_waited_for_through_a_second_notice() {
    let mut asked = AskedTwice::new();
    let wm = &mut asked.fixture.wm;
    assert!(
        wm.poll_request(&mut asked.layout, asked.outputs[0], true)
            .unwrap()
            .is_none()
    );
    asked.owner.begin_rescan(2).unwrap();
    assert!(asked.publish(), "the first question is still with the WM");
    assert_eq!(asked.wait(), SILENT);
}

/// An answer for the outputs before is none for those that changed since.
#[test]
fn an_answer_for_the_outputs_before_does_not_settle_changed_ones() {
    let mut asked = AskedTwice::new();
    asked.owner.begin_rescan(2).unwrap();
    asked.answer();
    asked.bounds[1].1.y += 20;
    assert!(asked.publish(), "changed outputs ask again");
    assert_eq!(asked.wait(), SILENT);
    asked.answer();
    assert_eq!(asked.wait(), [Some(LivePolicyWaitEnd::Answered); 3]);
}

/// The phase must take its baseline from the rule tested above.
#[test]
fn the_topology_phase_moves_its_baseline_only_by_the_rule() {
    let phase = include_str!("../../src/live_session/owner_loop/topology_phase.rs");
    assert_eq!(
        phase
            .matches("output_topology_policy_commit_baseline =")
            .count(),
        1
    );
    assert_eq!(
        phase
            .matches("LiveOutputTopologyOwner::policy_answer_baseline(")
            .count(),
        1
    );
}
