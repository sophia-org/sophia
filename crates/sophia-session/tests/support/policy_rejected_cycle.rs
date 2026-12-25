//! A refused projection costs the policy that change, not its connection.
//! Real Session owner, worker, reactor and Engine reducer. The peer is scripted
//! over the wire and the layout commit is supplied; nothing is presented.
use super::*;
use crate::live_session::policy_transport_worker::ninep::receipt_credit_peer::{self, ReceiptPeer};
use sophia_protocol::{
    PolicyActionRegistration, PolicyOutputProjection, PolicyProjectionIndicator,
    PolicyProjectionOutcome, PolicyProjectionProposal, PolicyProjectionRequest, PolicyRequestCause,
};
use std::time::{Duration, Instant};

const ACTION: WmActionId = WmActionId::from_raw(77);

struct Desk {
    fixture: ReloadFixture,
    layout: PersistentLiveLayout,
    output: sophia_engine::HeadlessOutput,
    peer: ReceiptPeer,
}

impl Desk {
    fn public(&self) -> &LivePublicPolicyState {
        self.fixture.wm.public.as_ref().unwrap()
    }

    /// Always permits a new cycle, so an automatic replacement would show.
    fn poll(&mut self) -> Option<LiveWmProposal> {
        self.fixture
            .wm
            .poll_request(&mut self.layout, self.output, true)
            .unwrap()
    }

