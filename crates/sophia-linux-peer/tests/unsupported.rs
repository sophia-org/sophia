//! The arm for hosts without an implementation, exercised on this one.
use std::io::{ErrorKind::Unsupported, Read, Write};
use std::os::fd::AsFd;
use std::os::unix::{net::UnixStream, process::CommandExt};
use std::process::Command;

use sophia_linux_peer::ReceivedRights;

#[path = "../src/unsupported.rs"]
mod unsupported;

#[test]
fn every_socket_and_mapping_operation_refuses() {
    let (stream, _peer) = UnixStream::pair().unwrap();
    let file = std::fs::File::open("/dev/null").unwrap();
    let kinds = [
        unsupported::socket_peer_credentials(stream.as_fd()).err(),
        #[cfg(not(target_os = "macos"))]
        unsupported::wake_pair().err(),
        #[cfg(not(target_os = "macos"))]
        unsupported::peer_gone(stream.as_fd()).err(),
        #[cfg(not(target_os = "macos"))]
        unsupported::random(&mut [0; 32]).err(),
        #[cfg(not(target_os = "macos"))]
        unsupported::child_exit_handle(1).err(),
        unsupported::SealedMapping::map(file.into(), 1)
            .map(|mapping| mapping.bytes().len())
            .err(),
    ];
    for error in kinds {
        assert_eq!(error.unwrap().kind(), Unsupported);
    }
}

#[test]
fn a_refused_receive_leaves_the_message_unread() {
    let (mut sender, mut receiver) = UnixStream::pair().unwrap();
    sender.write_all(b"x").unwrap();
    let mut buffer = [0];
    for error in [
        unsupported::recv_plain(receiver.as_fd(), &mut buffer, true).err(),
        unsupported::recv_plain(receiver.as_fd(), &mut buffer, false).err(),
        unsupported::receive_rights(receiver.as_fd(), &mut buffer).err(),
    ] {
        assert_eq!(error.unwrap().kind(), Unsupported);
    }
    receiver.read_exact(&mut buffer).unwrap();
    assert_eq!(&buffer, b"x");
}

#[test]
fn a_refused_hook_fails_the_spawn_with_a_readable_error() {
    let mut command = Command::new("true");
    // SAFETY: the hook only builds an errno value.
    unsafe { command.pre_exec(unsupported::refuse_exec) };
    let error = command.spawn().unwrap_err();
    assert_eq!(error.raw_os_error(), Some(libc::ENOSYS));
    assert_eq!(error.kind(), Unsupported);
}

#[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
#[test]
fn public_receive_and_mapping_refuse_before_consuming_input() {
    let (mut producer, mut receiver) = UnixStream::pair().unwrap();
    producer.write_all(b"x").unwrap();
    let mut bytes = [0];
    for result in [
        sophia_linux_peer::receive_rights(receiver.as_fd(), &mut bytes).err(),
        sophia_linux_peer::recv_plain(receiver.as_fd(), &mut bytes, true).err(),
        sophia_linux_peer::recv_plain(receiver.as_fd(), &mut bytes, false).err(),
    ] {
        assert_eq!(result.unwrap().kind(), Unsupported);
    }
    receiver.read_exact(&mut bytes).unwrap();
    assert_eq!(bytes, *b"x");
    let file = std::fs::File::open("/dev/null").unwrap();
    assert_eq!(
        sophia_linux_peer::SealedMapping::map(file.into(), 8)
            .err()
            .unwrap()
            .kind(),
        Unsupported
    );
}
