//! The role supplies the current allocation and response capacity.
//! The frame ledger, transfer, publication and leases use the real stores.
use super::*;
use sophia_runtime::{
    ContentCandidateError as Error, ContentFrameRequestAdmission as Admission,
    frame_credits::FrameStreamKey,
};

fn key() -> FrameStreamKey {
    FrameStreamKey {
        grant: grant(),
        output: output(),
        allocation: allocation_id(1),
        facts_generation: 6,
        stream_id: 1,
    }
}

fn open(candidates: &mut ContentCandidateStore) {
    candidates
        .open_frame_stream(tx(10), key(), 1, context(&[allocation()]), 0)
        .unwrap();
    candidates.take_frame_stream_event().unwrap();
}

fn frame(pair: &Pair, id: u64) -> (ContentFrameCommit, PanelUpload) {
    let rows = chunk(1, resource_id(id));
    (
        ContentFrameCommit {
            transaction: tx(11),
            target_flags: vec![0; rows.targets.len()],
            scene: ContentCandidate {
                grant: grant(),
                candidate_generation: 1,
                output: output(),
                facts_generation: 6,
                pacing_permit: 1,
                interaction_generation: 8,
                surfaces: rows.surfaces,
                placements: rows.placements,
                targets: rows.targets,
            },
            image: None,
            retire: (id == 2).then_some(ContentRetireOnPresent {
                retire_transaction: tx(51),
                resource: resource_id(1),
            }),
        },
        pair.upload(id),
    )
}

fn send(socket: &mut UnixStream, request: Request, data: &[u8]) {
    socket.write_all(&request.frame.to_le_bytes()).unwrap();
    socket
        .write_all(&(request.bytes as u64).to_le_bytes())
        .unwrap();
    socket.write_all(data).unwrap();
}

#[test]
fn presented_publication_alone_promotes_the_bytes_and_retires_the_previous_reader() {
    let (mut frames, mut store) = stores();
    open(&mut frames);
    upload(&mut store, 1);
    let old = store.lease(grant(), resource_id(1)).unwrap();
    let mut pair = Pair::new();
    let mut input = Some(frame(&pair, 2));
    let mut lane = PanelFrameLane::new(pair.lane, key()).unwrap();
    assert_eq!(
        lane.admit(&mut frames, &mut store, &mut input, 0, pair.now, 1),
        Ok((Admission::Deferred, None))
    );
    assert!(input.is_some());
    let (decision, request) = lane
        .admit(&mut frames, &mut store, &mut input, 6, pair.now, 1)
        .unwrap();
    assert_eq!(decision, Admission::Accepted);
    assert!(input.is_none());
    assert_eq!(store.reserved_retiring(), 8);
    send(&mut pair.tx, request.unwrap(), &[11; 7]);
    assert_eq!(
        lane.turn(&mut frames, &mut store, pair.now, 2, || Some(key())),
        Ok(Step::Progress)
    );
    assert!(frames.ready_frame_commit().is_none());
    assert!(store.take_event().is_none());
    pair.tx.write_all(&[11]).unwrap();
    assert_eq!(
        lane.turn(&mut frames, &mut store, pair.now, 3, || Some(key())),
        Ok(Step::Complete)
    );
    status(&mut store, 2, 2, ContentReason::None);
    assert!(store.lease(grant(), resource_id(2)).is_err());
    assert_eq!(frames.ready_frame_commit(), Some((output(), 1)));
    frames
        .finish_frame_commit(output(), 1, Some(context(&[allocation()])), &store, 3)
        .unwrap();
    let render = frames.begin_submission(output(), 1, 4).unwrap();
    let pixels = render
        .resource(resource_id(2))
        .unwrap()
        .cpu_bytes()
        .unwrap();
    assert_eq!(pixels, &[11; 8]);
    assert!(pair.destinations.contains(&(pixels.as_ptr() as usize)));
    frames.prepared(output(), 1, 20, 30, 5).unwrap();
    assert!(
        frames
            .transfer_frame_event_at(&mut store, 5, |_| Ok(()))
            .unwrap()
    );
    frames.presented_at(output(), 1, 40, 20, 30, 6).unwrap();
    assert_eq!(
        frames.transfer_frame_event_at(&mut store, 7, |_| Err(Error::Budget)),
        Err(Error::Budget)
    );
    assert!(store.lease(grant(), resource_id(2)).is_err());
    assert_eq!(store.reserved_retiring(), 8);
    let (_, mut other) = stores();
    assert_eq!(
        frames.transfer_frame_event_at(&mut other, 8, |_| panic!("wrong store published")),
        Err(Error::Stale)
    );
    assert_eq!(store.usage().retiring, 0);
    assert!(
        frames
            .transfer_frame_event_at(&mut store, 8, |_| Ok(()))
            .unwrap()
    );
    assert!(store.lease(grant(), resource_id(2)).is_ok());
    assert_eq!(store.usage().retiring, 8);
    assert!(store.take_event().is_none());
    drop(old);
    store.collect();
    assert!(
        matches!(store.take_event().unwrap().record, ShellContentRecord::ResourceReleased(r) if r.resource==resource_id(1))
    );
    store.confirm_isb_release(resource_id(1)).unwrap();
    assert_eq!(store.usage().resident, 8);
    assert_eq!(pixels, &[11; 8]);
}

