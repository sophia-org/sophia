//! Private component bridge. The test supplies the allocation owner. The CPU
//! store, candidate, submitted render bundle and last-reader release are real.
use super::*;
use image_budget::ImageBudget;
use private_transfer::{Failure, Grant, Input, Offer, Receiver, Request, Scope, Step, Target};
use std::io::{self, IoSliceMut, Read, Write};
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

const SCOPE: Scope = Scope {
    connection: 7,
    grant: 9,
    channel: 3,
    target: Target::Component(SurfaceId::new(1, 1)),
};

struct Source(UnixStream);
impl Input for Source {
    fn try_receive(&mut self, spans: &mut [IoSliceMut<'_>]) -> io::Result<usize> {
        self.0.read_vectored(spans)
    }
}

struct Pair {
    now: Instant,
    lane: PanelReceiver<Source>,
    tx: UnixStream,
    budget: ImageBudget,
    destinations: Vec<usize>,
}

impl Pair {
    fn new() -> Self {
        let (tx, rx) = UnixStream::pair().unwrap();
        rx.set_nonblocking(true).unwrap();
        let budget = ImageBudget::new(64 * 1024);
        let mut destinations = Vec::new();
        let receiver = Receiver::supplied(
            Source(rx),
            Grant {
                scope: SCOPE,
                max_width: 2,
                max_height: 1,
                capacity: 8,
                queue_bytes: 1024,
            },
            &budget,
            |bytes| {
                destinations.push(bytes.as_ptr() as usize);
                bytes.len()
            },
            || {},
        )
        .unwrap();
        Self {
            lane: PanelReceiver::new(receiver, SCOPE, EngineInstance::next().unwrap()).unwrap(),
            now: Instant::now(),
            tx,
            budget,
            destinations,
        }
    }

    fn upload(&self, id: u64) -> PanelUpload {
        PanelUpload {
            description: resource_begin(id),
            transaction: tx(100 + id),
            transfer: 5 + id,
            offer: Offer {
                layout: WindowImageLayout {
                    frame: id,
                    size: Size {
                        width: 2,
                        height: 1,
                    },
                    stride: 8,
                    format: 1,
                },
                damage: Rect {
                    x: 0,
                    y: 0,
                    width: 2,
                    height: 1,
                },
                deadline: self.now + Duration::from_secs(2),
            },
        }
    }

    fn start(&mut self, store: &mut ContentResourceStore, id: u64) -> Result<Request, Failure> {
        self.lane.start(store, self.upload(id), self.now, 0)
    }

    fn write(&mut self, request: Request, bytes: &[u8]) {
        self.tx.write_all(&request.frame.to_le_bytes()).unwrap();
        self.tx
            .write_all(&(request.bytes as u64).to_le_bytes())
            .unwrap();
        self.tx.write_all(bytes).unwrap();
    }

