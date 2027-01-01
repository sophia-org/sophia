use super::*;
use ContentAllocationError as Error;
use OutputAllocationAdmission::{Pending, Refused};

fn limits() -> ContentLimits {
    ContentLimits {
        max_resource_bytes: 2 * 1024 * 1024,
        max_allocations_total: 3,
        max_allocations_per_output: 2,
        max_pending_allocation_requests: 3,
        ..ContentLimits::prototype(G)
    }
}

fn output(id: u64) -> ContentOutputId {
    ContentOutputId { id, generation: 1 }
}
fn allocation(id: u64) -> ContentAllocationId {
    ContentAllocationId { id, generation: 1 }
}
fn request(id: u64, generation: u64, screen: u64) -> OutputAllocationRequest {
    OutputAllocationRequest {
        transaction: tx(id),
        binding_generation: generation,
        request: ContentAllocationRequest {
            grant: G,
            output: output(screen),
            allocation_request_id: id,
            operation: 1,
            role: 1,
            edge: 1,
            prior: Default::default(),
            parent: Default::default(),
            parent_presentation_epoch: 0,
            anchor_parent_rect: Default::default(),
            desired_width: 200,
            desired_height: 20,
            margins: Default::default(),
        },
    }
}

fn panel(screen: u64, id: u64) -> ContentAllocationSnapshot {
    ContentAllocationSnapshot {
        native_opening: None,
        output: output(screen),
        allocation: allocation(id),
        scale_generation: 1,
        scale_numerator: 1,
        scale_denominator: 1,
        role: 1,
        edge: 1,
        margins: Default::default(),
        logical: ContentLogicalRect {
            x: 0,
            y: 0,
            width: 200,
            height: 20,
        },
        pixel: ContentPixelRect {
            x: 0,
            y: 0,
            width: 200,
            height: 20,
        },
        parent: Default::default(),
        anchor_parent_rect: Default::default(),
        allowed_reservation_extent: 20,
    }
}

struct Host {
    epochs: ContentEpochRegistry,
    table: OutputBindings,
    facts: ContentOutputFacts,
}
impl Host {
    fn new() -> Self {
        Self::with_limits(limits())
    }
    fn with_limits(limits: ContentLimits) -> Self {
        let mut epochs = ContentEpochRegistry::new(64 << 20).unwrap();
        epochs.admit_output_bars(limits).unwrap();
        let mut host = Self {
            epochs,
            table: OutputBindings::new(G).unwrap(),
            facts: ContentOutputFacts {
                grant: G,
                facts_generation: 0,
                outputs: vec![],
            },
        };
        host.publish(&[1, 2, 3]);
        host
    }
    fn publish(&mut self, ids: &[u64]) {
        self.facts.facts_generation += 1;
        self.facts.outputs = ids
            .iter()
            .map(|id| ContentOutputFactsEntry {
                output: output(*id),
                local_width: 200,
                local_height: 100,
                scale_numerator: 1,
                scale_denominator: 1,
                scale_generation: 1,
            })
            .collect();
        let s = self.epochs.allocations_mut(G).unwrap();
        self.table
            .publish(
                &self.facts,
                |_| OutputEligibility::Eligible,
                |rows| s.install_output_facts(&self.facts, rows, || true).is_ok(),
            )
            .unwrap();
    }
    fn store(&mut self) -> &mut ContentAllocationStore {
        self.epochs.allocations_mut(G).unwrap()
    }
    fn submit(&mut self, input: OutputAllocationRequest) -> OutputAllocationAdmission {
        self.epochs
            .request_output_allocation(
                &self.table,
                input,
                &[(allocation(1), 7), (allocation(2), 7)],
                0,
            )
            .unwrap()
    }
    fn result(
        &mut self,
        generation: u64,
        id: u64,
        status: u16,
        reason: ContentReason,
    ) -> ContentAllocationResult {
        let event = self.store().take_event().unwrap();
        assert_eq!(event.binding_generation, Some(generation));
        let ShellContentRecord::AllocationResult(r) = event.record else {
            panic!()
        };
        assert_eq!(
            (r.allocation_request_id, r.status, r.reason),
            (id, status, reason as u16)
        );
        r
    }
    fn panels(&mut self) {
        for id in 1..=2 {
            assert_eq!(self.submit(request(id, id, id)), Pending);
            self.store().grant(id, panel(id, id), &[]).unwrap();
            self.result(id, id, 1, ContentReason::None);
        }
    }
}

