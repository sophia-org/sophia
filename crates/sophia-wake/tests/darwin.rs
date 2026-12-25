#![cfg(target_os = "macos")]

use sophia_wake::Wake;
use std::time::Instant;

#[test]
fn a_saturated_queue_still_wakes_and_drains() {
    let wake = Wake::new().unwrap();
    let notifier = wake.notifier();
    for _ in 0..4096 {
        notifier.notify();
    }
    assert!(wake.wait(Some(Instant::now())).unwrap());
    wake.clear().unwrap();
    assert!(!wake.wait(Some(Instant::now())).unwrap());
    notifier.notify();
    assert!(wake.wait(Some(Instant::now())).unwrap());
}
