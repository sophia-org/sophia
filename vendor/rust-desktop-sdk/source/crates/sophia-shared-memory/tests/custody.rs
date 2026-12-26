#![cfg(any(target_os = "macos", target_os = "linux"))]
use sophia_shared_memory::*;
use std::io::{Read, Write};

#[test]
fn geometry() {
    for row in include_str!("layout.tsv")
        .lines()
        .filter(|line| !line.starts_with('#'))
    {
        let values: Vec<usize> = row.split_whitespace().map(|v| v.parse().unwrap()).collect();
        assert_eq!(
            Layout::new(values[0], values[1])
                .map(Layout::source_bytes)
                .unwrap_or(0),
            values[2]
        );
    }
    assert!(Layout::new(1, usize::MAX).is_err());
    assert!(WritableRegion::new(0).is_err());
    assert!(WritableRegion::new(usize::MAX).is_err());
}

#[test]
fn freeze_and_transfer_refusal() {
    for n in [1, 4095, 16385, 921600, MAX_BYTES] {
        let mut region = WritableRegion::new(n).unwrap();
        assert!(region.bytes_mut().iter().all(|&byte| byte == 0));
        region.bytes_mut().fill(21);
        assert!(matches!(region.try_transfer(), Err(Error::Unsupported)));
        let frame = region.freeze().unwrap();
        assert_eq!(frame.bytes().len(), n);
        assert!(frame.bytes().iter().all(|&b| b == 21));
    }
}

#[test]
fn ring_lifetime_and_backpressure() {
    for slots in 1..=4 {
        let layout = Layout::new(slots, 921600).unwrap();
        let mut writer = ProducerRing::new(layout, 77).unwrap();
        let mut reader = writer.reader().unwrap();
        assert!(matches!(writer.reader(), Err(Error::Busy)));
        let mut pool = SnapshotPool::new(2, layout.capacity()).unwrap();
        let mut active = Vec::new();
        for value in 0..slots {
            let mut guard = writer.acquire(921600).unwrap();
            guard.bytes_mut().fill(value as u8 + 7);
            active.push(guard.publish());
        }
        assert!(matches!(writer.acquire(4), Err(Error::Busy)));
        let first = active[0];
        assert!(matches!(
            writer.release(Offer { epoch: 8, ..first }),
            Err(Error::Stale)
        ));
        assert!(matches!(
            reader.capture(
                Offer {
                    slot: usize::MAX,
                    ..first
                },
                &mut pool
            ),
            Err(Error::Invalid)
        ));
        assert!(matches!(
            reader.capture(Offer { epoch: 8, ..first }, &mut pool),
            Err(Error::Stale)
        ));
        let saved = reader.capture(first, &mut pool).unwrap();
        assert!(matches!(
            reader.capture(first, &mut pool),
            Err(Error::Stale)
        ));
        writer.release(first).unwrap();
        assert!(matches!(writer.release(first), Err(Error::Stale)));
        let publish = |w: &mut ProducerRing, b| {
            let mut fill = w.acquire(4).unwrap();
            fill.bytes_mut().fill(b);
            fill.publish()
        };
        let second = publish(&mut writer, 42);
        assert_eq!(second.slot, first.slot);
        assert!(matches!(writer.release(first), Err(Error::Stale)));
        let short = reader.capture(second, &mut pool).unwrap();
        let hold = short.clone();
        drop(short);
        writer.release(second).unwrap();
        let third = publish(&mut writer, 88);
        assert!(matches!(reader.capture(third, &mut pool), Err(Error::Busy)));
        assert_eq!(hold.bytes(), &[42; 4]);
        drop(hold);
        let final_frame = reader.capture(third, &mut pool).unwrap();
        drop(writer);
        drop(reader);
        drop(pool);
        assert_eq!(final_frame.bytes(), &[88; 4]);
        assert!(saved.bytes().iter().all(|&b| b == 7));
    }
}

