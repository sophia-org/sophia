#![cfg(all(test, feature = "native-session"))]

use super::*;
use std::sync::atomic::Ordering::Relaxed;

#[test]
fn publication_is_atomic_even_at_wrap_and_writers_never_wait() {
    let writer = Recorder::new().unwrap();
    let file = writer.ring.reader().unwrap();
    assert!(file.write_at(b"x", 0).is_err());
    assert!(file.set_len(0).is_err());
    assert_eq!(decode(&snapshot(&file).unwrap(), true).unwrap(), "");
    writer.busy.store(true, Relaxed);
    assert!(!writer.publish(Panel::Prepared([0; 6])));
    assert_eq!(high(&file).unwrap(), 0);
    writer.busy.store(false, Relaxed);
    for n in 1..=SLOTS {
        assert!(writer.publish(Panel::Prepared([n; 6])));
    }
    let committed = snapshot(&file).unwrap();
    let words = writer.ring.words();
    let next = offset(SLOTS + 1) / 8;
    // Death while writing the first half of a wrapped row. Its old
    // occupant was already outside the visible suffix.
    for word in &words[next..next + 8] {
        word.store(0, Relaxed);
    }
    assert_eq!(snapshot(&file).unwrap(), committed);
    words[1].store(SLOTS + 1, Relaxed);
    assert!(snapshot(&file).is_err());
    words[1].store(u64::MAX, Relaxed);
    assert!(!writer.publish(Panel::Prepared([0; 6])));
    assert_eq!(high(&file).unwrap(), u64::MAX);
}

#[test]
fn recomputing_the_digest_cannot_smuggle_text_or_unknown_fields() {
    let writer = Recorder::new().unwrap();
    assert!(writer.publish(Panel::Completion([1; 8])));
    let bytes = snapshot(&writer.ring.reader().unwrap()).unwrap();
    for (index, value) in [(0, 0u64), (3, 16), (3, 256), (9, 2), (12, 1), (15, 0)] {
        let mut forged = bytes[..bytes.len() - HASH].to_vec();
        let at = HEADER + index * 8;
        forged[at..at + 8].copy_from_slice(&value.to_le_bytes());
        let hash = Sha256::digest(&forged);
        forged.extend_from_slice(&hash);
        assert!(decode(&forged, true).is_err());
    }
}
