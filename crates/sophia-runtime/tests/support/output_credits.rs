use super::*;
use ContentCandidateError as FrameError;
use ContentFrameRequestAdmission::{Accepted, Deferred, Refused as Denied};
use ContentFrameStreamRecord as Notice;
use frame_credits::FrameStreamKey;

fn stream(id: u64) -> FrameStreamKey {
    FrameStreamKey {
        grant: G,
        output: output(id),
        allocation: allocation(id),
        facts_generation: id,
        stream_id: id,
    }
}
fn frame(screen: u64, generation: u64, picture: u64) -> ContentFrameCommit {
    ContentFrameCommit {
        transaction: tx(100 + generation),
        target_flags: vec![],
        image: None,
        retire: None,
        scene: ContentCandidate {
            grant: G,
            output: output(screen),
            candidate_generation: generation,
            facts_generation: screen,
            pacing_permit: screen,
            interaction_generation: 1,
            surfaces: vec![ContentSurface {
                allocation: allocation(screen),
                scale_generation: 1,
                role: 1,
                edge: 1,
                margins: Default::default(),
                reservation_extent: 20,
                parent_surface_index: u16::MAX,
                anchor_parent_rect: Default::default(),
            }],
            placements: vec![ContentPlacement {
                resource: k(picture, 1),
                surface_index: 0,
                destination_x_px: 0,
                destination_y_px: 0,
            }],
            targets: vec![],
        },
    }
}

impl Host {
    fn routes(&mut self) -> OutputFrameRoutes<'_> {
        self.epochs.output_frame_routes(&self.table).unwrap()
    }
    fn candidates(&mut self) -> &mut ContentCandidateStore {
        self.epochs.active_candidates_mut(G).unwrap()
    }
    fn notice(&mut self) -> Notice {
        self.candidates().take_frame_stream_event().unwrap().record
    }
    fn start_streams(&mut self) {
        self.panels();
        let (mut a, mut b, _) = setup();
        for (screen, lane) in [(1, &mut a), (2, &mut b)] {
            let key = self.table.resolve(output(screen), screen).unwrap();
            lane.complete(
                self.epochs.resources_mut(G).unwrap(),
                &mut self.table,
                target(key),
                screen,
                k(screen, 1),
            );
            assert_eq!(
                self.routes().open(tx(screen), stream(screen), 0, 2, || {}),
                Ok(Accepted)
            );
            assert!(
                matches!(self.notice(),Notice::Opened{key,credits:1,..} if key==stream(screen))
            );
        }
    }
    fn commit_picture(&mut self, screen: u64, generation: u64) {
        let mut input = Some(frame(screen, generation, screen));
        assert_eq!(self.routes().commit(&mut input, 0, 0), Ok(Deferred));
        assert!(input.is_some());
        assert_eq!(self.routes().commit(&mut input, 0, 2), Ok(Accepted));
        assert!(input.is_none());
        self.routes()
            .finish(output(screen), generation, 1, 0)
            .unwrap();
    }
    fn terminal(&mut self, screen: u64, renew: bool) {
        self.stream_terminal(stream(screen), renew);
    }
    fn stream_terminal(&mut self, key: FrameStreamKey, renew: bool) {
        let (r, c) = self.epochs.active_pair_mut(G).unwrap();
        assert_eq!(
            c.transfer_frame_event_at(r, 0, |e| {
                let credit = e.frame_credit.unwrap();
                assert_eq!(credit.key, key);
                assert_eq!(credit.expires_msec.is_some(), renew);
                Ok(())
            }),
            Ok(true)
        );
    }
    fn present(&mut self, screen: u64, generation: u64) {
        let c = self.candidates();
        c.begin_submission(output(screen), generation, 0).unwrap();
        c.prepared(output(screen), generation, 1, 1, 0).unwrap();
        c.presented_at(output(screen), generation, 1, 1, 1, 0)
            .unwrap();
        self.terminal(screen, false);
        self.terminal(screen, true);
    }
}