#[test]
fn stale_slot_refused_without_retry() {
    let mut writer = ProducerRing::new(Layout::new(1, 4096).unwrap(), 99).unwrap();
    let mut reader = writer.reader().unwrap();
    let first = writer.acquire(16).unwrap().publish();
    writer.release(first).unwrap();
    let _second = writer.acquire(16).unwrap().publish();
    let mut pool = SnapshotPool::new(1, 4096).unwrap();
    assert!(matches!(
        reader.capture(first, &mut pool),
        Err(Error::Changed)
    ));
    assert!(matches!(
        reader.capture(first, &mut pool),
        Err(Error::Stale)
    ));
}

#[test]
fn consumer_keeps_its_view_when_writer_is_gone() {
    let mut writer = ProducerRing::new(Layout::new(2, 4096).unwrap(), 8).unwrap();
    let mut reader = writer.reader().unwrap();
    let mut fill = writer.acquire(16).unwrap();
    fill.bytes_mut().fill(34);
    let offer = fill.publish();
    drop(writer);
    let mut pool = SnapshotPool::new(1, 4096).unwrap();
    assert_eq!(reader.capture(offer, &mut pool).unwrap().bytes(), &[34; 16]);
}

#[test]
fn wake_is_pollable_and_drained() {
    let (mut signal, mut ready) = notification_pair().unwrap();
    let mut buf = [0];
    assert!(matches!(ready.read(&mut buf),Err(e) if e.kind()==std::io::ErrorKind::WouldBlock));
    signal.write_all(&[1]).unwrap();
    assert_eq!(ready.read(&mut buf).unwrap(), 1);
}

#[cfg(target_os = "linux")]
#[test]
fn seals_survive_duplicate_and_writer_exit() {
    use std::fs::File;
    use std::os::unix::fs::FileExt;
    let frame = WritableRegion::new(1024).unwrap().freeze().unwrap();
    let dup = || frame.descriptor().try_clone_to_owned().unwrap();
    assert!(ImmutableRegion::import(dup(), 512).is_err());
    assert!(ImmutableRegion::import(File::open("/dev/null").unwrap().into(), 1024).is_err());
    let view = ImmutableRegion::import(dup(), 1024).unwrap();
    let file = File::from(dup());
    assert!(file.set_len(2048).is_err());
    assert!(file.set_len(64).is_err());
    assert!(file.write_at(&[5], 0).is_err());
    drop(frame);
    assert_eq!(view.bytes(), &[0; 1024]);
    let layout = Layout::new(2, 1024).unwrap();
    let mut writer = ProducerRing::new(layout, 9).unwrap();
    let reader = writer.reader().unwrap();
    let file = File::from(reader.descriptor().try_clone_to_owned().unwrap());
    assert!(file.set_len(0).is_err());
    assert!(file.write_at(&[5], 0).is_err());
    assert!(ImmutableRegion::import(file.into(), layout.source_bytes()).is_err());
}

#[test]
fn invalid_offer_does_not_spend_or_release_a_slot() {
    let mut producer = ProducerRing::new(Layout::new(1, 8).unwrap(), 17).unwrap();
    let mut reader = producer.reader().unwrap();
    producer.acquire(4).unwrap().bytes_mut().fill(2);
    let mut guard = producer.acquire(8).unwrap();
    guard.bytes_mut().fill(9);
    let real = guard.publish();
    let mut pool = SnapshotPool::new(1, 8).unwrap();
    for invalid in [
        Offer {
            bytes: usize::MAX,
            ..real
        },
        Offer { bytes: 0, ..real },
        Offer {
            generation: 0,
            ..real
        },
        Offer {
            generation: 1,
            ..real
        },
        Offer {
            slot: usize::MAX,
            ..real
        },
    ] {
        assert!(matches!(
            reader.capture(invalid, &mut pool),
            Err(Error::Invalid)
        ));
        assert!(matches!(producer.release(invalid), Err(Error::Invalid)));
    }
    assert!(matches!(
        producer.release(Offer { bytes: 4, ..real }),
        Err(Error::Stale)
    ));
    assert!(matches!(producer.acquire(4), Err(Error::Busy)));
    let frame = reader.capture(real, &mut pool).unwrap();
    producer.release(real).unwrap();
    assert_eq!(frame.bytes(), &[9; 8]);
}
