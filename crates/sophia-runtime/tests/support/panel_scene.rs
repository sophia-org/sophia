//! Two real panel renders per output. Only the login authority, facts,
//! allocation, permit owner, candidate commands and completion are supplied.
//! The file server, credit, pixel receiver, CPU store and render bundle run.
use super::*;
use crate::{
    ContentAllocationSnapshot, ContentCandidateContext, ContentCandidateStore,
    ContentCpuResourceLease, ContentResourceStore,
};
use sophia_protocol::*;
#[test]
#[ignore = "requires SOPHIA_RENDER_PEER, an offline scene peer"]
fn rendered_panel_enters_the_cpu_store_before_its_9p_status() {
    let _resident_slot = resident_test_slot();
    use std::os::fd::OwnedFd;
    use std::process::{Command, Stdio};
    let program = std::env::var_os("SOPHIA_RENDER_PEER").unwrap();
    let reference = Command::new(&program)
        .env_clear()
        .arg("--reference")
        .output()
        .unwrap();
    assert!(
        reference.status.success(),
        "{}",
        String::from_utf8_lossy(&reference.stderr)
    );
    let bytes = reference.stdout;
    let pair = (1920 + 2560) * 24 * 4;
    assert_eq!(bytes.len(), 2 * pair);
    let (mut f, peer) = Fixture::new(560);
    f.store = Some(ContentResourceStore::new(ContentLimits::prototype(GRANT)).unwrap());
    let (rx, tx) = UnixStream::pair().unwrap();
    let mut socket = Some(rx);
    let mut child = Child(
        Command::new(program)
            .env_clear()
            .arg("--store")
            .stdin(Stdio::from(OwnedFd::from(peer)))
            .stdout(Stdio::from(OwnedFd::from(tx)))
            .spawn()
            .unwrap(),
    );
    let mut offset = 0;
    let mut candidates = ContentCandidateStore::new(ContentLimits::prototype(GRANT)).unwrap();
    let mut readers: Vec<ContentCpuResourceLease> = Vec::new();
    let deadline = Instant::now() + WAIT;
    let mut closed = false;
    loop {
        assert!(
            Instant::now() < deadline,
            "stored {} pictures",
            readers.len()
        );
        if !closed {
            let prev = f.wire.export().journal().size();
            match f.wire.turn() {
                Ok(()) => {}
                Err(ShellTransportError::NotConnected) => closed = true,
                Err(e) => panic!("{e:?}"),
            }
            f.wire.wake_if_journal_advanced(prev);
            if !closed && f.wire.export().attached() {
                if let Some(rx) = socket.take() {
                    f.select();
                    f.grant(rx).unwrap();
                }
                if f.wire.export().disclose_transfer()
                    && f.visit(TOPOLOGY, Instant::now()).unwrap() == Some(Step::Complete)
                {
                    let n = readers.len();
                    let id = ContentResourceId {
                        id: 9 + (n % 2) as u64,
                        generation: (n / 2 + 1) as u64,
                    };
                    let store = f.store.as_mut().unwrap();
                    let resource = submit(&mut candidates, store, n, id);
                    let cpu = store.lease(GRANT, id).unwrap();
                    assert_eq!(cpu.cpu_bytes().unwrap().as_ptr(), resource.bytes().as_ptr());
                    let len = site(n % 2).size.width as usize * 24 * 4;
                    assert_eq!(resource.description().resource, id);
                    assert_eq!(resource.bytes().len(), len);
                    assert!(resource.pixel_version().is_some());
                    assert_eq!(
                        resource
                            .bytes()
                            .iter()
                            .zip(&bytes[offset..offset + len])
                            .filter(|(a, b)| a != b)
                            .count(),
                        0,
                        "picture {n}"
                    );
                    assert!(
                        resource
                            .bytes()
                            .as_chunks::<4>()
                            .0
                            .iter()
                            .any(|p| p != &resource.bytes()[..4])
                    );
                    if n >= 2 {
                        let previous = &readers[n - 2];
                        assert_ne!(previous.pixel_version(), resource.pixel_version());
                        assert_ne!(previous.bytes().as_ptr(), resource.bytes().as_ptr());
                        assert!(
                            previous.bytes() != resource.bytes(),
                            "the clock did not change"
                        );
                    }
                    assert!(store.take_event().is_none(), "a second status was queued");
                    offset += len;
                    readers.push(resource);
                }
            }
        }
        if let Some(status) = child.0.try_wait().unwrap() {
            assert!(
                status.success(),
                "{status:?} after {} pictures",
                readers.len()
            );
            break;
        }
        std::thread::yield_now();
    }
    assert_eq!(readers.len(), 4);
    assert_eq!(offset, bytes.len());
    assert_eq!(f.wire.export().journal().size(), 4 * 280);
    assert_eq!(f.wire.export().journal().records(), 0);
    assert!(!f.wire.export().disclose_transfer());
    let store = f.store.as_mut().unwrap();
    store.revoke();
    assert_eq!(store.usage().resident, bytes.len() as u64);
    assert_eq!(readers[0].bytes(), &bytes[..1920 * 24 * 4]);
    drop(readers);
    store.collect();
    assert!(store.quiescent());
    #[cfg(feature = "experimental-resident-transfer")]
    f.budget.check_disposals();
    assert_eq!(f.budget.used(), 0);
}

