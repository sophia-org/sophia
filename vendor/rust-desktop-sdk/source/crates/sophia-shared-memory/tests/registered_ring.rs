//! Exercise the same handoff and reuse contract on both kernel backends.
#![cfg(any(target_os = "macos", target_os = "linux"))]
use sophia_shared_memory::{Error, Layout, ProducerRing, RingReader, SnapshotPool};

fn register(ring: &mut ProducerRing, layout: Layout) -> RingReader {
    #[cfg(target_os = "linux")]
    {
        let registration = ring.reader().unwrap();
        let fd = registration.descriptor().try_clone_to_owned().unwrap();
        RingReader::import(fd, layout, 41).unwrap()
    }
    #[cfg(target_os = "macos")]
    {
        let entry = ring.mach_entry().unwrap();
        assert!(matches!(ring.mach_entry(), Err(Error::Busy)));
        // SAFETY: the same test owns the live read-only entry on both calls.
        #[allow(unsafe_code)]
        unsafe {
            assert!(matches!(
                RingReader::import_mach(entry.as_raw_port(), layout, 0),
                Err(Error::Invalid)
            ));
            RingReader::import_mach(entry.as_raw_port(), layout, 41).unwrap()
        }
    }
}

#[test]
fn signed_off_slots_can_change_while_the_private_frame_survives() {
    let layout = Layout::new(2, 640 * 360 * 4).unwrap();
    let mut ring = ProducerRing::new(layout, 41).unwrap();
    let mut reader = register(&mut ring, layout);
    assert!(matches!(ring.reader(), Err(Error::Busy)));
    let mut pool = SnapshotPool::new(2, layout.capacity()).unwrap();
    let mut first = None;
    for number in 1..=12u8 {
        let mut fill = ring.acquire(layout.capacity()).unwrap();
        fill.bytes_mut().fill(number);
        let offer = fill.publish();
        assert_eq!(offer.slot, usize::from((number - 1) % 2));
        assert_eq!(offer.generation, u64::from(number.div_ceil(2)) * 2);
        let frame = reader.capture(offer, &mut pool).unwrap();
        assert!(frame.bytes().iter().all(|&b| b == number));
        assert!(matches!(
            reader.capture(offer, &mut pool),
            Err(Error::Stale)
        ));
        ring.release(offer).unwrap();
        assert!(matches!(ring.release(offer), Err(Error::Stale)));
        if number == 1 {
            first = Some(frame);
        }
    }
    drop((reader, ring, pool));
    assert!(first.unwrap().bytes().iter().all(|&b| b == 1));
}

#[cfg(target_os = "macos")]
#[test]
fn local_registration_excludes_a_second_reader() {
    let mut ring = ProducerRing::new(Layout::new(2, 4).unwrap(), 2).unwrap();
    drop(ring.reader().unwrap());
    assert!(matches!(ring.mach_entry(), Err(Error::Busy)));
}
