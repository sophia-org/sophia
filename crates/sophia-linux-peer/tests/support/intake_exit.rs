//! Exercise the actual kernel record pair without launching a helper.
#![cfg(test)]
use super::*;

fn readable(epoll: &File) -> bool {
    let mut fd = libc::pollfd {
        fd: epoll.as_raw_fd(),
        events: libc::POLLIN,
        revents: 0,
    };
    // SAFETY: one initialized poll descriptor borrowing a live file.
    let count = unsafe { libc::poll(&mut fd, 1, 0) };
    assert!(count >= 0);
    count == 1 && fd.revents == libc::POLLIN
}

fn send(peer: &OwnedFd, data: &[u8]) {
    // SAFETY: peer and the whole slice are live for this call.
    let sent = unsafe {
        libc::send(
            peer.as_raw_fd(),
            data.as_ptr().cast(),
            data.len(),
            libc::MSG_NOSIGNAL,
        )
    };
    assert_eq!(sent, data.len() as isize);
}

#[test]
fn peer_exit_without_report_wakes_owner() {
    let (socket, peer) = record_pair().unwrap();
    let epoll = readiness(&socket).unwrap();
    assert!(!readable(&epoll));
    assert_eq!(
        receive(&socket).unwrap_err().kind(),
        io::ErrorKind::WouldBlock
    );
    drop(peer);
    assert!(readable(&epoll));
    assert_eq!(
        receive(&socket).unwrap_err().kind(),
        io::ErrorKind::UnexpectedEof
    );
}

#[test]
fn queued_reports_precede_exit() {
    for status in 0..=3 {
        let (socket, peer) = record_pair().unwrap();
        let epoll = readiness(&socket).unwrap();
        let report = [1_u64, status, 128, 0, 1, 17];
        send(&peer, &[0; 48]);
        send(&peer, report.map(u64::to_ne_bytes).as_flattened());
        drop(peer);
        assert!(readable(&epoll));
        assert_eq!(receive(&socket).unwrap(), [0; 6]);
        assert_eq!(receive(&socket).unwrap(), report);
        assert!(readable(&epoll));
        assert_eq!(
            receive(&socket).unwrap_err().kind(),
            io::ErrorKind::UnexpectedEof
        );
    }
}

#[test]
fn short_or_truncated_record_cannot_complete() {
    let (socket, peer) = record_pair().unwrap();
    for len in [47, 49, 96] {
        send(&peer, &[0; 96][..len]);
        assert_eq!(
            receive(&socket).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
    }
}
