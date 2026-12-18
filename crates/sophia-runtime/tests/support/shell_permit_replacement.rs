use super::*;

#[test]
fn only_the_replaced_output_can_spend_its_pending_reply_credit() {
    for standing in [true, false] {
        // Limit by records, then bytes. Also try a reused output ID and
        // the original output with too little room even after replacement.
        for (records, expired, generation) in
            [(4, false, 1), (64, true, 1), (4, false, 2), (3, false, 1)]
        {
            let mut fixture = Fixture::new(records);
            let t = &mut fixture.transport;
            let limits = t.state.content_limits.as_mut().unwrap();
            if records == 64 {
                limits.reserved_control_queue_bytes = 4 * CONTROL_RECORD_BYTES as u32;
            }
            let deadline = u64::from(limits.preparation_timeout_ms);
            let mut peer = attach_files(t);
            let grant = t.state.store_grant;
            let output = ContentOutputId {
                id: 1,
                generation: 1,
            };
            let tx = TransactionId::from_raw;
            t.grant_content_permit(tx(1), output, 1, 1, 0).unwrap();
            let permit = t.state.output.front().unwrap().record.clone();
            assert!(Peer::drain(&mut t.state));
            peer.expect(&mut t.state, &permit);
            peer.submit(&mut t.state, ShellFileKind::Candidate, |header| {
                encode_shell_file_candidate(
                    header,
                    &ShellFileCandidate {
                        transaction: tx(2),
                        candidate: ContentCandidate {
                            grant,
                            output,
                            candidate_generation: 1,
                            pacing_permit: 1,
                            facts_generation: 1,
                            interaction_generation: 1,
                            surfaces: vec![],
                            placements: vec![],
                            targets: vec![],
                        },
                    },
                )
                .unwrap()
            });
            let context = crate::ContentCandidateContext {
                output,
                facts_generation: 1,
                interaction_generation: 1,
                allocations: &[],
            };
            assert_eq!(t.service_content_candidates(&[context], 0).unwrap(), 3);
            let target = ContentOutputId {
                generation,
                ..output
            };
            if standing {
                let demand = ContentFrameDemand {
                    grant,
                    output: target,
                    allocation: ContentAllocationId::default(),
                    demand_id: 2,
                    reason: 1,
                };
                t.content_epochs
                    .active_candidates_mut(grant)
                    .unwrap()
                    .demand(tx(3), demand, &[target], &[])
                    .unwrap();
            }
            let now = if expired { deadline } else { deadline - 1 };
            let before = t.content_accounting();
            let result = if standing {
                t.grant_content_demand(tx(3), target, 2, now)
            } else {
                t.grant_content_permit(tx(3), target, 2, 2, now)
            };
            if target != output || records < 4 {
                assert!(matches!(
                    result,
                    Err(ShellTransportError::ContentQueueSaturated)
                ));
                assert_eq!(t.content_accounting(), before);
                assert_eq!(t.next_content_submission(), Some((output, 1)));
                continue;
            }
            result.unwrap();
            assert_eq!(t.content_accounting().response_records, 4);
            assert_eq!(t.state.fifo_records(), 2);
            assert_eq!(t.next_content_submission(), None);
            let outcome = t.state.output.front().unwrap().record.clone();
            let expected = if expired { (3, 6) } else { (4, 10) };
            let OutboundRecord::Content(id, ShellContentRecord::CandidateOutcome(c)) = &outcome
            else {
                panic!("expected the old candidate's terminal before the new permit")
            };
            assert_eq!(*id, tx(2));
            assert_eq!((c.output, c.candidate_generation), (output, 1));
            assert_eq!((c.kind, c.reason), expected);
            assert!(Peer::drain(&mut t.state));
            peer.expect(&mut t.state, &outcome);
            let OutboundRecord::Content(_, ShellContentRecord::FramePermit(mut next)) = permit
            else {
                panic!("expected first permit")
            };
            next.demand_id = 2;
            next.permit_id = 2;
            peer.expect(
                &mut t.state,
                &OutboundRecord::Content(tx(3), ShellContentRecord::FramePermit(next)),
            );
            peer.quiet(&mut t.state);
            assert_eq!(t.content_accounting().response_records, 2);
        }
    }
}
