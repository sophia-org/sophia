//! Supply grants and their removal. The loan, journal, file, receiver,
//! helper, image leases and source accounting are real.
use super::*;
use crate::{ContentAllocationSnapshot, ContentAllocationStore};
use sophia_protocol::{ContentAllocationId, ContentLogicalRect, ContentOutputId, ContentPixelRect};

fn child(id: u64) -> ContentAllocationSnapshot {
    ContentAllocationSnapshot {
        native_opening: None,
        output: ContentOutputId {
            id: 21,
            generation: 5,
        },
        allocation: ContentAllocationId { id, generation: 4 },
        scale_generation: 5,
        scale_numerator: 1,
        scale_denominator: 1,
        role: 2,
        edge: 1,
        margins: Default::default(),
        logical: ContentLogicalRect {
            x: 0,
            y: 24,
            width: 960,
            height: 24,
        },
        pixel: ContentPixelRect {
            x: 0,
            y: 24,
            width: 960,
            height: 24,
        },
        parent: ContentAllocationId {
            id: 11,
            generation: 4,
        },
        anchor_parent_rect: ContentPixelRect {
            x: 0,
            y: 0,
            width: 8,
            height: 8,
        },
        allowed_reservation_extent: 0,
    }
}

fn discover(t: &mut Trial, expected: Option<u64>) {
    t.client.read(t.file, 0, 136).unwrap();
    let Reply::Read(b) = t.f.reply(&mut t.client) else {
        panic!("discovery")
    };
    assert_eq!(&b[..4], b"SP1D");
    assert_eq!(&b[40..48], &11u64.to_le_bytes());
    if let Some(id) = expected {
        assert_eq!(b.len(), 136);
        assert_eq!(&b[88..96], &id.to_le_bytes());
        assert_eq!(&b[120..128], &960u64.to_le_bytes());
    } else {
        assert_eq!(b.len(), 88);
    }
}

fn submit(t: &mut Trial, n: u64, id: u64) {
    let mut packet = first();
    packet[..4].copy_from_slice(b"SP1O");
    for offset in [32, 40] {
        packet[offset..offset + 8].copy_from_slice(&n.to_le_bytes());
    }
    packet[56..64].copy_from_slice(&id.to_le_bytes());
    for (offset, v) in [(96, 960u32), (104, 3840), (120, 960)] {
        packet[offset..offset + 4].copy_from_slice(&v.to_le_bytes());
    }
    t.client.write(t.file, 0, &packet).unwrap();
    assert!(matches!(t.f.reply(&mut t.client), Reply::Write(128)));
}

#[test]
#[ignore = "requires the installed intake helper in an isolated Linux root"]
fn paired_dismissal_settles_only_the_old_popout_loan() {
    let _slot = resident_test_slot();
    let accounts = PanelBudget {
        bytes: ImageBudget::new(5 * 188416),
        sources: ImageBudget::new(1),
    };
    let mut t = Trial::with_profile(&accounts, 24, true);
    t.visit(1, Case::Accept);
    let empty = ContentAllocationStore::new(ContentLimits::prototype(GRANT)).unwrap();
    // Invalidate before discovery, before issue and after issue respectively.
    for n in 2..=4 {
        let id = 10 + n;
        t.f.wire.export_mut().bind_popout(child(id));
        if n == 2 {
            t.f.wire.export_mut().withdraw_popout(&empty);
        }
        discover(&mut t, Some(id));
        submit(&mut t, n, id);
        if n == 4 {
            assert_eq!(
                t.f.visit(TOPOLOGY, Instant::now()),
                Ok(Some(Step::Progress))
            );
            let q = t.event(96);
            assert_eq!(&q[..4], b"SP1Q");
            assert_eq!(&q[40..48], &n.to_le_bytes());
            assert_eq!(&q[80..88], &92160u64.to_le_bytes());
        }
        if n != 2 {
            t.f.wire.export_mut().withdraw_popout(&empty);
        }
        discover(&mut t, None);
        let end = Instant::now() + Duration::from_secs(2);
        loop {
            assert!(Instant::now() < end);
            match t.f.visit(TOPOLOGY, Instant::now()).unwrap() {
                None => break,
                Some(Step::Waiting) if n == 4 => std::thread::yield_now(),
                step => panic!("unexpected settlement {step:?}"),
            }
        }
        t.terminal(n, ContentReason::Cancelled);
        assert!(
            t.f.store
                .as_mut()
                .unwrap()
                .lease(GRANT, resource(n))
                .is_err()
        );
        pixels::check_pixels(1, t.height, t.last.as_ref().unwrap().1.cpu_bytes().unwrap()).unwrap();
    }
    t.visit(5, Case::Accept);
    t.finish(&accounts, 13);
}