    fn complete(&mut self, store: &mut ContentResourceStore, id: u64, bytes: [u8; 8]) {
        let request = self.start(store, id).unwrap();
        self.write(request, &bytes);
        assert_eq!(self.lane.read(store, SCOPE, self.now), Ok(Step::Complete));
        assert!(store.lease(grant(), resource_id(id)).is_err());
        assert!(store.take_event().is_none());
        assert_eq!(self.lane.publish(store, SCOPE), Ok(Step::Complete));
        status(store, id, 2, ContentReason::None);
    }
}

fn status(store: &mut ContentResourceStore, id: u64, value: u16, reason: ContentReason) {
    let event = store.take_event().unwrap();
    assert_eq!(event.transaction, tx(100 + id));
    assert!(matches!(event.record, ShellContentRecord::ResourceStatus(s)
        if s.status==value && s.reason==reason as u16 && s.grant==grant() && s.resource==resource_id(id)
        && s.admitted_bytes==if value==2 {8} else {0}));
    assert!(store.take_event().is_none());
}

#[test]
fn submitted_pixels_are_the_prepared_bytes_through_last_cpu_reader() {
    let (mut candidates, mut store) = stores();
    let mut pair = Pair::new();
    let bytes = [0, 0, 255, 255, 0, 128, 0, 128];
    pair.complete(&mut store, 1, bytes);
    assemble(&mut candidates, &store, 1, &[allocation()]);
    let render = candidates.begin_submission(output(), 1, 4).unwrap();
    let resource = render.resource(resource_id(1)).unwrap();
    let pixels = resource.cpu_bytes().unwrap();
    assert_eq!(pixels, bytes);
    assert!(pair.destinations.contains(&(pixels.as_ptr() as usize)));
    let held = resource.clone().into_cpu().ok().unwrap();
    assert!(!held.opaque());
    candidates.prepared(output(), 1, 20, 30, 5).unwrap();
    store
        .retire(
            tx(20),
            &ContentResourceRetire {
                grant: grant(),
                resource: resource_id(1),
            },
        )
        .unwrap();
    drop(render);
    candidates.presented(output(), 1, 40, 20, 30).unwrap();
    pair.complete(&mut store, 2, [255; 8]);
    assert!(
        store
            .lease(grant(), resource_id(2))
            .unwrap()
            .into_cpu()
            .ok()
            .unwrap()
            .opaque()
    );
    assert_eq!(pair.start(&mut store, 3), Err(Failure::Busy));
    assert_eq!(store.usage().staging, 0);
    assert_eq!(held.bytes(), bytes);
    drop(held);
    store.collect();
    assert!(
        matches!(store.take_event().unwrap().record,ShellContentRecord::ResourceReleased(r) if r.resource==resource_id(1))
    );
    // Until the release actually enters the journal the store owns the reader.
    assert_eq!(pair.start(&mut store, 3), Err(Failure::Busy));
    store.confirm_isb_release(resource_id(1)).unwrap();
    pair.complete(&mut store, 3, [17; 8]);
    let third = store.lease(grant(), resource_id(3)).unwrap();
    assert_eq!(third.cpu_bytes().unwrap(), [17; 8]);
    let budget = pair.budget.clone();
    store.revoke();
    drop(pair);
    assert_eq!(budget.used(), 8192);
    assert_eq!(third.cpu_bytes().unwrap(), [17; 8]);
    drop(third);
    store.collect();
    assert_eq!(budget.used(), 0);
    assert!(store.quiescent());
}

#[test]
fn same_length_and_same_id_are_insufficient_to_take_a_reservation() {
    let (_, mut store) = stores();
    let mut pair = Pair::new();
    let mut upload = pair.upload(1);
    upload.description.width_px = 1;
    upload.description.height_px = 2;
    assert_eq!(
        pair.lane.start(&mut store, upload, pair.now, 0),
        Err(Failure::Invalid)
    );
    let request = pair.start(&mut store, 1).unwrap();
    let mut alternate = Some(Err(ContentStoreError::Malformed));
    assert_eq!(
        store.complete_isb(grant(), resource_id(1), &mut alternate, 0),
        Err(ContentStoreError::Stale)
    );
    assert!(alternate.is_some());
    let (_, mut other) = stores();
    let mut neighbor = Pair::new();
    neighbor.start(&mut other, 1).unwrap();
    pair.write(request, &[33; 8]);
    assert_eq!(
        pair.lane.read(&mut other, SCOPE, pair.now),
        Err(Failure::Stale)
    );
    assert_eq!(other.usage().staging, 8);
    assert_eq!(
        pair.lane.read(&mut store, SCOPE, pair.now),
        Ok(Step::Complete)
    );
    assert_eq!(pair.lane.publish(&mut store, SCOPE), Ok(Step::Complete));
    status(&mut store, 1, 2, ContentReason::None);
    drop(neighbor);
    other.collect();
    other.collect();
    status(&mut other, 1, 3, ContentReason::Incomplete);
    assert!(other.quiescent());
}

#[test]
fn late_owner_drains_complete_pixels_but_expires_a_short_producer() {
    for complete in [true, false] {
        let (_, mut store) = stores();
        let mut pair = Pair::new();
        let req = pair.start(&mut store, 1).unwrap();
        pair.write(req, if complete { &[255; 8] } else { &[255; 7] });
        store.expire(20_000).unwrap();
        let end = pair
            .lane
            .read(&mut store, SCOPE, pair.now + Duration::from_secs(20));
        if complete {
            assert_eq!(end, Ok(Step::Complete));
            assert_eq!(pair.lane.publish(&mut store, SCOPE), Ok(Step::Complete));
            status(&mut store, 1, 2, ContentReason::None);
        } else {
            assert_eq!(end, Err(Failure::Deadline));
            status(&mut store, 1, 3, ContentReason::Timeout);
            assert!(store.quiescent());
        }
    }
}

#[test]
fn last_alpha_byte_and_current_authority_both_precede_acceptance() {
    for revoke in [true, false] {
        let (_, mut store) = stores();
        let mut pair = Pair::new();
        let req = pair.start(&mut store, 1).unwrap();
        pair.write(req, &[255; 7]);
        assert_eq!(
            pair.lane.read(&mut store, SCOPE, pair.now),
            Ok(Step::Progress)
        );
        assert!(store.take_event().is_none());
        assert!(store.lease(grant(), resource_id(1)).is_err());
        if revoke {
            store.revoke();
        }
        pair.tx.write_all(&[if revoke { 255 } else { 0 }]).unwrap();
        let result = pair.lane.read(&mut store, SCOPE, pair.now);
        if revoke {
            assert_eq!(result, Err(Failure::Stale));
            status(&mut store, 1, 3, ContentReason::Revoked);
        } else {
            assert_eq!(result, Err(Failure::Format));
            status(&mut store, 1, 3, ContentReason::Malformed);
        }
        assert!(store.quiescent());
        assert_eq!(store.usage().backing, 0);
    }
}

#[test]
fn revoke_after_the_last_byte_never_exposes_pixels() {
    let (_, mut store) = stores();
    let mut pair = Pair::new();
    let req = pair.start(&mut store, 1).unwrap();
    pair.write(req, &[255; 8]);
    assert_eq!(
        pair.lane.read(&mut store, SCOPE, pair.now),
        Ok(Step::Complete)
    );
    assert!(store.take_event().is_none());
    store.revoke();
    assert_eq!(pair.lane.publish(&mut store, SCOPE), Err(Failure::Stale));
    status(&mut store, 1, 3, ContentReason::Revoked);
    assert!(store.quiescent());
    assert!(store.lease(grant(), resource_id(1)).is_err());
}

#[cfg(all(
    feature = "experimental-panel-transfer",
    feature = "experimental-native-frame-transaction"
))]
#[path = "panel_frame.rs"]
mod frames;

