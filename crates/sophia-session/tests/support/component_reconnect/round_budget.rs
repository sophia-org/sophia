//! t107: a valid panel's mixed backlog, collected while the desktop is covered,
//! beside a neighbor that asks for one frame.
use super::*;

const EDGE: usize = 3;
const OUTPUTS: u64 = 16;

/// Hand one record to the owner while covered: accepted, but no content class
/// is serviced.
fn stage(
    h: &mut Harness,
    heads: &[HeadlessOutput],
    peer: &mut ShellConnection,
    record: ShellContentRecord,
) {
    use sophia_shell_client::Custody;
    let admission = peer
        .enqueue_content_tracked(TransactionId::from_raw(10), &record)
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while !admission
        .tickets()
        .all(|ticket| matches!(peer.custody(ticket), Some(Custody::Submitted)))
    {
        peer.poll_io().unwrap();
        h.service_in(heads, ComponentPresentation::Draining);
        assert!(Instant::now() < deadline, "record not accepted");
        std::thread::yield_now();
    }
}

fn demand(key: ComponentConnectionKey, output: ContentOutputId) -> ShellContentRecord {
    ShellContentRecord::FrameDemand(ContentFrameDemand {
        grant: key.grant,
        output,
        allocation: ContentAllocationId::default(),
        demand_id: output.id,
        reason: 1,
    })
}

#[test]
fn a_mixed_panel_backlog_leaves_the_neighbor_its_turn_and_settles_exactly() {
    let mut h = Harness::inventory(4, None);
    let heads: Vec<_> = (1..=OUTPUTS)
        .map(|id| HeadlessOutput {
            id: OutputId::from_raw(id),
            ..output()
        })
        .collect();
    h.backend = SessionContentFixture::new(&heads).unwrap();
    let (key, mut peer) = wire::connect(&mut h.owner, 0);
    let facts = scale::publish(&mut h, key, &mut peer, &heads, None);
    // Stay inside the granted limits, so every record asks for something valid.
    let limits = h
        .owner
        .with_service(key, |_, t| t.content_limits().unwrap().clone())
        .unwrap();
    let allocations = 1 + u64::from(limits.max_pending_allocation_requests);
    assert!(allocations <= OUTPUTS.min(limits.max_allocations_total.into()));
    let request = wire::panel_request(key.grant, OUTPUT, 1);
    assert_eq!(
        scale::allocate(&mut h, key, &mut peer, &heads, &request).status,
        1
    );
    for id in 1..=OUTPUTS {
        wire::upload_id(
            &mut wire::Component(&mut h.owner, key),
            &mut peer,
            ContentResourceId { id, ..RESOURCE },
        );
    }
    let (edge, mut neighbor) = wire::connect(&mut h.owner, EDGE);
    scale::publish(&mut h, edge, &mut neighbor, &heads, None);
    let before = h.owner.accounting();
    assert_eq!(
        (
            before.resources,
            before.allocations,
            before.demands,
            before.permits
        ),
        (OUTPUTS as usize, 1, 0, 0)
    );

    for id in 1..=OUTPUTS {
        let resource = ContentResourceId { id, ..RESOURCE };
        let grant = key.grant;
        stage(
            &mut h,
            &heads,
            &mut peer,
            ShellContentRecord::ResourceRetire(ContentResourceRetire { grant, resource }),
        );
    }
    for facts in &facts.outputs[1..allocations as usize] {
        let request = wire::panel_request(key.grant, facts.output, 1);
        stage(
            &mut h,
            &heads,
            &mut peer,
            ShellContentRecord::AllocationRequest(request),
        );
    }
    for facts in &facts.outputs {
        stage(&mut h, &heads, &mut peer, demand(key, facts.output));
    }
    stage(&mut h, &heads, &mut neighbor, demand(edge, OUTPUT));
    assert_eq!(h.owner.accounting(), before, "covered service took input");

    h.service_on(&heads);
    // Reading services no demand, so this permit came from that one pass.
    h.owner
        .with_service(edge, |_, t| {
            let (_, ShellContentRecord::FramePermit(permit)) = wire::read(t, &mut neighbor) else {
                panic!("the neighbor's request waited for the panel's backlog")
            };
            assert_eq!((permit.grant, permit.state), (edge.grant, 1));
        })
        .unwrap();

    // However many visits it takes, every record settles once.
    let mut settled = [0; 3];
    let deadline = Instant::now() + Duration::from_secs(5);
    while settled != [OUTPUTS, allocations - 1, OUTPUTS] {
        h.service_on(&heads);
        while let Some((_, record)) = peer.poll_content().unwrap() {
            match record {
                ShellContentRecord::ResourceReleased(_) => settled[0] += 1,
                ShellContentRecord::AllocationResult(result) => {
                    assert_eq!(result.status, 1, "{result:?}");
                    settled[1] += 1;
                }
                // A grant this fixture leaves unanswered also expires.
                ShellContentRecord::FramePermit(permit) => {
                    settled[2] += u64::from(permit.state == 1);
                }
                other => panic!("unexpected reply: {other:?}"),
            }
        }
        assert!(Instant::now() < deadline, "backlog unsettled: {settled:?}");
        std::thread::yield_now();
    }
    let after = h.owner.accounting();
    assert_eq!(
        (after.resources, after.allocations),
        (0, allocations as usize)
    );
}
