//! Session service with a supplied renderer failure on the second scene.
use super::*;

impl PrivatePanel {
    fn frame_submit(&mut self, id: u64, record: ShellFrameRecord) {
        let header = ShellFileHeader {
            kind: record.kind(),
            connection_epoch: self.grant.connection_epoch,
            submission_id: id,
            sequence: 0,
        };
        let bytes = encode_shell_frame_record(header, &record, SHELL_FRAME_REVISION).unwrap();
        assert_eq!(self.peer.submit(&bytes).0, 119);
        let receipt =
            decode_shell_file_submitted_at_revision(&self.event(), SHELL_FRAME_REVISION).unwrap();
        assert_eq!(receipt.submission_id, id);
        self.peer.clear();
    }

    fn frame_event(&mut self) -> ShellFrameRecord {
        decode_shell_frame_record(
            &self.event(),
            ShellFileClass::Event,
            SHELL_FRAME_REVISION,
            8192,
        )
        .unwrap()
    }

    fn scene(&mut self, generation: u64) {
        let tx = TransactionId::from_raw(100 + generation);
        self.frame_submit(
            3 + generation,
            ShellFrameRecord::Commit(ShellFrameCommit {
                transaction: tx,
                candidate: ContentCandidate {
                    grant: self.grant,
                    candidate_generation: generation,
                    output: OUTPUT,
                    facts_generation: 1,
                    pacing_permit: 1,
                    interaction_generation: 1,
                    surfaces: vec![ContentSurface {
                        allocation: ALLOCATION,
                        scale_generation: 1,
                        role: 1,
                        edge: 1,
                        margins: ContentMargins::default(),
                        reservation_extent: HEIGHT,
                        parent_surface_index: u16::MAX,
                        anchor_parent_rect: ContentPixelRect::default(),
                    }],
                    placements: vec![ContentPlacement {
                        resource: resource(generation),
                        surface_index: 0,
                        destination_x_px: 0,
                        destination_y_px: 0,
                    }],
                    targets: vec![],
                },
                image: None,
                retire: (generation == 2).then(|| ShellFrameRetire {
                    transaction: TransactionId::from_raw(200),
                    resource: resource(1),
                }),
            }),
        );
        for terminal in [false, true] {
            let ShellFrameRecord::Outcome {
                transaction,
                outcome,
                stream_id,
                allocation,
                facts_generation,
                credit_expires_msec,
            } = self.frame_event()
            else {
                panic!("expected a frame outcome");
            };
            assert_eq!(
                (transaction, stream_id, allocation, facts_generation),
                (tx, 1, ALLOCATION, 1)
            );
            assert_eq!(
                (outcome.grant, outcome.output, outcome.candidate_generation),
                (self.grant, OUTPUT, generation)
            );
            if terminal {
                if generation == 1 {
                    assert_eq!(outcome.kind, 2);
                    assert_ne!(credit_expires_msec, 0);
                } else {
                    assert_eq!(outcome.kind, 3);
                }
            } else {
                assert_eq!((outcome.kind, credit_expires_msec), (1, 0));
            }
        }
    }
}

#[test]
fn a_failed_second_scene_preserves_the_first_retained_resource() {
    let _slot = SLOT.lock().unwrap_or_else(|e| e.into_inner());
    let mut session = Session::new("st1-fail");
    let (key, path) = session.begin_panel_profile(std::process::id(), true);
    let child = std::thread::spawn(move || {
        let mut p = PrivatePanel::connect_profile(&path, key.grant, true);
        p.draw(1);
        let stream = ShellFrameStreamKey {
            grant: key.grant,
            output: OUTPUT,
            allocation: ALLOCATION,
            facts_generation: 1,
            stream_id: 1,
        };
        let tx = TransactionId::from_raw(100);
        p.frame_submit(
            3,
            ShellFrameRecord::Open {
                transaction: tx,
                key: stream,
            },
        );
        assert!(
            matches!(p.frame_event(),ShellFrameRecord::Opened{transaction,key,..} if transaction==tx && key==stream)
        );
        p.scene(1);
        p.draw(2);
        p.scene(2);
        assert_eq!(p.returned, 0);
        p
    });
    let mut count = 0;
    while !child.is_finished() {
        session.turn();
        if session.owner.phase(key) != Ok(ComponentConnectionPhase::Connected) {
            continue;
        }
        let now = session.owner.content_clock_msec();
        session
            .owner
            .with_connection(key, |transport| {
                let allocations = transport.content_allocation_snapshots();
                let context = ContentCandidateContext {
                    output: OUTPUT,
                    facts_generation: 1,
                    interaction_generation: 1,
                    allocations: &allocations,
                };
                transport
                    .service_content_candidates(&[context], now)
                    .unwrap();
                if let Some((output, n)) = transport.next_content_submission() {
                    count += 1;
                    assert_eq!((output, n), (OUTPUT, count));
                    let render = transport.begin_content_submission(output, n, now).unwrap();
                    check_pixels(
                        n,
                        HEIGHT,
                        render.resource(resource(n)).unwrap().cpu_bytes().unwrap(),
                    )
                    .unwrap();
                    transport
                        .content_prepared(key.grant, output, n, 7, 8, now)
                        .unwrap();
                    match n {
                        1 => transport
                            .content_presented_at(key.grant, output, n, 10, 7, 8, now)
                            .unwrap(),
                        2 => transport
                            .content_renderer_failed_at(key.grant, output, n, now)
                            .unwrap(),
                        _ => panic!("extra submission"),
                    }
                }
            })
            .unwrap();
    }
    let peer = child.join().unwrap();
    assert_eq!(count, 2);
    session.held[0].release(0);
    session
        .owner
        .with_connection(key, |transport| {
            let lease = transport
                .lease_content_resource(key.grant, resource(1))
                .unwrap();
            check_pixels(1, HEIGHT, lease.cpu_bytes().unwrap()).unwrap();
        })
        .unwrap();
    session.close();
    drop(peer);
}
