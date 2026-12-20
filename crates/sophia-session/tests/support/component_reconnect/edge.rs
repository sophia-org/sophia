//! A fourth, non-catalog peer on the right edge. Only the native flip is supplied.
use super::*;

const EDGE: usize = 3;
const MIB: u64 = 1024 * 1024;

/// The protected issuer test presents through these same Session owners.
pub(crate) struct PortalEdge {
    h: Harness,
    key: ComponentConnectionKey,
    peer: ShellConnection,
}
impl PortalEdge {
    pub(crate) fn new(role: &crate::namespace_launch::issuer::PortalProvider) -> Self {
        let mut h = Harness::inventory(4, None);
        let (key, peer, _) = present(&mut h, 0);
        h.owner.sync_portal_provider(role, h.backend.runtime());
        Self { h, key, peer }
    }

    pub(crate) fn progress(&mut self) {
        let ack = self.issue();
        self.acknowledge(ack);
        let Self { h, key, peer } = self;
        h.candidate(*key, peer, 2);
        h.backend.simulate_submit(output().id);
        h.complete(*key, peer, 2);
    }
    pub(crate) fn display(&mut self, generation: u64, target: (u64, u64, u64)) {
        let Self { h, key, peer } = self;
        h.owner
            .with_service(*key, |service, t| {
                let ShellComponentService::Edge(edge) = service else {
                    panic!("edge")
                };
                wire::queue_target(t, peer, generation, OUTPUT, 1, RESOURCE, target);
                wire::admit_queued(t, generation, OUTPUT, 1);
                let bundle = t
                    .begin_content_submission(
                        OUTPUT,
                        generation,
                        crate::shell_component_connections::content_now_msec(),
                    )
                    .unwrap();
                prepare(&mut edge.content, t, &mut h.backend, output(), bundle);
                wire::outcome(t, peer, generation, 1);
            })
            .unwrap();
        h.backend.simulate_submit(output().id);
        h.complete(*key, peer, generation);
    }

    pub(crate) fn issue(&mut self) -> ContentActionAck {
        let action = self.h.issue_published(self.key, &mut self.peer);
        assert_eq!(action.kind, 1);
        wire::consumed(&action)
    }

    pub(crate) fn acknowledge(&mut self, ack: ContentActionAck) {
        let Self { h, key, peer } = self;
        // A full desktop service turn would also launch the fixture's absent panel.
        let presented = h
            .backend
            .runtime()
            .input_projections()
            .iter()
            .flat_map(|p| p.content.iter());
        h.owner
            .with_service(*key, |service, t| {
                let ShellComponentService::Edge(edge) = service else {
                    panic!("edge")
                };
                wire::send(t, peer, ShellContentRecord::ActionAck(ack));
                assert!(edge.service_actions_from(t, presented).unwrap() > 0);
            })
            .unwrap();
    }
    pub(crate) fn acknowledge_after_expiry(&mut self, ack: ContentActionAck) {
        let event = ack.event_id;
        self.h
            .owner
            .with_service(self.key, |service, _| {
                let ShellComponentService::Edge(edge) = service else {
                    panic!("edge")
                };
                edge.content.expire_notification_action(event);
            })
            .unwrap();
        self.acknowledge(ack);
        self.h
            .owner
            .with_service(self.key, |_, t| {
                t.poll_io().unwrap();
                let (_, ShellContentRecord::Action(cancel)) = wire::read(t, &mut self.peer) else {
                    panic!("expired action must be cancelled")
                };
                assert_eq!((cancel.kind, cancel.event_id), (3, event));
            })
            .unwrap();
    }

    pub(crate) fn retire(self) {
        let Self { mut h, peer, .. } = self;
        drop(peer);
        assert!(coordination::retire(&mut h).quiescent());
    }
}

fn allocation(
    h: &mut Harness,
    key: ComponentConnectionKey,
    peer: &mut ShellConnection,
    id: u64,
    edge: u16,
    width: u32,
) -> ContentAllocationResult {
    let mut request = wire::panel_request(key.grant, OUTPUT, 32);
    request.edge = edge;
    request.allocation_request_id = id;
    request.desired_width = width;
    scale::allocate(h, key, peer, &[output()], &request)
}

fn connect(h: &mut Harness, retired: u64) -> (ComponentConnectionKey, ShellConnection) {
    let (key, mut peer) = wire::connect(&mut h.owner, EDGE);
    assert_eq!(peer.welcome().capabilities, 0x8182);
    scale::publish(h, key, &mut peer, &[output()], None);
    h.owner
        .with_service(key, |service, t| {
            assert!(matches!(service, ShellComponentService::Edge(_)));
            assert!(t.is_edge_provider());
            assert!(!t.supports_native_launcher() && !t.supports_persistent_catalog());
            let limits = t.content_limits().unwrap();
            assert_eq!(
                (
                    limits.max_resource_bytes,
                    limits.max_staging_bytes,
                    limits.max_resident_bytes,
                    limits.max_retiring_bytes
                ),
                (MIB, MIB, 2 * MIB, 2 * MIB - retired)
            );
            assert_eq!(
                (limits.max_popouts_per_output, limits.max_margin_logical),
                (0, 0)
            );
        })
        .unwrap();
    (key, peer)
}