#[test]
fn no_byte_request_for_missing_credit_wrong_allocation_or_unused_upload() {
    for error in [Error::Budget, Error::Stale, Error::Malformed] {
        let (mut frames, mut store) = stores();
        open(&mut frames);
        let pair = Pair::new();
        let (mut commit, upload) = frame(&pair, 1);
        let mut room = 6;
        match error {
            Error::Budget => room -= 1,
            Error::Stale => commit.scene.surfaces[0].allocation = allocation_id(2),
            _ => commit.scene.placements[0].resource = resource_id(2),
        }
        let mut input = Some((commit, upload));
        let mut lane = PanelFrameLane::new(pair.lane, key()).unwrap();
        assert_eq!(
            lane.admit(&mut frames, &mut store, &mut input, room, pair.now, 1),
            Ok((Admission::Refused(error), None))
        );
        assert!(input.is_none());
        assert!(store.quiescent());
        assert!(frames.take_frame_stream_event().is_some());
        assert!(frames.take_frame_stream_event().is_none());
    }
}

#[test]
fn last_byte_authority_and_both_deadlines_each_gate_publication() {
    for (failure, reason, expired) in [
        (Error::Malformed, ContentReason::Malformed, false),
        (Error::AllocationLost, ContentReason::Revoked, false),
        (Error::Timeout, ContentReason::Timeout, false),
        (Error::Timeout, ContentReason::Timeout, true),
    ] {
        let (mut frames, mut store) = stores();
        open(&mut frames);
        upload(&mut store, 1);
        let mut pair = Pair::new();
        let mut input = Some(frame(&pair, 2));
        let mut lane = PanelFrameLane::new(pair.lane, key()).unwrap();
        let (_, request) = lane
            .admit(&mut frames, &mut store, &mut input, 6, pair.now, 1)
            .unwrap();
        send(&mut pair.tx, request.unwrap(), &[255; 7]);
        assert_eq!(
            lane.turn(&mut frames, &mut store, pair.now, 2, || Some(key())),
            Ok(Step::Progress)
        );
        let mut at = pair.now;
        if failure == Error::Timeout && !expired {
            at += Duration::from_secs(3);
        } else {
            pair.tx
                .write_all(&[if failure == Error::Malformed { 0 } else { 255 }])
                .unwrap();
        }
        let mut checked = false;
        let tick = if expired { 20_000 } else { 3 };
        assert_eq!(
            lane.turn(&mut frames, &mut store, at, tick, || {
                if checked && failure == Error::AllocationLost {
                    return None;
                }
                checked = true;
                Some(key())
            }),
            Err(failure)
        );
        status(&mut store, 2, 3, reason);
        assert!(frames.ready_frame_commit().is_none());
        assert!(
            frames
                .transfer_frame_event_at(&mut store, tick, |_| Ok(()))
                .unwrap()
        );
        assert!(
            !frames
                .transfer_frame_event_at(&mut store, tick, |_| Ok(()))
                .unwrap()
        );
        assert_eq!(store.reserved_retiring(), 0);
        assert!(store.lease(grant(), resource_id(1)).is_ok());
        assert!(store.lease(grant(), resource_id(2)).is_err());
        assert_eq!(store.usage().resident, 8);
    }
}

