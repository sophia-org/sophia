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
            indicator_steps: vec![],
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

const SURFACE: SurfaceId = SurfaceId::new(91, 4);

/// One policy-managed window and a cycle for it. The peer has answered with a
/// single placement of `size`; Session has not read the answer yet. `minimum`
/// is the client's own declaration, before Engine adds the frame.
fn answered_with_placement(minimum: Option<Size>, size: Size) -> (Desk, PolicyProjectionProposal) {
    let mut fixture = ReloadFixture::new();
    assert!(fixture.wm.candidate_chrome_style().clearance() > 0);
    let public = fixture.wm.public.as_mut().unwrap();
    let (worker, peer) = receipt_credit_peer::configured(public.connection_epoch);
    public.worker = Some(worker);
    let output = sophia_engine::HeadlessOutput::deterministic();
    let bounds = public.work_areas[&output.id];

    let mut batch = crate::live_session::wm_update_coordinator_batch(TransactionId::from_raw(1));
    let client = sophia_protocol::AuthorityClientId::from_raw(1);
    batch.client = Some(client);
    batch
        .surface_routes
        .push(sophia_protocol::AuthoritySurfaceRouteObservation {
            surface: SURFACE,
            client,
            admission: batch.admission,
        });
    batch
        .presentation_intents
        .push(sophia_protocol::SurfacePresentationIntent {
            surface: SURFACE,
            kind: sophia_protocol::SurfacePresentationIntentKind::Request,
            role: sophia_protocol::SurfacePresentationRole::PolicyManaged,
            surface_kind: sophia_protocol::LayoutNodeKind::Toplevel,
            placement_preference: sophia_protocol::SurfacePlacementPreference::Default,
            presentation_owner: None,
            stack_rank: 1,
            geometry: bounds,
            constraints: sophia_protocol::SurfaceConstraints {
                min_size: minimum,
                max_size: None,
            },
            generation: 1,
        });
    let mut layout = PersistentLiveLayout::default();
    layout.observe_authority_batch(&batch);

    let mut desk = Desk {
        fixture,
        layout,
        output,
        peer,
    };
    let request = desk.begin(
        LiveWmProposalSource::Relayout,
        PolicyRequestCause::SceneChanged,
    );
    let surface_generation = desk
        .public()
        .reducer
        .scene()
        .surfaces
        .iter()
        .find(|surface| surface.surface == SURFACE)
        .expect("the window is in the cycle's snapshot")
        .generation;
    let mut proposal = desk.proposal(&request, 20, 0, "");
    proposal.outputs[0]
        .placements
        .push(sophia_protocol::PolicySurfacePlacement {
            surface: SURFACE,
            surface_generation,
            geometry: Rect {
                width: size.width,
                height: size.height,
                ..bounds
            },
            requested_size: None,
            crop: None,
            transform: sophia_protocol::PolicyTransform::Identity,
            presentation: sophia_protocol::PolicyPresentationState::default(),
        });
    desk.peer.submit_projection(3, &proposal);
    (desk, proposal)
}