#[test]
fn preflight_does_not_turn_a_four_mib_source_into_a_four_mib_picture_grant() {
    let mut registry = ContentEpochRegistry::new(64 << 20).unwrap();
    assert_eq!(
        registry.admit_output_bars(ContentLimits::prototype(G)),
        Err(ContentStoreError::Budget)
    );
    registry.admit_output_bars(limits()).unwrap();
    assert_eq!(registry.reserved_bytes(), 40 << 20);
    assert_eq!(registry.reserved_backing_bytes(), 32 << 20);
    assert_eq!(
        registry.resources(G).unwrap().usage(),
        ContentMemoryUsage::default()
    );
}

#[test]
fn binding_order_precedes_output_generation_and_spends_only_decoded_ids() {
    let mut host = Host::new();
    let a = host.table.resolve(output(1), 1).unwrap();
    assert_eq!(
        host.epochs
            .request_output_allocation(&host.table, request(1, 0, 1), &[], 0),
        Err(Error::Malformed)
    );
    assert!(host.store().take_event().is_none());
    host.publish(&[2, 3]);
    for (id, generation, screen, error) in [
        (1, 3, 4, Error::Malformed),
        (1, 3, 4, Error::Stale),
        (2, 1, 4, Error::Stale),
        (3, 2, 4, Error::OutputLost),
        (4, 2, 3, Error::Budget),
        (5, 2, 2, Error::Stale),
    ] {
        let mut input = request(id, generation, screen);
        input.request.output.generation = 99;
        assert_eq!(host.submit(input), Refused(error));
        host.result(generation, id, 2, error.reason());
    }
    assert_eq!(host.submit(request(6, 2, 2)), Pending);
    let store = host.epochs.allocations_mut(G).unwrap();
    host.table
        .settle_retirement(a, |rows| {
            store
                .install_output_facts(&host.facts, rows, || true)
                .is_ok()
        })
        .unwrap();
    assert_eq!(host.submit(request(7, 1, 3)), Refused(Error::Stale));
    host.result(1, 7, 2, ContentReason::Stale);
    assert_eq!(host.submit(request(8, 3, 3)), Pending);
    host.store().grant(6, panel(2, 1), &[]).unwrap();
    host.result(2, 6, 1, ContentReason::None);
}

fn child(id: u64, parent: u64) -> OutputAllocationRequest {
    let mut input = request(id, parent, parent);
    let r = &mut input.request;
    r.role = 2;
    r.parent = allocation(parent);
    r.parent_presentation_epoch = 7;
    r.anchor_parent_rect = ContentPixelRect {
        x: 10,
        y: 0,
        width: 20,
        height: 20,
    };
    r.desired_width = 50;
    r.desired_height = 40;
    input
}
fn replace(id: u64, screen: u64) -> OutputAllocationRequest {
    let mut input = request(id, screen, screen);
    input.request.prior = allocation(screen);
    input.request.operation = 2;
    input
}

#[test]
fn retire_only_the_old_binding_and_preserve_queued_results_across_return() {
    let mut host = Host::new();
    host.panels();
    let a = host.table.resolve(output(1), 1).unwrap();
    let b = host.table.resolve(output(2), 2).unwrap();
    let mut c = popout();
    assert_eq!(host.submit(child(3, 1)), Pending);
    assert_eq!(host.submit(child(4, 2)), Refused(Error::Budget));
    host.result(2, 4, 2, ContentReason::Budget);
    host.store()
        .grant(3, c.clone(), &[(allocation(1), 7)])
        .unwrap();
    host.result(1, 3, 1, ContentReason::None);
    assert_eq!(host.submit(child(5, 2)), Refused(Error::Budget));
    host.result(2, 5, 2, ContentReason::Budget);
    let mut change = child(6, 1);
    change.request.operation = 2;
    change.request.prior = c.allocation;
    assert_eq!(host.submit(change), Pending);
    assert_eq!(host.submit(replace(7, 2)), Pending);
    host.publish(&[2]);
    assert_eq!(host.store().snapshots().len(), 3);
    c.allocation.generation = 2;
    assert_eq!(
        host.store().grant(6, c, &[(allocation(1), 7)]),
        Err(Error::Stale)
    );
    host.store().expire(0).unwrap();
    assert!(host.store().take_event().is_none());
    assert_eq!(
        host.store().retire_output_binding(tx(44), b),
        Err(Error::Stale)
    );
    host.store().retire_output_binding(tx(44), a).unwrap();
    host.store().retire_output_binding(tx(44), a).unwrap();
    assert_eq!(host.store().snapshots(), [panel(2, 2)]);
    assert_eq!(host.store().pending_binding_request(b).unwrap().0, tx(7));
    host.publish(&[2, 1]);
    let store = host.epochs.allocations_mut(G).unwrap();
    host.table
        .settle_retirement(a, |rows| {
            store
                .install_output_facts(&host.facts, rows, || true)
                .is_ok()
        })
        .unwrap();
    assert_eq!(host.submit(request(8, 3, 1)), Pending);
    host.store().grant(8, panel(1, 4), &[]).unwrap();
    let mut next = panel(2, 2);
    next.allocation.generation = 2;
    host.store().grant(7, next, &[]).unwrap();
    host.result(1, 6, 2, ContentReason::Stale);
    assert_eq!(
        host.result(1, 0, 4, ContentReason::OutputLost).allocation,
        allocation(3)
    );
    assert_eq!(
        host.result(1, 0, 4, ContentReason::OutputLost).allocation,
        allocation(1)
    );
    host.result(3, 8, 1, ContentReason::None);
    host.result(2, 7, 1, ContentReason::None);
    assert!(host.store().take_event().is_none());
}