#[test]
fn four_independent_grants_place_the_provider_only_on_its_reserved_edge() {
    let mut h = Harness::inventory(4, None);
    let others: Vec<_> = (0..3)
        .map(|slot| wire::connect(&mut h.owner, slot))
        .collect();
    let (key, mut peer) = connect(&mut h, 0);
    assert_ne!(allocation(&mut h, key, &mut peer, 1, 1, 4).status, 1);
    assert_ne!(allocation(&mut h, key, &mut peer, 2, 2, 9).status, 1);
    let allowed = allocation(&mut h, key, &mut peer, 3, 2, 4);
    assert_eq!((allowed.status, allowed.allowed_reservation_extent), (1, 4));
    let pixels = wire::upload(&mut wire::Component(&mut h.owner, key), &mut peer);
    for (neighbor, _) in &others {
        h.owner
            .with_service(*neighbor, |_, t| {
                let limits = t.content_limits().unwrap();
                assert_eq!(
                    (
                        limits.max_resource_bytes,
                        limits.max_staging_bytes,
                        limits.max_resident_bytes,
                        limits.max_retiring_bytes
                    ),
                    (3 * MIB, 3 * MIB, 8 * MIB, 5 * MIB)
                );
                assert!(t.lease_content_resource(key.grant, RESOURCE).is_err());
            })
            .unwrap();
    }
    h.candidate(key, &mut peer, 1);
    assert!(h.owner.work_area_bands().is_empty());
    h.backend.simulate_submit(output().id);
    h.complete(key, &mut peer, 1);
    assert_eq!(h.owner.work_area_bands().len(), 1);
    let action = h.issue_published(key, &mut peer);
    assert_eq!(action.kind, 1);
    drop((pixels, peer, others));
    assert!(coordination::retire(&mut h).quiescent());
}

fn present(
    h: &mut Harness,
    retired: u64,
) -> (
    ComponentConnectionKey,
    ShellConnection,
    sophia_engine::PresentedContentTarget,
) {
    let (key, mut peer) = connect(h, retired);
    assert_eq!(allocation(h, key, &mut peer, 1, 2, 4).status, 1);
    wire::upload(&mut wire::Component(&mut h.owner, key), &mut peer);
    h.candidate(key, &mut peer, 1);
    h.backend.simulate_submit(output().id);
    h.complete(key, &mut peer, 1);
    let target = h.backend.runtime().input_projections()[0]
        .content
        .iter()
        .find(|b| b.grant == key.grant)
        .unwrap()
        .targets[0]
        .clone();
    (key, peer, target)
}

fn issue(h: &mut Harness, target: &sophia_engine::PresentedContentTarget) -> Option<u64> {
    component_service::issue_component_activation(
        &mut h.owner,
        target.clone(),
        h.backend.runtime(),
        &mut h.catalog,
    )
    .unwrap()
}

#[test]
fn edge_actions_release_their_own_credit_without_an_indicator_effect() {
    let mut h = Harness::inventory(4, None);
    let (bar, mut panel, pixels) = h.connect(0);
    h.candidate(bar, &mut panel, 1);
    h.backend.simulate_submit(output().id);
    h.complete(bar, &mut panel, 1);
    let (key, mut peer, target) = present(&mut h, 0);
    let projections = &h.backend.runtime().input_projections()[0].content;
    assert_eq!(
        projections.iter().map(|p| p.grant).collect::<Vec<_>>(),
        [bar.grant, key.grant]
    );
    let count = h
        .owner
        .with_service(key, |_, t| t.content_limits().unwrap().max_pending_actions)
        .unwrap();
    let first = h.issue_published(key, &mut peer);
    for _ in 1..count {
        h.issue_published(key, &mut peer);
    }
    assert_eq!(issue(&mut h, &target), None);
    assert_eq!(h.issue_published(bar, &mut panel).grant, bar.grant);
    let send_ack = |h: &mut Harness, peer: &mut ShellConnection, ack| {
        h.owner
            .with_service(key, |_, t| {
                wire::send(t, peer, ShellContentRecord::ActionAck(ack))
            })
            .unwrap();
        h.service();
    };
    let mut foreign = wire::consumed(&first);
    foreign.target_id += 1;
    send_ack(&mut h, &mut peer, foreign);
    assert_eq!(issue(&mut h, &target), None);
    send_ack(&mut h, &mut peer, wire::consumed(&first));
    assert!(
        issue(&mut h, &target).is_some(),
        "a consumed edge action is terminal"
    );
    assert_eq!(issue(&mut h, &target), None);
    drop((pixels, peer, panel));
    assert!(coordination::retire(&mut h).quiescent());
}

