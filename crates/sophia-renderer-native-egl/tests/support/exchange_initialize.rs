#![cfg(test)]
use super::*;
use rustix::fs::{MemfdFlags, ftruncate, memfd_create};
use std::cell::RefCell;
use std::os::fd::{AsFd, OwnedFd};

const SIZE: usize = 8192;
fn memory() -> (OwnedFd, Layout) {
    let fd = memfd_create("initial-clear-test", MemfdFlags::CLOEXEC).unwrap();
    ftruncate(&fd, SIZE as u64).unwrap();
    assert_eq!(rustix::io::pwrite(&fd, &[0x5au8; SIZE], 0).unwrap(), SIZE);
    (
        fd,
        Layout {
            width: 31,
            height: 33,
            pitch: 128,
            bytes: SIZE as u64,
        },
    )
}
#[test]
fn full_mapping_clear_reaches_last_byte_and_row_padding() {
    let (fd, layout) = memory();
    let trace = RefCell::new(Vec::new());
    // SAFETY: private scratch created at this length with no other users.
    let n = unsafe {
        whole(fd.as_fd(), layout, |end| {
            trace.borrow_mut().push(end);
            Ok(())
        })
    }
    .unwrap();
    assert_eq!(n, SIZE as u64);
    assert_eq!(trace.into_inner(), [false, true]);
    let mut bytes = [0u8; SIZE];
    assert_eq!(rustix::io::pread(&fd, &mut bytes, 0).unwrap(), SIZE);
    assert_eq!(bytes[SIZE - 1], 0, "tail retained the marker");
    assert!(bytes.iter().all(|&byte| byte == 0));
}
#[test]
fn failed_begin_or_end_never_yields_clear_evidence() {
    for fail_end in [false, true] {
        let (fd, layout) = memory();
        let trace = RefCell::new(Vec::new());
        // SAFETY: same isolated scratch object as above.
        let answer = unsafe {
            whole(fd.as_fd(), layout, |end| {
                trace.borrow_mut().push(end);
                if end == fail_end {
                    Err(std::io::ErrorKind::Unsupported.into())
                } else {
                    Ok(())
                }
            })
        };
        assert!(answer.is_err());
        assert_eq!(
            trace.into_inner(),
            if fail_end {
                vec![false, true]
            } else {
                vec![false]
            }
        );
    }
}

#[test]
fn visibility_requires_every_byte_and_known_capacity() {
    assert!(entirely_visible(4096, 4096));
    assert!(!entirely_visible(4096, 4095), "accepted a partial aperture");
    assert!(!entirely_visible(4096, 4097));
    assert!(!entirely_visible(0, 0));
}
