//! The software target has no GPU source. Admission retains the actual store
//! lease, while lowering skips the unavailable image. No pixel claim.
use super::*;
use sophia_backend_live::{LiveShellContentLayer, session_content_fixture::SessionContentFixture};
use sophia_protocol::{ContentLimits, ContentResourceRetire, ShellContentRecord};
use sophia_runtime::ContentResourceStore;

#[test]
fn cover_releases_retained_sheet() {
    exercise(false, false);
}

#[test]
fn cover_preserves_independent_sheet_reader() {
    exercise(true, false);
}

#[test]
fn cover_before_completion_keeps_reader_until_late_flip() {
    exercise(true, true);
}

fn exercise(hold_reader: bool, late_flip: bool) {
    let output = HeadlessOutput::deterministic();
    let mut backend = SessionContentFixture::new(&[output]).unwrap();
    let mut opening = None;
    LiveContentSession::new(true, true, Some(24))
        .resolve_sheet(&mut opening, request(), &[output])
        .unwrap();
    let placement = opening.unwrap().snapshot;
    let grant = request().1.grant;
    let mut store = ContentResourceStore::new(ContentLimits::prototype(grant)).unwrap();
    let wake = sophia_wake::Wake::new().unwrap();
    let key = store.fixture_sheet_copy(&placement, wake.notifier());
    let resource = sophia_protocol::ContentResourceId {
        id: 1,
        generation: 1,
    };
    let lease = store.lease(grant, resource).unwrap();
    assert!(lease.is_panel_sheet() && key.matches(&lease) && lease.cpu_bytes().is_none());
    let reader = hold_reader.then(|| lease.clone());
    let p = placement.pixel;
    let size = Size {
        width: p.width.try_into().unwrap(),
        height: p.height.try_into().unwrap(),
    };
    let frame = LiveShellContentFrame {
        output: output.id,
        content_output: placement.output,
        grant,
        candidate_generation: 1,
        interaction_generation: 1,
        targets: vec![],
        popouts: vec![],
        allocations: vec![(placement.allocation, placement.logical, p)],
        images: vec![CompositorContentImage {
            node: CompositorNodeId::ShellContent {
                grant,
                output: output.id,
                candidate: 1,
                surface: 0,
                placement: 0,
            },
            generation: 1,
            output_size_px: output.size,
            geometry_px: Rect {
                x: p.x,
                y: p.y,
                width: size.width,
                height: size.height,
            },
            size_px: size,
            stride: p.width * 4,
            format: u32::from_le_bytes(*b"AR24"),
            resource: lease.into(),
        }],
    };
    assert!(backend.admit(frame, LiveShellContentLayer::Shell).unwrap());
    backend.simulate_submit(output.id);
    if !late_flip {
        backend.simulate_completion(output.id);
    }
    let tx = TransactionId::from_raw(2);
    store
        .retire(tx, &ContentResourceRetire { grant, resource })
        .unwrap();
    assert!(store.pending_event().is_none() && store.usage().retiring > 0);
    assert!(!wake.wait(Some(Instant::now())).unwrap());
    backend.queue_lock(Some(sophia_engine::SessionLockCover::fill(
        sophia_engine::SessionLockEpoch::from_raw(1).unwrap(),
        sophia_engine::CompositorRgb8 {
            red: 0,
            green: 0,
            blue: 0,
        },
    )));
    if let Some(reader) = reader {
        store.collect();
        assert!(key.matches(&reader) && store.pending_event().is_none());
        assert!(!wake.wait(Some(Instant::now())).unwrap());
        if late_flip {
            backend.simulate_completion(output.id);
            store.collect();
            assert!(store.pending_event().is_none());
            assert!(!wake.wait(Some(Instant::now())).unwrap());
            assert!(backend.retry().unwrap());
        }
        drop(reader);
    }
    // Before submitting the cover, the store alone must own the lease.
    assert!(wake.wait(Some(Instant::now())).unwrap());
    store.collect();
    let event = store.take_event().expect("cover must drop retained sheet");
    assert_eq!(event.transaction, tx);
    let ShellContentRecord::ResourceReleased(release) = event.record else {
        panic!("expected ResourceReleased");
    };
    assert_eq!(
        (release.grant, release.resource, release.reason),
        (grant, resource, 0)
    );
    assert!(key.alive());
    store.confirm_isb_release(resource).unwrap();
    assert!(!key.alive());
    assert_eq!(store.usage().backing, 0);
    backend.simulate_submit(output.id);
    backend.simulate_completion(output.id);
    backend.queue_lock(None);
    backend.simulate_submit(output.id);
    backend.simulate_completion(output.id);
    store.collect();
    assert!(store.pending_event().is_none());
    backend.teardown();
}
