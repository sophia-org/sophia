//! The opener stays the lifetime owner even when it passes the live stream.
use super::*;
use rustix::net::{SendAncillaryBuffer, SendAncillaryMessage, SendFlags, sendmsg};
use std::os::fd::AsFd;

#[test]
#[ignore = "helper passes its issued stream to the test issuer"]
fn relay_opener_for_grant_lifetime() {
    let (relay, result) = settle("issue", None);
    let id = result["grant"].as_u64().unwrap();
    let bytes = serde_json::to_vec(&result).unwrap();
    let mut space = [std::mem::MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
    let mut control = SendAncillaryBuffer::new(&mut space);
    let rights = [relay.as_fd()];
    assert!(control.push(SendAncillaryMessage::ScmRights(&rights)));
    let peer = std::io::stdin();
    assert_eq!(
        sendmsg(
            &peer,
            &[std::io::IoSlice::new(&bytes)],
            &mut control,
            SendFlags::NOSIGNAL
        )
        .unwrap(),
        bytes.len()
    );
    drop(relay);
    let mut ack = [0; 8];
    assert_eq!(rustix::io::read(&peer, &mut ack[..]).unwrap(), 8);
    assert_eq!(u64::from_le_bytes(ack), id);
}

pub(super) fn passed_channel() {
    use rustix::net::{AddressFamily, SocketFlags, SocketType};
    let (parent, other) = rustix::net::socketpair(
        AddressFamily::UNIX,
        SocketType::SEQPACKET,
        SocketFlags::CLOEXEC,
        None,
    )
    .unwrap();
    let mut child = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--ignored",
            "--nocapture",
            "relay_opener_for_grant_lifetime",
        ])
        .stdin(other)
        .spawn()
        .unwrap();
    let mut bytes = [0; 4096];
    let end = Instant::now() + Duration::from_secs(4);
    let mut reply = loop {
        match sophia_linux_peer::receive_rights(parent.as_fd(), &mut bytes) {
            Ok(r) => break r,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                assert!(Instant::now() < end);
                std::thread::sleep(Duration::from_millis(2));
            }
            Err(e) => panic!("passed stream: {e}"),
        }
    };
    assert_eq!(reply.count, 1);
    let relay = UnixStream::from(reply.descriptors[0].take().unwrap());
    let result: serde_json::Value = serde_json::from_slice(&bytes[..reply.bytes]).unwrap();
    let id = result["grant"].as_u64().unwrap();
    let (mut auth, offset) = status(result["directory"].as_str().unwrap(), relay);
    let events = open(&mut auth.role, auth.root, b"events");
    let tag = auth.role.read(events, offset, 4096).unwrap();
    auth.role.poll().unwrap();
    assert_eq!(rustix::io::write(&parent, &id.to_le_bytes()).unwrap(), 8);
    assert!(child.wait().unwrap().success());
    assert_eq!(settle("renew", Some(id)).1["status"], "unknown");
    match auth.role.wait(tag, Instant::now() + Duration::from_secs(3)) {
        Ok(Reply::Error(e)) => assert_eq!(e.0, 116),
        Err(sophia_9p_client::pipeline::PipelineError::Io(
            std::io::ErrorKind::UnexpectedEof
            | std::io::ErrorKind::ConnectionReset
            | std::io::ErrorKind::BrokenPipe,
        )) => (),
        r => panic!("read after opener exit: {r:?}"),
    }
}
