//! Build only in the isolated no-default-features probe described in sy7lhvb8.
//! Both sides here trust the same allocation. Never use client-supplied storage.
use redox_rings::raw::{
    FixedParameters, RawConsumer, RawProducer, RingHeader, RingPopError, RingPushError, WAITING_BIT,
};
use std::mem::{align_of, offset_of, size_of};
use std::num::NonZeroU32;
use std::sync::atomic::Ordering;

fn main() {
    type Header = RingHeader<u64>;
    let mut data = [0_u64; 16];
    let header = Header::new(0, 0);
    let params = FixedParameters {
        ptr_queue: data.as_mut_ptr().cast(),
        queue_len: 16,
        item_len: NonZeroU32::new(8),
    };
    let mut producer = RawProducer::new(params, &header).unwrap();
    let mut consumer = RawConsumer::new(params, &header).unwrap();
    println!(
        "header={} align={} head={} tail={} waiter={WAITING_BIT:#X}",
        size_of::<Header>(),
        align_of::<Header>(),
        offset_of!(Header, head),
        offset_of!(Header, tail),
    );
    for base in (0..256).step_by(16) {
        for item in base..base + 16 {
            producer.push_back(item).unwrap();
        }
        assert!(matches!(
            producer.push_back(99),
            Err(RingPushError::Full(_))
        ));
        for item in base..base + 16 {
            assert_eq!(consumer.pop_front().unwrap(), item);
        }
        assert!(matches!(consumer.pop_front(), Err(RingPopError::Empty)));
    }
    assert_eq!(header.head.load(Ordering::Acquire), 256);
    assert_eq!(header.tail.load(Ordering::Acquire), 256);
    println!("256 ordered values, 16 full/empty cycles");
}