#[test]
fn replacing_a_stalled_edge_preserves_launcher_focus_and_panel_progress() {
    let mut h = Harness::inventory(4, None);
    let (bar, mut panel, pixels) = h.connect(0);
    let (dock, dock_peer) = wire::connect(&mut h.owner, 2);
    h.candidate(bar, &mut panel, 1);
    h.backend.simulate_submit(output().id);
    h.complete(bar, &mut panel, 1);
    let (old, mut peer, target) = present(&mut h, 0);
    let held = h
        .owner
        .with_service(old, |_, t| {
            t.lease_content_resource(old.grant, RESOURCE).unwrap()
        })
        .unwrap();
    // Leave an action unanswered while the launcher acquires focus.
    h.issue_published(old, &mut peer);
    let (menu, launcher, focus) = coordination::present_launcher(&mut h, &[output()]);
    drop(peer);
    h.service_until_revoked(old);
    assert_eq!(issue(&mut h, &target), None);
    h.candidate(bar, &mut panel, 2);
    h.backend.simulate_submit(output().id);
    h.complete(bar, &mut panel, 2);
    let (new, replacement, _) = present(&mut h, 4);
    assert_ne!(new.grant, old.grant);
    assert_eq!(issue(&mut h, &target), None);
    assert_eq!(
        h.owner.phase(dock).unwrap(),
        ComponentConnectionPhase::Connected
    );
    h.owner
        .with_service(menu, |_, t| {
            assert_eq!(t.native_launcher_focus(), Some(focus));
        })
        .unwrap();
    drop((pixels, panel, dock_peer, launcher, replacement));
    assert_eq!(coordination::retire(&mut h).memory.backing, 4);
    drop(held);
    assert!(h.owner.collect().quiescent());
}

#[test]
fn edge_replacement_has_no_use_for_a_predecessors_target() {
    let mut h = Harness::inventory(4, None);
    let provider = crate::namespace_launch::issuer::PortalProvider::policy("inspect".into());
    h.owner.sync_portal_provider(&provider, h.backend.runtime());
    assert!(provider.current_edge().is_none());
    let (old, peer, target) = present(&mut h, 0);
    h.owner.sync_portal_provider(&provider, h.backend.runtime());
    let old_grant = provider.current_edge().unwrap();
    drop(peer);
    h.service_until_revoked(old);
    h.owner.sync_portal_provider(&provider, h.backend.runtime());
    assert!(provider.current_edge().is_none());
    assert_eq!(issue(&mut h, &target), None);
    let (new, mut peer, replacement) = present(&mut h, 4);
    h.owner.sync_portal_provider(&provider, h.backend.runtime());
    assert!(provider.current_edge().is_some());
    assert!(old_grant.upgrade().is_none());
    assert_ne!(new.grant, old.grant);
    assert_eq!(target.target_id, replacement.target_id);
    assert_eq!(issue(&mut h, &target), None);
    assert_eq!(h.issue_published(new, &mut peer).grant, new.grant);
    drop(peer);
    assert!(coordination::retire(&mut h).quiescent());
}

#[test]
fn a_lost_output_invalidates_only_its_own_edge_allocation() {
    let mut h = Harness::inventory(4, None);
    let heads = panel_heads();
    h.backend = SessionContentFixture::new(&heads).unwrap();
    let (key, mut peer) = wire::connect(&mut h.owner, EDGE);
    let facts = scale::publish(&mut h, key, &mut peer, &heads, None);
    let [first, second] = std::array::from_fn(|i| {
        let mut request = wire::panel_request(key.grant, facts.outputs[i].output, 32);
        request.edge = 2;
        request.desired_width = 4;
        let reply = scale::allocate(&mut h, key, &mut peer, &heads, &request);
        assert_eq!(reply.status, 1);
        reply
    });
    let surviving = scale::publish(
        &mut h,
        key,
        &mut peer,
        &heads[1..],
        Some((&first, ContentReason::OutputLost)),
    );
    assert_eq!(surviving.outputs, facts.outputs[1..]);
    h.owner
        .with_service(key, |_, t| {
            let allocations = t.content_allocation_snapshots();
            assert_eq!(allocations.len(), 1);
            assert_eq!(allocations[0].allocation, second.allocation);
        })
        .unwrap();
    drop(peer);
    assert!(coordination::retire(&mut h).quiescent());
}
