#![cfg(not(target_os = "macos"))]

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

#[test]
fn an_admitted_fence_cannot_be_made_unusable_by_its_sender() {
    let fence = sophia_xshmfence::allocate().unwrap();
    sophia_xshmfence::admit(&fence).unwrap();
    sophia_xshmfence::admit(&fence).expect("the same fence may be sent twice");
    assert!(rustix::fs::ftruncate(&fence, 0).is_err());
    assert!(rustix::fs::fcntl_add_seals(&fence, rustix::fs::SealFlags::FUTURE_WRITE).is_err());
    sophia_xshmfence::trigger(&fence).unwrap();
    assert_eq!(sophia_xshmfence::query(&fence), Ok(true));
}

#[test]
fn a_refusal_names_its_reason() {
    use rustix::fs::{MemfdFlags, SealFlags};
    let file = |flags, size, seals| {
        let file = rustix::fs::memfd_create("fence", flags).unwrap();
        rustix::fs::ftruncate(&file, size).unwrap();
        if let Some(seals) = seals {
            rustix::fs::fcntl_add_seals(&file, seals).unwrap();
        }
        sophia_xshmfence::admit(&file).map_err(|error| error.cause())
    };
    assert_eq!(file(MemfdFlags::ALLOW_SEALING, 3, None), Err("too_small"));
    assert_eq!(file(MemfdFlags::empty(), 4, None), Err("cannot_seal"));
    let read_only = Some(SealFlags::FUTURE_WRITE);
    assert_eq!(
        file(MemfdFlags::ALLOW_SEALING, 4, read_only),
        Err("cannot_map")
    );
    assert_eq!(file(MemfdFlags::ALLOW_SEALING, 4, None), Ok(()));
}
