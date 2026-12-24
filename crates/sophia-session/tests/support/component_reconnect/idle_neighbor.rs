//! t107: one busy output beside an idle one, through demand, permit,
//! submission, completion and release. The page flip is simulated.
use super::*;

const RIGHT: ContentOutputId = ContentOutputId {
    id: 2,
    generation: 1,
};

struct Panel {
    h: Harness,
    key: ComponentConnectionKey,
    peer: ShellConnection,
    heads: [HeadlessOutput; 2],
    outputs: [ContentOutputId; 2],
    facts: u64,
}

impl Panel {
    fn new() -> Self {
        let mut h = Harness::new();
        let heads = panel_heads();
        h.backend = SessionContentFixture::new(&heads).unwrap();
        let (key, mut peer) = wire::connect(&mut h.owner, 0);
        let facts = scale::publish(&mut h, key, &mut peer, &heads, None);
        let outputs = [facts.outputs[0].output, facts.outputs[1].output];
        assert_eq!(outputs, [OUTPUT, RIGHT]);
        for output in outputs {
            let request = wire::panel_request(key.grant, output, 1);
            let granted = scale::allocate(&mut h, key, &mut peer, &heads, &request);
            assert_eq!(granted.status, 1);
        }
        Self {
            h,
            key,
            peer,
            heads,
            outputs,
            facts: facts.facts_generation,
        }
    }

    fn service(&mut self) {
        self.h.service_on(&self.heads);
    }

    /// Demand a frame, answer its permit and hand it to the backend.
    fn submit(&mut self, output: ContentOutputId, generation: u64) {
        use super::super::super::content::reconnect_fixture::prepare_on;
        let resource = ContentResourceId {
            id: generation,
            ..RESOURCE
        };
        wire::upload_sealed(
            &mut wire::Component(&mut self.h.owner, self.key),
            &mut self.peer,
            output,
            resource,
            self.facts,
            (1, 1),
            &[1, 2, 3, 255],
        );
        self.h
            .owner
            .with_service(self.key, |_, t| {
                wire::send(
                    t,
                    &mut self.peer,
                    ShellContentRecord::FrameDemand(ContentFrameDemand {
                        grant: self.key.grant,
                        output,
                        allocation: ContentAllocationId::default(),
                        demand_id: generation,
                        reason: 1,
                    }),
                );
            })
            .unwrap();
        self.service();
        self.h
            .owner
            .with_service(self.key, |service, t| {
                let ShellComponentService::Bar(bar) = service else {
                    panic!("panel")
                };
                let (_, ShellContentRecord::FramePermit(permit)) = wire::read(t, &mut self.peer)
                else {
                    panic!("expected the demanded permit")
                };
                assert_eq!(
                    (
                        permit.output,
                        permit.demand_id,
                        permit.permit_id,
                        permit.state
                    ),
                    (output, generation, generation, 1),
                    "only the output that asked gets a permit"
                );
                wire::send_target(
                    t,
                    &mut self.peer,
                    generation,
                    output,
                    self.facts,
                    resource,
                    (1, 1, 1),
                );
                wire::admit_queued(t, generation, output, self.facts);
                let bundle = t
                    .begin_content_submission(
                        output,
                        generation,
                        crate::shell_component_connections::content_now_msec(),
                    )
                    .unwrap();
                prepare_on(
                    &mut bar.content,
                    t,
                    &mut self.h.backend,
                    &self.heads,
                    bundle,
                );
                wire::outcome(t, &mut self.peer, generation, 1);
            })
            .unwrap();
    }

    fn flip(&mut self, output: ContentOutputId, generation: u64) {
        self.h
            .backend
            .simulate_completion(OutputId::from_raw(output.id));
        self.service();
        self.h
            .owner
            .with_service(self.key, |_, t| {
                wire::outcome(t, &mut self.peer, generation, 2)
            })
            .unwrap();
    }

    /// Return the image a newer frame replaced and wait for its release.
    fn release(&mut self, id: u64) {
        let resource = ContentResourceId { id, ..RESOURCE };
        self.h
            .owner
            .with_service(self.key, |_, t| {
                wire::send(
                    t,
                    &mut self.peer,
                    ShellContentRecord::ResourceRetire(ContentResourceRetire {
                        grant: self.key.grant,
                        resource,
                    }),
                );
            })
            .unwrap();
        self.service();
        self.h
            .owner
            .with_service(self.key, |_, t| {
                let (_, ShellContentRecord::ResourceReleased(released)) =
                    wire::read(t, &mut self.peer)
                else {
                    panic!("expected the retired image's release")
                };
                assert_eq!(released.resource, resource);
                assert!(t.lease_content_resource(self.key.grant, resource).is_err());
            })
            .unwrap();
    }

    fn shown(&self, output: ContentOutputId) -> sophia_engine::PresentedContentBinding {
        let projections = self.h.backend.runtime().input_projections();
        let head = projections
            .iter()
            .find(|p| p.output.raw() == output.id)
            .unwrap();
        assert_eq!(head.content.len(), 1);
        head.content[0].clone()
    }

    fn allocation(&mut self, output: ContentOutputId) -> ContentAllocationSnapshot {
        self.h
            .owner
            .with_service(self.key, |_, t| {
                t.content_allocation_snapshots()
                    .iter()
                    .find(|a| a.output == output)
                    .unwrap()
                    .clone()
            })
            .unwrap()
    }

    fn holds(&mut self, id: u64) -> bool {
        self.h
            .owner
            .with_service(self.key, |_, t| {
                t.lease_content_resource(self.key.grant, ContentResourceId { id, ..RESOURCE })
                    .is_ok()
            })
            .unwrap()
    }

    /// Every record a frame causes has been read, so another one is a surplus.
    fn nothing_unread(&mut self) {
        for _ in 0..4 {
            self.service();
            assert_eq!(self.peer.poll_content().unwrap(), None);
        }
    }
}

#[test]
fn a_busy_output_leaves_its_idle_neighbor_untouched() {
    let mut p = Panel::new();
    let [left, right] = p.outputs;
    let head = |output: ContentOutputId| OutputId::from_raw(output.id);
    p.submit(right, 1);
    p.h.backend.simulate_submit(head(right));
    p.flip(right, 1);
    let (shown, allocation) = (p.shown(right), p.allocation(right));

    for generation in 2..10 {
        p.submit(left, generation);
        assert!(
            !p.h.backend.queued(head(right)),
            "an idle output was submitted again"
        );
        p.h.backend.simulate_submit(head(left));
        p.flip(left, generation);
        if generation > 2 {
            p.release(generation - 1);
        }
        p.nothing_unread();
        assert_eq!(p.shown(left).candidate_generation, generation);
        assert_eq!(p.shown(right), shown);
        assert_eq!(p.allocation(right), allocation);
        assert!(p.holds(1), "the idle output's image was released");
        // The displayed image of each output, and nothing left over.
        let held = p.h.owner.accounting();
        assert_eq!(
            (held.resources, held.candidates, held.permits, held.demands),
            (2, 0, 0, 0)
        );
    }

    // The idle output can still update while the busy one waits for its flip.
    let before = p.shown(left);
    p.submit(left, 10);
    p.h.backend.simulate_submit(head(left));
    p.submit(right, 11);
    p.h.backend.simulate_submit(head(right));
    p.flip(right, 11);
    p.release(1);
    assert_eq!(p.shown(right).candidate_generation, 11);
    assert_eq!(p.shown(left), before);
    p.flip(left, 10);
    assert_eq!(p.shown(left).candidate_generation, 10);
    assert_eq!(p.shown(right).candidate_generation, 11);
}