#[test]
fn cancelled_successors_reuse_only_the_released_panel_destination() {
    let (_, mut store) = stores();
    let mut pair = Pair::new();
    pair.complete(&mut store, 1, [11; 8]);
    let shown = store.lease(grant(), resource_id(1)).unwrap();
    let charged = pair.budget.used();
    pair.complete(&mut store, 2, [22; 8]);
    let spare = store
        .lease(grant(), resource_id(2))
        .unwrap()
        .cpu_bytes()
        .unwrap()
        .as_ptr();
    for id in 2..=4 {
        let reader = store.lease(grant(), resource_id(id)).unwrap();
        assert_eq!(reader.cpu_bytes().unwrap().as_ptr(), spare);
        store
            .retire(
                tx(200 + id),
                &ContentResourceRetire {
                    grant: grant(),
                    resource: resource_id(id),
                },
            )
            .unwrap();
        assert_eq!(pair.start(&mut store, id + 1), Err(Failure::Busy));
        assert!(store.take_event().is_none());
        drop(reader);
        store.collect();
        let release = store.take_event().unwrap();
        assert_eq!(release.transaction, tx(200 + id));
        assert!(
            matches!(release.record, ShellContentRecord::ResourceReleased(r)
            if r.resource == resource_id(id))
        );
        // A release queued for the journal still owns its reader.
        assert_eq!(pair.start(&mut store, id + 1), Err(Failure::Busy));
        store.confirm_isb_release(resource_id(id)).unwrap();
        let mut upload = pair.upload(id + 1);
        upload.offer.damage.width = 1;
        let request = pair.lane.start(&mut store, upload, pair.now, 0).unwrap();
        assert_eq!(request.bytes, 8);
        pair.write(request, &[(id + 1) as u8; 8]);
        assert_eq!(
            pair.lane.read(&mut store, SCOPE, pair.now),
            Ok(Step::Complete)
        );
        assert_eq!(pair.lane.publish(&mut store, SCOPE), Ok(Step::Complete));
        status(&mut store, id + 1, 2, ContentReason::None);
        assert_eq!(shown.cpu_bytes().unwrap(), [11; 8]);
        assert_eq!(pair.budget.used(), charged);
    }
    let latest = store.lease(grant(), resource_id(5)).unwrap();
    assert_eq!(latest.cpu_bytes().unwrap(), [5; 8]);
    assert_eq!(latest.cpu_bytes().unwrap().as_ptr(), spare);
    assert_eq!(pair.start(&mut store, 6), Err(Failure::Busy));
    drop(shown);
    store
        .retire(
            tx(300),
            &ContentResourceRetire {
                grant: grant(),
                resource: resource_id(1),
            },
        )
        .unwrap();
    assert!(matches!(store.take_event().unwrap().record,
        ShellContentRecord::ResourceReleased(r) if r.resource == resource_id(1)));
    store.confirm_isb_release(resource_id(1)).unwrap();
    pair.complete(&mut store, 6, [6; 8]);
    assert_eq!(latest.cpu_bytes().unwrap(), [5; 8]);
}
