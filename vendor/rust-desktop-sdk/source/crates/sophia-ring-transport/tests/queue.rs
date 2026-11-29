#![cfg(all(
    target_os = "linux",
    target_pointer_width = "64",
    target_has_atomic = "64"
))]
use sophia_ring_transport::{Endpoint, Local, SLOT_BYTES};
use std::io::ErrorKind;

fn pair() -> (Endpoint, Endpoint) {
    let (a, af) = Local::create().unwrap();
    let (b, bf) = Local::create().unwrap();
    (a.connect(&bf).unwrap(), b.connect(&af).unwrap())
}

#[test]
fn wrapping_full_queue_returns_credit_and_preserves_contents() {
    let (mut a, mut b) = pair();
    let mut index = 0_u64;
    let mut out = [0; SLOT_BYTES];
    for _ in 0..12 {
        let start = index;
        assert!(!b.arm(true, false).unwrap());
        loop {
            match a.push(&index.to_le_bytes()) {
                Ok(true) => index += 1,
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                other => panic!("unexpected push: {other:?}"),
            }
        }
        assert!(index > start);
        assert!(!a.arm(false, true).unwrap());
        for expected in start..index {
            assert_eq!(b.pop(&mut out).unwrap(), (8, true));
            assert_eq!(out[..8], expected.to_le_bytes());
        }
        assert!(a.arm(false, true).unwrap());
        assert_eq!(b.pop(&mut out).unwrap_err().kind(), ErrorKind::WouldBlock);
        b.disarm();
        a.disarm();
    }
}

#[test]
fn earlier_publication_is_visible_after_arming() {
    let (mut a, b) = pair();
    assert!(!a.push(&[42]).unwrap());
    assert!(b.arm(true, false).unwrap());
}

#[test]
fn cannot_resize_or_create_another_writer_after_setup() {
    use rustix::mm::{MapFlags, ProtFlags, mmap};
    let (_local, file) = Local::create().unwrap();
    assert!(file.set_len(0).is_err());
    // SAFETY: valid descriptor and page-aligned offset. The seal must reject
    // the mapping before any access is possible.
    assert!(
        unsafe {
            mmap(
                std::ptr::null_mut(),
                4096,
                ProtFlags::READ | ProtFlags::WRITE,
                MapFlags::SHARED,
                &file,
                0,
            )
        }
        .is_err()
    );
}

#[test]
fn a_successor_has_no_pending_data_or_credit_from_the_old_epoch() {
    let (mut old, old_peer) = pair();
    old.push(b"old epoch").unwrap();
    drop(old_peer);
    let (mut fresh, mut successor) = pair();
    let mut payload = [0; SLOT_BYTES];
    assert_eq!(
        successor.pop(&mut payload).unwrap_err().kind(),
        ErrorKind::WouldBlock
    );
    fresh.push(b"successor").unwrap();
    assert_eq!(successor.pop(&mut payload).unwrap().0, 9);
    assert_eq!(&payload[..9], b"successor");
}

#[test]
fn setup_refuses_unsealed_and_wrong_size_objects() {
    use rustix::fs::{MemfdFlags, SealFlags, fcntl_add_seals, memfd_create};
    use std::fs::File;
    let fd = File::from(memfd_create("ring-test", MemfdFlags::ALLOW_SEALING).unwrap());
    fd.set_len(128).unwrap();
    let (local, _) = Local::create().unwrap();
    assert!(local.connect(&fd).is_err());
    fcntl_add_seals(
        &fd,
        SealFlags::GROW | SealFlags::SHRINK | SealFlags::FUTURE_WRITE | SealFlags::SEAL,
    )
    .unwrap();
    let (local, _) = Local::create().unwrap();
    assert!(local.connect(&fd).is_err());
}