#[test]
fn exact_resource_owner_is_required_even_during_revocation() {
    let (mut frames, mut store) = stores();
    open(&mut frames);
    let mut pair = Pair::new();
    let mut input = Some(frame(&pair, 1));
    let mut lane = PanelFrameLane::new(pair.lane, key()).unwrap();
    let (_, request) = lane
        .admit(&mut frames, &mut store, &mut input, 6, pair.now, 1)
        .unwrap();
    send(&mut pair.tx, request.unwrap(), &[23; 8]);
    let (_, mut other) = stores();
    let mut other_lane = Pair::new();
    other_lane.start(&mut other, 1).unwrap();
    assert_eq!(
        lane.turn(&mut frames, &mut other, pair.now, 2, || Some(key())),
        Err(Error::Stale)
    );
    assert_eq!(other.usage().staging, 8);
    assert_eq!(store.usage().staging, 8);
    frames.revoke();
    store.revoke();
    assert_eq!(
        lane.turn(&mut frames, &mut store, pair.now, 3, || panic!("revoked")),
        Err(Error::Stale)
    );
    status(&mut store, 1, 3, ContentReason::Revoked);
    assert!(store.quiescent());
    assert_eq!(store.usage().backing, 0);
    assert!(frames.ready_frame_commit().is_none());
    assert_eq!(other.usage().staging, 8);
    drop(other_lane);
    other.collect();
    status(&mut other, 1, 3, ContentReason::Incomplete);
}

#[test]
fn a_revoked_candidate_store_cannot_stop_another_stores_copy() {
    let (mut frames, mut store) = stores();
    open(&mut frames);
    let mut pair = Pair::new();
    let mut input = Some(frame(&pair, 1));
    let mut lane = PanelFrameLane::new(pair.lane, key()).unwrap();
    let (_, request) = lane
        .admit(&mut frames, &mut store, &mut input, 6, pair.now, 1)
        .unwrap();
    send(&mut pair.tx, request.unwrap(), &[23; 8]);
    let (mut other, _) = stores();
    other.revoke();
    assert_eq!(
        lane.turn(&mut other, &mut store, pair.now, 2, || None),
        Err(Error::Stale)
    );
    assert_eq!(store.usage().staging, 8);
    assert!(store.take_event().is_none());
    assert_eq!(
        lane.turn(&mut frames, &mut store, pair.now, 2, || Some(key())),
        Ok(Step::Complete)
    );
    status(&mut store, 1, 2, ContentReason::None);
    let (_, wrong) = stores();
    assert_eq!(
        frames.finish_frame_commit(output(), 1, Some(context(&[allocation()])), &wrong, 3),
        Err(Error::Stale)
    );
    assert_eq!(frames.ready_frame_commit(), Some((output(), 1)));
    frames
        .finish_frame_commit(output(), 1, Some(context(&[allocation()])), &store, 3)
        .unwrap();
}

#[test]
fn a_regressed_clock_closes_admission_and_settles_the_pending_copy_once() {
    let (mut frames, mut store) = stores();
    open(&mut frames);
    let pair = Pair::new();
    let mut input = Some(frame(&pair, 1));
    let mut lane = PanelFrameLane::new(pair.lane, key()).unwrap();
    assert_eq!(
        lane.admit(&mut frames, &mut store, &mut input, 6, pair.now, 1)
            .unwrap()
            .0,
        Admission::Accepted
    );
    assert_eq!(
        lane.turn(&mut frames, &mut store, pair.now, 0, || panic!(
            "clock poisoned"
        )),
        Err(Error::ClockRegression)
    );
    assert_eq!(store.usage().staging, 0);
    status(&mut store, 1, 3, ContentReason::Malformed);
    assert_eq!(
        lane.turn(&mut frames, &mut store, pair.now, 2, || None),
        Err(Error::Stale)
    );
    // The close precedes the reserved outcome in the shared FIFO.
    assert!(matches!(
        frames.take_frame_stream_event().unwrap().record,
        ContentFrameStreamRecord::Closed(c) if c.key == key() && c.reason == ContentReason::Malformed
    ));
    assert_eq!(
        frames.transfer_frame_event_at(&mut store, 2, |_| Err(Error::Budget)),
        Err(Error::Budget)
    );
    assert!(
        frames
            .transfer_frame_event_at(&mut store, 2, |event| {
                assert!(
                    matches!(&event.record, ShellContentRecord::CandidateOutcome(r)
            if r.kind == 3 && r.reason == ContentReason::Malformed as u16)
                );
                Ok(())
            })
            .unwrap()
    );
    assert!(
        !frames
            .transfer_frame_event_at(&mut store, 2, |_| Ok(()))
            .unwrap()
    );
    assert!(frames.take_frame_stream_event().is_none());
    assert!(frames.quiescent());
    assert!(store.quiescent());
}
