//! FreeBSD SEQPACKET keeps a boundary only where the sender marks one.
#![cfg(target_os = "freebsd")]
mod support;

use std::os::fd::{AsFd, AsRawFd, FromRawFd, OwnedFd};

// One test: descriptor counts are process-wide, so nothing may run beside it.
#[test]
fn records_keep_their_boundary_or_end_the_connection() {
    a_marked_seqpacket_record_keeps_its_boundary();
    a_refused_seqpacket_record_leaves_nothing_to_read();
    a_refusal_for_rights_or_truncation_also_ends_an_incomplete_record();
}

fn seqpacket() -> [OwnedFd; 2] {
    let mut pair = [-1; 2];
    // SAFETY: pair has room for both newly owned descriptors.
    let made =
        unsafe { libc::socketpair(libc::AF_UNIX, libc::SOCK_SEQPACKET, 0, pair.as_mut_ptr()) };
    assert_eq!(made, 0);
    // SAFETY: successful socketpair installed two unique references.
    pair.map(|fd| unsafe { OwnedFd::from_raw_fd(fd) })
}

fn send(sender: &OwnedFd, bytes: &[u8], flags: i32) {
    // SAFETY: send reads exactly the live slice.
    let sent = unsafe {
        libc::send(
            sender.as_raw_fd(),
            bytes.as_ptr().cast(),
            bytes.len(),
            flags,
        )
    };
    assert_eq!(sent, bytes.len() as isize);
}

fn send_rights(sender: &OwnedFd, bytes: &[u8], rights: usize, flags: i32) {
    let size = (rights * std::mem::size_of::<i32>()) as u32;
    let mut control = [0_u64; 64];
    let mut iov = libc::iovec {
        iov_base: bytes.as_ptr().cast_mut().cast(),
        iov_len: bytes.len(),
    };
    // SAFETY: zero is an empty header; every buffer stays live through sendmsg,
    // which only reads them, and control holds 100 aligned descriptors.
    unsafe {
        let mut msg: libc::msghdr = std::mem::zeroed();
        msg.msg_iov = &mut iov;
        msg.msg_iovlen = 1;
        msg.msg_control = control.as_mut_ptr().cast();
        msg.msg_controllen = libc::CMSG_SPACE(size) as _;
        let header = libc::CMSG_FIRSTHDR(&msg);
        (*header).cmsg_level = libc::SOL_SOCKET;
        (*header).cmsg_type = libc::SCM_RIGHTS;
        (*header).cmsg_len = libc::CMSG_LEN(size) as _;
        for index in 0..rights {
            let slot = libc::CMSG_DATA(header).cast::<i32>().add(index);
            std::ptr::write_unaligned(slot, sender.as_raw_fd());
        }
        let sent = libc::sendmsg(sender.as_raw_fd(), &msg, flags);
        assert_eq!(sent, bytes.len() as isize);
    }
}

fn a_marked_seqpacket_record_keeps_its_boundary() {
    let [sender, receiver] = seqpacket();
    send(&sender, b"abc", libc::MSG_EOR);
    send(&sender, b"de", libc::MSG_EOR);
    let mut bytes = [0; 8];
    let first = sophia_linux_peer::receive_rights(receiver.as_fd(), &mut bytes).unwrap();
    assert_eq!(first.bytes, 3);
    let second = sophia_linux_peer::recv_plain(receiver.as_fd(), &mut bytes, false).unwrap();
    assert_eq!(&bytes[..second], b"de");
}

fn a_refused_seqpacket_record_leaves_nothing_to_read() {
    // An unmarked record, then one longer than the receiver's buffer.
    for (record, flags) in [(&b"abc"[..], 0), (&b"123456789"[..], libc::MSG_EOR)] {
        let mut bytes = [0; 8];
        let [sender, receiver] = seqpacket();
        send(&sender, record, flags);
        assert!(sophia_linux_peer::receive_rights(receiver.as_fd(), &mut bytes).is_err());
        let after = sophia_linux_peer::receive_rights(receiver.as_fd(), &mut bytes).unwrap();
        assert_eq!(after.bytes, 0);

        let [sender, receiver] = seqpacket();
        send(&sender, record, flags);
        assert!(sophia_linux_peer::recv_plain(receiver.as_fd(), &mut bytes, false).is_err());
        let after = sophia_linux_peer::recv_plain(receiver.as_fd(), &mut bytes, false).unwrap();
        assert_eq!(after, 0);
    }
}

fn a_refusal_for_rights_or_truncation_also_ends_an_incomplete_record() {
    // Refused rights that fit, then rights that overflow the control buffer.
    // Each comes with an unmarked record and with one longer than the buffer.
    for rights in [5, 100] {
        for (record, flags) in [(&b"abc"[..], 0), (&b"123456789"[..], libc::MSG_EOR)] {
            for plain in [false, true] {
                let mut bytes = [0; 8];
                let [sender, receiver] = seqpacket();
                let baseline = support::open_descriptors();
                send_rights(&sender, record, rights, flags);
                let mut read = || {
                    if plain {
                        sophia_linux_peer::recv_plain(receiver.as_fd(), &mut bytes, false)
                    } else {
                        sophia_linux_peer::receive_rights(receiver.as_fd(), &mut bytes)
                            .map(|received| received.bytes)
                    }
                };
                assert!(read().is_err());
                assert_eq!(read().unwrap(), 0, "rights={rights} plain={plain}");
                assert_eq!(support::open_descriptors(), baseline);
            }
        }
    }
}
