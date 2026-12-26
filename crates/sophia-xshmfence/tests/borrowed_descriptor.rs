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

/// Opens another file between a failed call and the end of the descriptor it
/// was lent, as another client's descriptor would arrive.
#[test]
fn another_descriptor_survives_a_failed_call() {
    let mut lost = Vec::new();
    for name in ["query", "trigger"] {
        let lent = ManuallyDrop::into_inner(not_a_fence());
        let number = lent.as_raw_fd();
        assert!(match name {
            "query" => sophia_xshmfence::query(&lent).is_err(),
            _ => sophia_xshmfence::trigger(&lent).is_err(),
        });
        let other = ManuallyDrop::new(OwnedFd::from(std::fs::File::open("/dev/zero").unwrap()));
        let reused = other.as_raw_fd() == number;
        drop(lent);
        if !is_open(&other) {
            lost.push(format!(
                "{name}: closed another file's descriptor, number reused: {reused}"
            ));
        }
    }
    assert!(lost.is_empty(), "{lost:?}");
}