#[test]
fn retirement_returns_only_the_neighbours_credit_and_stale_close_cannot_retarget() {
    let mut h = Host::new();
    h.start_streams();
    h.commit_picture(1, 1);
    h.commit_picture(2, 2);
    let old = h.table.resolve(output(1), 1).unwrap();
    h.publish(&[2]);
    h.store().retire_output_binding(tx(90), old).unwrap();
    h.routes().reconcile(0).unwrap();
    // The lifetime close is queued immediately. Outstanding work still
    // owes one terminal and no replenishment once the stream is closing.
    assert!(matches!(h.notice(), Notice::Closed(n) if n.key == stream(1)));
    h.terminal(1, false);
    assert_eq!(
        h.routes().close(tx(91), stream(1), 0, 1, || {}),
        Ok(Denied(FrameError::Stale))
    );
    assert!(matches!(
        h.notice(),
        Notice::Refused {
            reason: ContentReason::Stale,
            ..
        }
    ));
    let mut stale = Some(frame(1, 3, 1));
    assert_eq!(
        h.routes().commit(&mut stale, 0, 1),
        Ok(Denied(FrameError::Stale))
    );
    assert!(matches!(
        h.notice(),
        Notice::Refused {
            reason: ContentReason::Stale,
            ..
        }
    ));
    h.present(2, 2);
    h.commit_picture(2, 4);
    h.present(2, 4);
}

#[test]
fn a_retired_permit_alone_cannot_spend_the_returned_bars_credit() {
    let mut h = Host::new();
    h.panels();
    let old = stream(1);
    let binding = h.table.resolve(old.output, 1).unwrap();
    assert_eq!(h.routes().open(tx(10), old, 0, 2, || {}), Ok(Accepted));
    assert!(matches!(h.notice(), Notice::Opened { key, credits: 1, .. } if key == old));
    h.publish(&[2]);
    h.store().retire_output_binding(tx(11), binding).unwrap();
    h.routes().reconcile(0).unwrap();
    assert!(matches!(h.notice(), Notice::Closed(n) if n.key == old));
    h.result(1, 0, 4, ContentReason::OutputLost);
    h.publish(&[1, 2]);
    let store = h.epochs.allocations_mut(G).unwrap();
    h.table
        .settle_retirement(binding, |rows| {
            store.install_output_facts(&h.facts, rows, || true).is_ok()
        })
        .unwrap();
    let current = FrameStreamKey {
        allocation: allocation(3),
        facts_generation: 3,
        stream_id: 3,
        ..old
    };
    assert_eq!(h.submit(request(3, 3, 1)), Pending);
    h.store().grant(3, panel(1, 3), &[]).unwrap();
    h.result(3, 3, 1, ContentReason::None);
    let mut site = target(h.table.resolve(old.output, 3).unwrap());
    site.allocation = current.allocation;
    let (mut lane, _, _) = setup();
    lane.complete(
        h.epochs.resources_mut(G).unwrap(),
        &mut h.table,
        site,
        1,
        k(1, 1),
    );
    assert_eq!(h.routes().open(tx(12), current, 0, 2, || {}), Ok(Accepted));
    assert!(matches!(h.notice(), Notice::Opened { key, credits: 1, .. } if key == current));

    // Repeat the same commit with only the permit corrected. The stale
    // record must leave the new stream's single credit available.
    let commit = |permit| {
        let mut f = frame(1, 1, 1);
        f.scene.facts_generation = current.facts_generation;
        f.scene.surfaces[0].allocation = current.allocation;
        f.scene.pacing_permit = permit;
        Some(f)
    };
    assert_eq!(
        h.routes().commit(&mut commit(old.stream_id), 0, 2),
        Ok(Denied(FrameError::Stale))
    );
    assert!(matches!(
        h.notice(),
        Notice::Refused {
            reason: ContentReason::Stale,
            ..
        }
    ));
    assert_eq!(
        h.routes().commit(&mut commit(current.stream_id), 0, 2),
        Ok(Accepted)
    );
    h.routes().finish(old.output, 1, 1, 0).unwrap();
}

#[test]
fn frame_control_precedence_uses_the_binding_and_exact_bar() {
    let mut h = Host::new();
    h.panels();
    for (id, generation, error, reason) in [
        (1, 3, FrameError::Malformed, ContentReason::Malformed),
        (4, 1, FrameError::OutputLost, ContentReason::OutputLost),
        (3, 1, FrameError::Budget, ContentReason::Budget),
        (2, 1, FrameError::Stale, ContentReason::Stale),
    ] {
        let key = FrameStreamKey {
            facts_generation: generation,
            ..stream(id)
        };
        assert_eq!(h.routes().open(tx(1), key, 0, 0, || panic!()), Ok(Deferred));
        assert_eq!(h.routes().open(tx(1), key, 0, 1, || {}), Ok(Denied(error)));
        assert!(matches!(h.notice(),Notice::Refused{reason:r,..} if r==reason));
    }
    assert_eq!(
        h.routes().open(
            tx(2),
            FrameStreamKey {
                allocation: allocation(2),
                ..stream(1)
            },
            0,
            2,
            || {}
        ),
        Ok(Denied(FrameError::Stale))
    );
    assert!(matches!(
        h.notice(),
        Notice::Refused {
            reason: ContentReason::Stale,
            ..
        }
    ));
    assert_eq!(h.routes().open(tx(3), stream(1), 0, 2, || {}), Ok(Accepted));
}

