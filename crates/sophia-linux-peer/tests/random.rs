//! The kernel's generator, as a launch challenge uses it.
use sophia_linux_peer::random;

#[test]
fn every_call_fills_the_whole_buffer_anew() {
    let mut seen = std::collections::BTreeSet::new();
    for _ in 0..64 {
        let mut bytes = [0; 32];
        random(&mut bytes).unwrap();
        assert!(bytes[24..].iter().any(|byte| *byte != 0), "to its end");
        assert!(seen.insert(bytes));
    }
}

#[test]
fn a_request_that_could_come_back_short_is_refused() {
    random(&mut [0; 256]).unwrap();
    let mut bytes = [0; 257];
    assert!(random(&mut bytes).is_err());
    assert_eq!(bytes, [0; 257]);
}
