//! `query` and `trigger` borrow a descriptor, so they must not close it.
use std::mem::ManuallyDrop;
use std::os::fd::{AsRawFd, OwnedFd};

fn not_a_fence() -> ManuallyDrop<OwnedFd> {
    // Not dropped: while this fails, the descriptor is already closed, and
    // closing it again would abort the test process.
    ManuallyDrop::new(std::fs::File::open("/dev/null").unwrap().into())
}

fn is_open(fd: &OwnedFd) -> bool {
    std::path::Path::new(&format!("/proc/self/fd/{}", fd.as_raw_fd())).exists()
}

// One test, so no other thread can reuse the number in between.
#[test]
fn a_descriptor_that_cannot_be_mapped_stays_open() {
    let queried = not_a_fence();
    assert!(sophia_xshmfence::query(&queried).is_err());
    let after_query = is_open(&queried);
    let triggered = not_a_fence();
    assert!(sophia_xshmfence::trigger(&triggered).is_err());
    let after_trigger = is_open(&triggered);
    assert_eq!(
        (after_query, after_trigger),
        (true, true),
        "open after (query, trigger)"
    );
}
