#![cfg(test)]
use super::*;
use std::io::{Read, Write};

fn poll(file: &File, events: libc::c_short) -> libc::c_short {
    let mut state = libc::pollfd {
        fd: file.as_raw_fd(),
        events,
        revents: 0,
    };
    // SAFETY: poll receives one live descriptor record.
    assert!(unsafe { libc::poll(&mut state, 1, 0) } >= 0);
    state.revents
}

// Exercise the alternative even on systems that provide pipe2.
#[test]
fn unlinked_fifo_wakes_on_bytes_and_survives_a_full_queue() {
    let (read, write) = open().unwrap();
    let (mut read, mut write) = (File::from(read), File::from(write));
    for end in [&read, &write] {
        let metadata = end.metadata().unwrap();
        assert!(metadata.file_type().is_fifo());
        assert_eq!(metadata.nlink(), 0);
        // SAFETY: both calls query flags of live descriptors.
        let (status, fd) = unsafe {
            (
                libc::fcntl(end.as_raw_fd(), libc::F_GETFL),
                libc::fcntl(end.as_raw_fd(), libc::F_GETFD),
            )
        };
        assert!(status >= 0 && status & libc::O_NONBLOCK != 0);
        assert!(fd >= 0 && fd & libc::FD_CLOEXEC != 0);
    }
    assert_eq!(poll(&read, libc::POLLIN), 0);
    assert_eq!(
        read.read(&mut [0]).unwrap_err().kind(),
        io::ErrorKind::WouldBlock
    );
    write.write_all(&[3]).unwrap();
    assert_eq!(poll(&read, libc::POLLIN), libc::POLLIN);
    let mut byte = [0];
    read.read_exact(&mut byte).unwrap();
    assert_eq!(byte, [3]);
    assert_eq!(poll(&read, libc::POLLIN), 0);
    let mut count = 0;
    loop {
        match write.write(&[0; 4096]) {
            Ok(n) => {
                assert!(n > 0);
                count += n;
            }
            Err(err) => {
                assert_eq!(err.kind(), io::ErrorKind::WouldBlock);
                break;
            }
        }
    }
    assert!(count > 0);
    assert_eq!(poll(&read, libc::POLLIN), libc::POLLIN);
    read.read_exact(&mut vec![0; count]).unwrap();
    drop(write);
    assert_eq!(poll(&read, libc::POLLIN), 0);
    assert_eq!(read.read(&mut byte).unwrap(), 0);
}

#[test]
fn losing_the_reader_is_visible_to_a_write() {
    let (read, write) = open().unwrap();
    let mut write = File::from(write);
    drop(read);
    assert_eq!(poll(&write, libc::POLLOUT) & libc::POLLHUP, 0);
    assert_eq!(
        write.write(&[1]).unwrap_err().kind(),
        io::ErrorKind::BrokenPipe
    );
}

#[test]
fn two_live_fifos_are_not_one_pair() {
    use std::os::unix::ffi::OsStrExt;
    let mut nonce = [0; 16];
    crate::random(&mut nonce).unwrap();
    let dir = Path::new("/private/tmp").join(format!(
        ".sophia-fifo-test-{:032x}",
        u128::from_ne_bytes(nonce)
    ));
    DirBuilder::new().mode(0o700).create(&dir).unwrap();
    let make = |name: &str| {
        let path = dir.join(name);
        let c_path = std::ffi::CString::new(path.as_os_str().as_bytes()).unwrap();
        // SAFETY: c_path is a live NUL-terminated path inside our own directory.
        assert_eq!(unsafe { libc::mkfifo(c_path.as_ptr(), 0o600) }, 0);
        path.symlink_metadata().unwrap()
    };
    let a = make("a");
    let b = make("b");
    let parent = dir.metadata().unwrap();
    fs::remove_file(dir.join("a")).unwrap();
    fs::remove_file(dir.join("b")).unwrap();
    fs::remove_dir(dir).unwrap();
    same_fifo(&a, &a, a.uid()).unwrap();
    assert!(same_fifo(&a, &b, a.uid()).is_err());
    assert!(same_fifo(&a, &a, a.uid().wrapping_add(1)).is_err());
    assert!(same_fifo(&parent, &parent, a.uid()).is_err());
}
