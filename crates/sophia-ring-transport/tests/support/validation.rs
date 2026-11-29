#![cfg(test)]

use super::*;

fn pair() -> (Endpoint, Endpoint) {
    let (one, f1) = Local::create().unwrap();
    let (two, f2) = Local::create().unwrap();
    (one.connect(&f2).unwrap(), two.connect(&f1).unwrap())
}

#[test]
fn invalid_peer_fields_fail_before_local_cursor_advances() {
    let (producer, mut consumer) = pair();
    let mut private = [13; SLOT_BYTES];
    word(&producer.local.map, TAIL).store(SLOTS as u64 + 1, Ordering::SeqCst);
    assert_eq!(
        consumer.pop(&mut private).unwrap_err().kind(),
        io::ErrorKind::InvalidData
    );
    word(&producer.local.map, slot(0)).store(u64::MAX, Ordering::Relaxed);
    word(&producer.local.map, TAIL).store(1, Ordering::SeqCst);
    assert_eq!(
        consumer.pop(&mut private).unwrap_err().kind(),
        io::ErrorKind::InvalidData
    );
    assert_eq!(consumer.head, 0);
    assert_eq!(private, [13; SLOT_BYTES]);
}

#[test]
fn published_payload_is_private_after_copy_and_cursors_wrap_at_word_boundary() {
    let (mut producer, mut consumer) = pair();
    producer.tail = u64::MAX;
    consumer.head = u64::MAX;
    word(&producer.local.map, TAIL).store(u64::MAX, Ordering::SeqCst);
    word(&consumer.local.map, HEAD).store(u64::MAX, Ordering::SeqCst);
    producer.push(b"original").unwrap();
    let mut private = [0; SLOT_BYTES];
    assert_eq!(consumer.pop(&mut private).unwrap().0, 8);
    word(&producer.local.map, slot(u64::MAX) + WORD).store(0, Ordering::Relaxed);
    assert_eq!(&private[..8], b"original");
    assert_eq!((producer.tail, consumer.head), (0, 0));
}
