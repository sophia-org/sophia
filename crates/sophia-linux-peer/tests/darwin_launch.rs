//! A real exec with one launch channel. The extra file opens after hook
//! registration, so a parent-side snapshot of fd numbers would miss it.
#![cfg(target_os = "macos")]

use std::{
    io::{Read, Write},
    os::{
        fd::{AsRawFd, FromRawFd, OwnedFd},
        unix::net::UnixStream,
    },
    process::Command,
    time::{Duration, Instant},
};

use sophia_linux_peer::{ExecGate, inherit_one_fd_on_exec};

fn flags(fd: i32) -> i32 {
    // SAFETY: F_GETFD only reads the flags of a descriptor number.
    unsafe { libc::fcntl(fd, libc::F_GETFD) }
}

#[test]
fn one_channel_survives_and_parent_flags_do_not_change() {
    let (mut parent, peer) = UnixStream::pair().unwrap();
    let channel = peer.as_raw_fd();
    let initial = flags(channel);
    assert!(initial >= 0 && initial & libc::FD_CLOEXEC != 0);
    let mut child = Command::new(std::env::current_exe().unwrap());
    child.args(["--ignored", "--exact", "read_inherited_channel"]);
    child.env("EXPECTED_CHANNEL", channel.to_string());
    inherit_one_fd_on_exec(&mut child, peer.into()).unwrap();

    // Open one inheritable file after registration, then another on the
    // parent thread after the child has set its flags but before exec.
    let early = sentinel(&parent, 64);
    let (mut gate, hold) = ExecGate::new(None).unwrap();
    hold.install(&mut child);
    let task = std::thread::spawn(move || (child.status(), child));
    let deadline = Instant::now() + Duration::from_secs(5);
    while gate.poll().unwrap().is_none() {
        assert!(
            Instant::now() < deadline,
            "child did not reach the exec gate"
        );
        std::thread::sleep(Duration::from_millis(1));
    }
    let late = sentinel(&parent, 96);
    for fd in [&early, &late] {
        parent.write_all(&fd.as_raw_fd().to_ne_bytes()).unwrap();
    }
    gate.release().unwrap();
    let (status, child) = task.join().unwrap();
    let status = status.unwrap();
    assert!(status.success());
    assert_eq!(flags(channel), initial);
    assert_eq!(flags(early.as_raw_fd()), 0);
    assert_eq!(flags(late.as_raw_fd()), 0);
    drop(child);
    let mut reply = Vec::new();
    parent.read_to_end(&mut reply).unwrap();
    assert_eq!(reply, b"ok");
}

fn sentinel(parent: &UnixStream, minimum: i32) -> OwnedFd {
    // SAFETY: F_DUPFD makes a new, inheritable descriptor.
    let fd = unsafe { libc::fcntl(parent.as_raw_fd(), libc::F_DUPFD, minimum) };
    assert!(fd >= minimum);
    assert_eq!(flags(fd), 0);
    // SAFETY: this test owns the fresh descriptor.
    unsafe { OwnedFd::from_raw_fd(fd) }
}

#[test]
#[ignore = "started with one socket by the test above"]
fn read_inherited_channel() {
    let channel = std::env::var("EXPECTED_CHANNEL").unwrap().parse().unwrap();
    assert_eq!(flags(channel), 0);
    let mut socket = UnixStream::from(sophia_linux_peer::duplicate_inherited_fd(channel).unwrap());
    for _ in 0..2 {
        let mut bytes = [0; 4];
        socket.read_exact(&mut bytes).unwrap();
        assert_eq!(flags(i32::from_ne_bytes(bytes)), -1);
        assert_eq!(
            std::io::Error::last_os_error().raw_os_error(),
            Some(libc::EBADF)
        );
    }
    socket.write_all(b"ok").unwrap();
}

#[test]
fn failed_exec_reports_the_error_to_the_parent() {
    let mut child = Command::new("/dev/null/no-executable");
    let (peer, _other) = UnixStream::pair().unwrap();
    inherit_one_fd_on_exec(&mut child, peer.into()).unwrap();
    assert_eq!(
        child.spawn().unwrap_err().raw_os_error(),
        Some(libc::ENOTDIR)
    );
}