#[test]
fn a_usable_placement_stages() {
    let (mut desk, _) = answered_with_placement(
        None,
        Size {
            width: 200,
            height: 200,
        },
    );
    let deadline = Instant::now() + Duration::from_secs(2);
    while desk.poll().is_none() {
        assert!(Instant::now() < deadline, "the placement stages");
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn a_placement_smaller_than_its_frame_is_refused_without_an_owner_error() {
    let (mut desk, proposal) = answered_with_placement(
        None,
        Size {
            width: 1,
            height: 1,
        },
    );
    let serial = desk.public().reducer.commit_serial();
    let deadline = Instant::now() + Duration::from_secs(2);
    while desk.public().in_flight_request.is_some() {
        assert!(Instant::now() < deadline, "the refusal settles");
        // The owner loop returns this error, which ends the desktop session.
        match desk
            .fixture
            .wm
            .poll_request(&mut desk.layout, desk.output, true)
        {
            Ok(staged) => assert!(staged.is_none(), "a frameless placement staged"),
            Err(error) => panic!(
                "a WM proposal became an owner error: {error}; WM state kept: {}",
                desk.fixture.wm.public.is_some()
            ),
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    desk.assert_outcome(&proposal, PolicyProjectionOutcome::RejectedInvalid);
    assert_eq!(desk.public().reducer.commit_serial(), serial);
    desk.poll_until("ready after a refusal", |public| public.transport_ready);
    assert!(desk.poll().is_none());
    assert_eq!(desk.fixture.wm.requests, 1, "no replacement cycle");
    desk.begin(
        LiveWmProposalSource::Relayout,
        PolicyRequestCause::SceneChanged,
    );
    assert_eq!(desk.fixture.wm.restarts, 0);
}

/// The WM answers with exactly the minimum its snapshot carries, at the work
/// area's origin. The window must stage there, at the size the client declared.
fn assert_stages_at_its_minimum(minimum: Size, overhangs: bool) {
    let clearance = sophia_engine::SurfaceChromeStyle::default().clearance();
    let allocation = Size {
        width: minimum.width + 2 * clearance,
        height: minimum.height + 2 * clearance,
    };
    let (mut desk, proposal) = answered_with_placement(Some(minimum), allocation);
    let public = desk.public();
    let constraints = public
        .reducer
        .scene()
        .surfaces
        .iter()
        .find(|surface| surface.surface == SURFACE)
        .unwrap()
        .constraints;
    assert_eq!(
        constraints.min_size,
        Some(allocation),
        "what the WM was told"
    );
    assert_eq!(constraints.max_size, None);
    let area = public.work_areas[&desk.output.id];
    let placed = proposal.outputs[0].placements[0].geometry;
    assert_eq!((placed.x, placed.y), (area.x, area.y));
    assert_eq!(placed.width > area.width, overhangs);
    assert!(placed.height <= area.height);

    let deadline = Instant::now() + Duration::from_secs(2);
    let staged = loop {
        assert!(Instant::now() < deadline, "the placement stages");
        match desk
            .fixture
            .wm
            .poll_request(&mut desk.layout, desk.output, true)
        {
            Ok(Some(staged)) => break staged,
            Ok(None) => std::thread::sleep(Duration::from_millis(1)),
            Err(error) => panic!(
                "a client's minimum size became an owner error: {error}; WM state kept: {}",
                desk.fixture.wm.public.is_some()
            ),
        }
    };
    let layer = staged
        .layers
        .iter()
        .find(|layer| layer.surface == SURFACE)
        .expect("the window is staged");
    assert_eq!(
        layer.geometry,
        Rect {
            x: area.x + clearance,
            y: area.y + clearance,
            width: minimum.width,
            height: minimum.height,
        }
    );
    assert_eq!(layer.output, Some(desk.output.id));
}

#[test]
fn a_minimum_that_fits_the_work_area_stages() {
    assert_stages_at_its_minimum(
        Size {
            width: 400,
            height: 200,
        },
        false,
    );
}

#[test]
fn a_minimum_wider_than_the_work_area_overhangs_it() {
    // The deterministic output is 1280 wide.
    assert_stages_at_its_minimum(
        Size {
            width: 1600,
            height: 200,
        },
        true,
    );
}

#[test]
fn an_oversized_minimum_keeps_the_position_the_wm_chose() {
    // A column scrolled past the right edge, answered shorter than the client
    // can be. Raising the height must not pull the column back on screen.
    let (desk, mut proposal) = answered_with_placement(
        Some(Size {
            width: 400,
            height: 900,
        }),
        Size {
            width: 404,
            height: 300,
        },
    );
    let public = desk.public();
    let area = public.work_areas[&desk.output.id];
    assert!(area.height < 900);
    let offscreen = area.x + area.width + 100;
    proposal.outputs[0].placements[0].geometry.x = offscreen;
    let reconciled = reconcile_public_policy_proposal(
        &desk.layout,
        &proposal,
        &public.work_areas,
        &public.output_bounds,
        sophia_engine::SurfaceChromeStyle::default(),
    )
    .unwrap();
    assert_eq!(
        reconciled.policy.outputs[0].placements[0].geometry,
        Rect {
            x: offscreen,
            y: area.y,
            width: 404,
            height: 904,
        }
    );
}