fn popout() -> ContentAllocationSnapshot {
    let mut c = panel(1, 3);
    c.role = 2;
    c.parent = allocation(1);
    c.anchor_parent_rect = child(3, 1).request.anchor_parent_rect;
    c.logical = ContentLogicalRect {
        x: 10,
        y: 20,
        width: 50,
        height: 40,
    };
    c.pixel = ContentPixelRect {
        x: 10,
        y: 20,
        width: 50,
        height: 40,
    };
    c.allowed_reservation_extent = 0;
    c
}

#[test]
fn the_final_response_slots_pay_for_the_whole_resized_binding() {
    let mut host = Host::with_limits(ContentLimits {
        max_control_records: 8,
        ..limits()
    });
    host.panels();
    let a = host.table.resolve(output(1), 1).unwrap();
    assert_eq!(host.submit(child(3, 1)), Pending);
    host.store()
        .grant(3, popout(), &[(allocation(1), 7)])
        .unwrap();
    host.result(1, 3, 1, ContentReason::None);
    let mut change = child(4, 1);
    change.request.operation = 2;
    change.request.prior = allocation(3);
    assert_eq!(host.submit(change), Pending);
    for id in 5..9 {
        assert_eq!(host.submit(child(id, 2)), Refused(Error::Budget));
    }
    assert_eq!(host.epochs.accounting().response_records, 8);
    assert_eq!(
        host.submit(replace(9, 2)),
        OutputAllocationAdmission::Deferred
    );
    host.facts.facts_generation += 1;
    host.facts.outputs[0].local_width += 1;
    let store = host.epochs.allocations_mut(G).unwrap();
    host.table
        .publish(
            &host.facts,
            |_| OutputEligibility::Eligible,
            |rows| {
                store
                    .install_output_facts(&host.facts, rows, || true)
                    .is_ok()
            },
        )
        .unwrap();
    host.store().retire_output_binding(tx(44), a).unwrap();
    assert_eq!(host.epochs.accounting().response_records, 8);
    for id in 5..9 {
        host.result(2, id, 2, ContentReason::Budget);
    }
    host.result(1, 4, 2, ContentReason::Stale);
    for id in [3, 1] {
        assert_eq!(
            host.result(1, 0, 4, ContentReason::AllocationLost)
                .allocation,
            allocation(id)
        );
    }
    assert_eq!(host.submit(replace(9, 2)), Pending);
}

#[cfg(all(
    feature = "experimental-native-frame-transaction",
    feature = "experimental-panel-transfer"
))]
#[path = "output_credits.rs"]
mod credits;

#[test]
fn a_wrong_grant_channel_or_crossed_allocation_cannot_take_the_source() {
    let mut host = Host::new();
    host.panels();
    let store = host.epochs.allocations(G).unwrap();
    assert_eq!(
        store.output_panel_target(&host.table, output(1), 1, allocation(2)),
        Err(Error::Stale)
    );
    let site = store
        .output_panel_target(&host.table, output(1), 1, allocation(1))
        .unwrap();
    let mut wrong = Lane::new(
        1,
        &ImageBudget::new(1024 * 1024),
        EngineInstance::next().unwrap(),
    );
    let s = host.epochs.resources_mut(G).unwrap();
    assert_eq!(
        wrong.admit(s, &mut host.table, site, 1, k(1, 1)).err(),
        Some(Failure::Stale)
    );
    assert!(s.output_drained(&host.table, site.binding));
    let (mut a, _, _) = setup();
    a.complete(s, &mut host.table, site, 1, k(1, 1));
}