#[test]
fn mixed_binding_scene_refuses_without_spending_the_neighbours_credit() {
    let mut h = Host::new();
    h.start_streams();
    for mut bad in [frame(1, 1, 2), frame(1, 2, 1)] {
        if bad.scene.candidate_generation == 2 {
            bad.scene.surfaces[0].allocation = allocation(2);
        }
        assert_eq!(
            h.routes().commit(&mut Some(bad), 0, 2),
            Ok(Denied(FrameError::Malformed))
        );
        assert!(matches!(
            h.notice(),
            Notice::Refused {
                reason: ContentReason::Malformed,
                ..
            }
        ));
    }
    h.commit_picture(1, 3);
    h.commit_picture(2, 4);
    h.present(2, 4);
    h.present(1, 3);
    h.commit_picture(2, 5);
    h.present(2, 5);
}

#[test]
fn each_bar_replaces_its_own_picture_after_the_other_bar_was_presented() {
    let mut h = Host::new();
    h.start_streams();
    for screen in [1, 2] {
        h.commit_picture(screen, screen);
        h.present(screen, screen);
    }
    let (mut a, mut b, _) = setup();
    for (screen, lane) in [(1, &mut a), (2, &mut b)] {
        let next = screen + 2;
        let key = h.table.resolve(output(screen), screen).unwrap();
        lane.complete(
            h.epochs.resources_mut(G).unwrap(),
            &mut h.table,
            target(key),
            next,
            k(next, 1),
        );
        let mut repaint = frame(screen, next, next);
        let old = k(screen, 1);
        repaint.retire = Some(ContentRetireOnPresent {
            retire_transaction: tx(400 + screen),
            resource: old,
        });
        assert_eq!(h.routes().commit(&mut Some(repaint), 0, 2), Ok(Accepted));
        h.routes().finish(output(screen), next, 1, 0).unwrap();
        h.present(screen, next);
        let store = h.epochs.resources_mut(G).unwrap();
        store.collect();
        let release = store.take_event().unwrap();
        assert!(
            matches!(release.record, ShellContentRecord::ResourceReleased(r) if r.resource == old)
        );
        store.confirm_isb_release(old).unwrap();
        assert!(store.take_event().is_none());
    }
}

fn shown_pair() -> Host {
    let mut h = Host::new();
    h.start_streams();
    h.commit_picture(1, 1);
    h.present(1, 1);
    h.commit_picture(2, 2);
    h.present(2, 2);
    assert_eq!(h.submit(child(3, 1)), Pending);
    h.store().grant(3, popout(), &[(allocation(1), 7)]).unwrap();
    h.result(1, 3, 1, ContentReason::None);
    let site = h
        .epochs
        .allocations(G)
        .unwrap()
        .output_panel_target(&h.table, output(1), 1, allocation(3))
        .unwrap();
    let (mut p, _, _) = setup();
    p.complete(
        h.epochs.resources_mut(G).unwrap(),
        &mut h.table,
        site,
        3,
        k(3, 1),
    );
    let mut open = frame(1, 3, 1);
    open.scene.surfaces.push(ContentSurface {
        allocation: allocation(3),
        role: 2,
        reservation_extent: 0,
        parent_surface_index: 0,
        anchor_parent_rect: popout().anchor_parent_rect,
        ..open.scene.surfaces[0].clone()
    });
    open.scene.placements.push(ContentPlacement {
        surface_index: 1,
        resource: k(3, 1),
        destination_x_px: 0,
        destination_y_px: 0,
    });
    assert_eq!(h.routes().commit(&mut Some(open), 0, 2), Ok(Accepted));
    h.routes().finish(output(1), 3, 1, 0).unwrap();
    h.present(1, 3);
    h
}

