#![cfg(any(target_os = "linux", target_os = "freebsd", target_os = "macos"))]
#[path = "support/wake_pipe.rs"]
mod wake_pipe;
use std::fs::File;
use std::io::{ErrorKind::WouldBlock, Read, Write};
use std::os::fd::AsRawFd;

#[test]
fn a_byte_wakes_the_reader_and_neither_end_blocks_or_survives_exec() {
    let Some((reader, writer)) = wake_pipe::open() else {
        return;
    };
    for end in [&reader, &writer] {
        // SAFETY: both calls only read the flags of a live descriptor.
        let (status, descriptor) = unsafe {
            (
                libc::fcntl(end.as_raw_fd(), libc::F_GETFL),
                libc::fcntl(end.as_raw_fd(), libc::F_GETFD),
            )
        };
        assert!(status >= 0 && status & libc::O_NONBLOCK != 0);
        assert!(descriptor >= 0 && descriptor & libc::FD_CLOEXEC != 0);
    }
    let mut waiting = libc::pollfd {
        fd: reader.as_raw_fd(),
        events: libc::POLLIN,
        revents: 0,
    };
    let (mut reader, mut writer) = (File::from(reader), File::from(writer));
    let mut byte = [0];
    // SAFETY: poll receives one live initialized descriptor record.
    assert_eq!(unsafe { libc::poll(&mut waiting, 1, 0) }, 0);
    assert_eq!(reader.read(&mut byte).unwrap_err().kind(), WouldBlock);
    writer.write_all(&[1]).unwrap();
    // SAFETY: as above.
    assert_eq!(unsafe { libc::poll(&mut waiting, 1, 5_000) }, 1);
    assert_ne!(waiting.revents & libc::POLLIN, 0);
    assert_eq!((reader.read(&mut byte).unwrap(), byte), (1, [1]));
    // A full channel drops the wakeup; it must never block the waker.
    let full = loop {
        if let Err(error) = writer.write(&[1; 4096]) {
            break error;
        }
    };
    assert_eq!(full.kind(), WouldBlock);
}