    fn poll_until(&mut self, what: &str, done: impl Fn(&LivePublicPolicyState) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(2);
        while !done(self.public()) {
            assert!(Instant::now() < deadline, "{what}");
            assert!(self.poll().is_none(), "{what}");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn begin(
        &mut self,
        source: LiveWmProposalSource,
        cause: PolicyRequestCause,
    ) -> PolicyProjectionRequest {
        let affected_outputs = vec![self.output.id];
        let public = self.fixture.wm.public.as_mut().unwrap();
        public.queue.push_back(LivePublicPolicyCause {
            source,
            cause,
            affected_outputs,
        });
        assert!(self.poll().is_none());
        let request = self.peer.next_cycle();
        assert_eq!(request.cause, cause);
        assert_eq!(self.public().in_flight_request.as_ref(), Some(&request));
        request
    }

    fn proposal(
        &self,
        request: &PolicyProjectionRequest,
        transaction: u64,
        indicators: u32,
        label: &str,
    ) -> PolicyProjectionProposal {
        PolicyProjectionProposal {
            presentation: None,
            transaction: TransactionId::from_raw(transaction),
            connection_epoch: request.connection_epoch,
            request_id: request.request_id,
            base_generation: request.scene_generation,
            active_output: self.output.id,
            outputs: vec![PolicyOutputProjection {
                output: self.output.id,
                placements: vec![],
                focus: None,
            }],
            launch_contexts: vec![],
            output_launch_contexts: vec![],
            translation_groups: vec![],
            tab_groups: vec![],
            indicators: (0..indicators)
                .map(|slot| PolicyProjectionIndicator {
                    output: self.output.id,
                    slot,
                    indicator: u64::from(slot) + 1,
                    action: None,
                    state_bits: 0,
                    label: label.into(),
                })
                .collect(),
            output_statuses: vec![],
        }
    }

    /// Settles a submitted projection as committed on both sides.
    fn commit(&mut self, submitted: &PolicyProjectionProposal) {
        let deadline = Instant::now() + Duration::from_secs(2);
        let staged = loop {
            if let Some(staged) = self.poll() {
                break staged;
            }
            assert!(Instant::now() < deadline, "the projection stages");
            std::thread::sleep(Duration::from_millis(1));
        };
        let result = self.layout.commit_proposal(staged);
        self.fixture
            .wm
            .apply_commit_result(result, None, self.output.id)
            .unwrap();
        self.assert_outcome(submitted, PolicyProjectionOutcome::Committed);
        self.poll_until("ready after a commit", |public| public.transport_ready);
    }

    fn assert_outcome(
        &mut self,
        submitted: &PolicyProjectionProposal,
        expected: PolicyProjectionOutcome,
    ) {
        let outcome = self.peer.projection_outcome();
        assert_eq!(outcome.transaction, submitted.transaction);
        assert_eq!(outcome.request_id, submitted.request_id);
        assert_eq!(outcome.outcome, expected);
        assert!(!outcome.expect_session_operation);
    }
}

#[test]
fn an_engine_refusal_drops_one_change_and_the_connection_serves_the_next_cause() {
    let mut fixture = ReloadFixture::new();
    let public = fixture.wm.public.as_mut().unwrap();
    let epoch = public.connection_epoch;
    let (worker, peer) = receipt_credit_peer::configured(epoch);
    public.worker = Some(worker);
    public.actions.push(PolicyActionRegistration {
        action: ACTION,
        name: "opaque-action".into(),
        session_operation_slot: None,
    });
    let mut desk = Desk {
        fixture,
        layout: PersistentLiveLayout::default(),
        output: sophia_engine::HeadlessOutput::deterministic(),
        peer,
    };

    let first = desk.begin(
        LiveWmProposalSource::Relayout,
        PolicyRequestCause::SceneChanged,
    );
    let good = desk.proposal(&first, 20, 1, "a");
    desk.peer.submit_projection(3, &good);
    desk.commit(&good);
    let publication = desk.public().reducer.indicator_publication();
    let committed = desk.public().reducer.committed();
    let serial = desk.public().reducer.commit_serial();
    assert_eq!(publication.indicators, good.indicators);

    // Well formed on the wire: only Engine knows the per-output limit.
    let second = desk.begin(
        LiveWmProposalSource::Action(ACTION),
        PolicyRequestCause::Action {
            activation_serial: 19,
            action: ACTION,
        },
    );
    let excess = desk.proposal(
        &second,
        21,
        sophia_protocol::POLICY_MAX_INDICATORS_PER_OUTPUT as u32 + 1,
        "b",
    );
    desk.peer.submit_projection(4, &excess);
    desk.poll_until("the refusal settles", |public| {
        public.in_flight_request.is_none()
    });
    desk.assert_outcome(&excess, PolicyProjectionOutcome::RejectedInvalid);
    assert_eq!(desk.public().reducer.indicator_publication(), publication);
    assert_eq!(desk.public().reducer.committed(), committed);
    assert_eq!(desk.public().reducer.commit_serial(), serial);

    // Ready again on the same connection, with nothing replayed or queued.
    desk.poll_until("ready after a refusal", |public| public.transport_ready);
    assert!(desk.poll().is_none());
    assert_eq!(desk.fixture.wm.requests, 2, "no replacement cycle");
    let public = desk.public();
    assert!(public.in_flight_request.is_none());
    assert!(public.queue.is_empty());
    assert!(public.pending_dirty_outputs.is_empty());

    let third = desk.begin(
        LiveWmProposalSource::Relayout,
        PolicyRequestCause::SceneChanged,
    );
    assert!(third.request_id > second.request_id);
    let replacement = desk.proposal(&third, 22, 2, "c");

    // A malformed record is refused at submit. Session sees no proposal, sends
    // no outcome, and the same cycle still takes the corrected record.
    desk.peer.submit_malformed_projection(5, &replacement);
    assert!(desk.poll().is_none());
    assert_eq!(desk.public().in_flight_request.as_ref(), Some(&third));
    desk.peer.submit_projection(5, &replacement);
    desk.commit(&replacement);

    let public = desk.public();
    assert_eq!(
        public.reducer.indicator_publication().indicators,
        replacement.indicators
    );
    assert_eq!(public.reducer.commit_serial(), serial + 1);
    assert_eq!(public.connection_epoch, epoch);
    assert!(!public.transport_unavailable);
    let wm = &desk.fixture.wm;
    assert_eq!(wm.requests, 3);
    assert_eq!(wm.restarts, 0);
    assert!(!wm.force_transport_restart);
}