#[test]
fn presenting_a_popout_keeps_the_other_bars_predecessor_and_drain_blocks_reacquisition() {
    let mut h = shown_pair();
    h.commit_picture(2, 4);
    h.present(2, 4);
    let mut close = frame(1, 5, 1);
    close.retire = Some(ContentRetireOnPresent {
        retire_transaction: tx(401),
        resource: k(3, 1),
    });
    assert_eq!(h.routes().commit(&mut Some(close), 0, 2), Ok(Accepted));
    h.routes().finish(output(1), 5, 1, 0).unwrap();
    h.present(1, 5);
    let mut release = request(4, 1, 1);
    release.request.role = 2;
    release.request.operation = 3;
    release.request.prior = allocation(3);
    release.request.desired_width = 0;
    release.request.desired_height = 0;
    assert_eq!(h.submit(release), Pending);
    h.store().release(4).unwrap();
    h.result(1, 4, 3, ContentReason::None);
    drain(h.epochs.resources_mut(G).unwrap(), k(3, 1));
    assert_eq!(h.submit(child(5, 2)), Refused(Error::Budget));
    h.result(2, 5, 2, ContentReason::Budget);
    h.epochs
        .resources_mut(G)
        .unwrap()
        .confirm_isb_release(k(3, 1))
        .unwrap();
    assert_eq!(h.submit(child(6, 2)), Pending);
}

#[test]
fn a_dismissed_popout_retires_on_the_next_bar_presentation_even_after_stream_reopen() {
    for reopen in [false, true] {
        let mut h = shown_pair();
        let mut key = stream(1);
        if reopen {
            assert_eq!(h.routes().close(tx(90), key, 0, 1, || {}), Ok(Accepted));
            assert!(matches!(h.notice(), Notice::Closed(n) if n.key == key));
            h.routes().reconcile(0).unwrap();
            key.stream_id = 3;
            assert_eq!(h.routes().open(tx(91), key, 0, 2, || {}), Ok(Accepted));
            assert!(matches!(h.notice(), Notice::Opened{key:k,credits:1,..} if k == key));
        }
        h.store()
            .invalidate(tx(92), allocation(3), ContentReason::AllocationLost)
            .unwrap();
        h.result(1, 0, 4, ContentReason::AllocationLost);
        h.routes().reconcile(0).unwrap();
        let picture = k(3, 1);
        let reader = h.epochs.resources(G).unwrap().lease(G, picture).unwrap();
        let mut close = frame(1, 4, 1);
        close.scene.pacing_permit = key.stream_id;
        // Reopening must not make the old popout disappear from the pair.
        assert_eq!(
            h.routes().commit(&mut Some(close), 0, 2),
            Ok(Denied(FrameError::Stale))
        );
        assert!(matches!(
            h.notice(),
            Notice::Refused {
                reason: ContentReason::Stale,
                ..
            }
        ));
        let mut close = frame(1, 5, 1);
        close.scene.pacing_permit = key.stream_id;
        close.retire = Some(ContentRetireOnPresent {
            retire_transaction: tx(401),
            resource: picture,
        });
        assert_eq!(h.routes().commit(&mut Some(close), 0, 2), Ok(Accepted));
        h.routes().finish(output(1), 5, 1, 0).unwrap();
        let c = h.candidates();
        c.begin_submission(output(1), 5, 0).unwrap();
        c.prepared(output(1), 5, 1, 1, 0).unwrap();
        assert_eq!(h.epochs.resources(G).unwrap().usage().retiring, 0);
        h.candidates()
            .presented_at(output(1), 5, 1, 1, 1, 0)
            .unwrap();
        h.stream_terminal(key, false);
        h.stream_terminal(key, true);
        h.commit_picture(2, 6);
        h.present(2, 6);
        let store = h.epochs.resources_mut(G).unwrap();
        assert_eq!(store.usage().retiring, 8);
        assert!(store.take_event().is_none());
        drop(reader);
        store.collect();
        let release = store.take_event().unwrap();
        assert_eq!(release.transaction, tx(401));
        assert!(
            matches!(release.record, ShellContentRecord::ResourceReleased(r) if r.resource == picture)
        );
        assert!(!store.popout_drained(&h.table));
        store.confirm_isb_release(picture).unwrap();
        assert!(store.popout_drained(&h.table));
        assert!(store.take_event().is_none());
    }
}