// The test owner supplies the ordinary permit and candidate. Reading the
// submitted bundle exercises the same lease type as the display backend.
fn submit(
    candidates: &mut ContentCandidateStore,
    store: &ContentResourceStore,
    n: usize,
    resource: ContentResourceId,
) -> ContentCpuResourceLease {
    let s = site(n % 2);
    let output = ContentOutputId {
        id: s.output[0],
        generation: s.output[1],
    };
    let allocation = ContentAllocationId {
        id: s.allocation[0],
        generation: s.allocation[1],
    };
    let width = s.size.width as u32;
    let height = s.size.height as u32;
    let allocations = [ContentAllocationSnapshot {
        native_opening: None,
        output,
        allocation,
        scale_generation: 1,
        scale_numerator: 1,
        scale_denominator: 1,
        role: 1,
        edge: 1,
        margins: ContentMargins::default(),
        logical: ContentLogicalRect {
            x: 0,
            y: 0,
            width,
            height,
        },
        pixel: ContentPixelRect {
            x: 0,
            y: 0,
            width,
            height,
        },
        parent: ContentAllocationId::default(),
        anchor_parent_rect: ContentPixelRect::default(),
        allowed_reservation_extent: height,
    }];
    submit_bound(candidates, store, n, resource, &allocations[0])
}

pub(super) fn submit_bound(
    candidates: &mut ContentCandidateStore,
    store: &ContentResourceStore,
    n: usize,
    resource: ContentResourceId,
    snapshot: &ContentAllocationSnapshot,
) -> ContentCpuResourceLease {
    let allocation = snapshot.allocation;
    let output = snapshot.output;
    let height = snapshot.pixel.height;
    let allocations = std::slice::from_ref(snapshot);
    let generation = n as u64 + 1;
    let tx = |i| TransactionId::from_raw(100 + 10 * generation + i);
    candidates
        .grant_permit(tx(1), output, generation, generation, generation)
        .unwrap();
    candidates
        .begin(
            tx(2),
            ContentCandidateBegin {
                grant: GRANT,
                candidate_generation: generation,
                output,
                facts_generation: TOPOLOGY,
                pacing_permit: generation,
                interaction_generation: 1,
                surface_count: 1,
                placement_count: 1,
                target_count: 0,
            },
            generation,
        )
        .unwrap();
    candidates
        .chunk(
            tx(3),
            ContentCandidateChunk {
                grant: GRANT,
                candidate_generation: generation,
                chunk_ordinal: 0,
                surfaces: vec![ContentSurface {
                    allocation,
                    scale_generation: snapshot.scale_generation,
                    role: 1,
                    edge: 1,
                    margins: ContentMargins::default(),
                    reservation_extent: height,
                    parent_surface_index: u16::MAX,
                    anchor_parent_rect: ContentPixelRect::default(),
                }],
                placements: vec![ContentPlacement {
                    resource,
                    surface_index: 0,
                    destination_x_px: 0,
                    destination_y_px: 0,
                }],
                targets: vec![],
            },
            generation,
        )
        .unwrap();
    candidates
        .end(
            tx(4),
            ContentCandidateEnd {
                grant: GRANT,
                candidate_generation: generation,
                surface_count: 1,
                placement_count: 1,
                target_count: 0,
            },
            ContentCandidateContext {
                output,
                facts_generation: TOPOLOGY,
                interaction_generation: 1,
                allocations,
            },
            store,
            generation,
        )
        .unwrap();
    let bundle = candidates
        .begin_submission(output, generation, generation)
        .unwrap();
    let pixels = bundle
        .resource(resource)
        .unwrap()
        .clone()
        .into_cpu()
        .ok()
        .unwrap();
    candidates
        .prepared(output, generation, generation, generation, generation)
        .unwrap();
    candidates
        .presented(output, generation, generation, generation, generation)
        .unwrap();
    while candidates.take_event().is_some() {}
    pixels
}
