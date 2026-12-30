//! The same connection rules apply to the protected role stream and
//! the listener opened later for its pixels.
use super::*;
use rustix::io::Errno;
use std::io::{IoSlice, Read, Write};
use std::os::fd::AsFd;
use std::os::unix::fs::MetadataExt;

fn send_one(stream: &UnixStream) -> rustix::io::Result<usize> {
    let file = std::fs::File::open("/dev/null").unwrap();
    let rights = [file.as_fd()];
    let mut space = [std::mem::MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
    let mut control = rustix::net::SendAncillaryBuffer::new(&mut space);
    assert!(control.push(rustix::net::SendAncillaryMessage::ScmRights(&rights)));
    rustix::net::sendmsg(
        stream,
        &[IoSlice::new(b"x")],
        &mut control,
        rustix::net::SendFlags::NOSIGNAL,
    )
}

fn plain_only(path: &Path, accept: impl FnOnce() -> UnixStream) {
    let mut client = UnixStream::connect(path).unwrap();
    assert_eq!(send_one(&client), Err(Errno::PERM));
    client.write_all(b"a").unwrap();
    let mut owner = accept();
    sophia_linux_peer::byte_stream::verify(owner.as_fd()).unwrap();
    assert_eq!(send_one(&client), Err(Errno::PERM));
    client.write_all(b"b").unwrap();
    let mut bytes = [0; 2];
    owner.read_exact(&mut bytes).unwrap();
    assert_eq!(&bytes, b"ab");
}

fn ordinary(s: &mut ShellComponentTransport, path: &Path, inode: u64) {
    assert_eq!(s.socket_path(), path);
    assert_eq!(path.metadata().unwrap().ino(), inode);
    authorize(s, std::process::id());
    let peer = UnixStream::connect(path).unwrap();
    assert_eq!(send_one(&peer), Ok(1));
    let socket = s.endpoint.accept_expected().unwrap();
    assert!(
        rustix::io::fcntl_getfd(&socket)
            .unwrap()
            .contains(rustix::io::FdFlags::CLOEXEC)
    );
    let mut byte = [0];
    let got = sophia_linux_peer::receive_rights(socket.as_fd(), &mut byte).unwrap();
    assert_eq!((byte, got.count), (*b"x", 1));
}

#[test]
fn descriptor_policy_precedes_both_listeners_or_refuses_the_trial() {
    let (mut s, mut epochs) = base();
    let path = s.socket_path().to_owned();
    let inode = path.metadata().unwrap().ino();
    let trial = path.with_file_name("t533.9p");
    let sibling = path.with_file_name("pixel-v1.sock");
    let bytes = crate::image_budget::ImageBudget::new(1 << 30);
    let bind = || crate::shell_transport::files::Listening::bind(sibling.clone(), &bytes);
    if prepare_if_supported(&mut s) {
        assert_eq!(s.socket_path(), trial);
        assert!(s.prepare_panel_listener().is_err());
        authorize(&mut s, std::process::id());
        sophia_linux_peer::byte_stream::verify(s.endpoint.accept_readiness().unwrap()).unwrap();
        plain_only(&trial, || s.endpoint.poll_expected().unwrap().unwrap());
        let pending = bind().unwrap();
        sophia_linux_peer::byte_stream::verify(pending.listener.as_fd()).unwrap();
        plain_only(&sibling, || pending.listener.accept().unwrap().0);
        drop(pending);
        assert_eq!(bytes.used(), 0);
        s.disconnect(&mut epochs).unwrap();
        assert!(!trial.exists());
        s.prepare_panel_listener().unwrap();
        s.cancel_panel_listener();
        s.cancel_panel_listener();
        eprintln!("descriptor policy enforced on role and pixel listeners before and after accept");
    } else {
        assert!(bind().is_err());
        assert!(!sibling.exists());
    }
    assert!(!trial.exists());
    ordinary(&mut s, &path, inode);
    s.disconnect(&mut epochs).unwrap();
}

#[test]
fn ordinary_listener_cannot_be_selected_for_a_resident_trial() {
    let (mut s, mut epochs) = base();
    authorize(&mut s, std::process::id());
    reserve(&mut s, &mut epochs, 1, ContentStoreProfile::Legacy);
    assert!(
        s.begin_panel_file_negotiation(&epochs, 1, WAIT, POLICY)
            .is_err()
    );
    assert!(s.negotiation.is_none());
    s.disconnect(&mut epochs).unwrap();
}
