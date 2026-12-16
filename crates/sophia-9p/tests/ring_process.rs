//! Exercise the selected queue against the real 9P decoder across exec.
//! The private socketpair replaces discovery and admission in this test.
#![cfg(all(
    feature = "panel-control-ring",
    target_os = "linux",
    target_pointer_width = "64",
    target_has_atomic = "64"
))]

mod support;

use rustix::net::{
    AddressFamily, RecvAncillaryBuffer, RecvAncillaryMessage, RecvFlags, ReturnFlags,
    SendAncillaryBuffer, SendAncillaryMessage, SendFlags, SocketFlags, SocketType, recvmsg,
    sendmsg, socketpair,
};
use sophia_ring_transport::{Endpoint, Local, SLOT_BYTES};
use std::fs::File;
use std::io::{IoSlice, IoSliceMut, Read, Write};
use std::mem::MaybeUninit;
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::fs::FileExt;
use std::os::unix::net::UnixStream;
use std::process::Command;
use std::time::{Duration, Instant};
use support::*;

const TIMEOUT: Duration = Duration::from_secs(5);

struct Peer {
    socket: UnixStream,
    ring: Endpoint,
}

impl Peer {
    fn open(fd: OwnedFd) -> Self {
        let mut socket = UnixStream::from(fd);
        socket.set_read_timeout(Some(TIMEOUT)).unwrap();
        socket.set_write_timeout(Some(TIMEOUT)).unwrap();
        let (local, file) = Local::create().unwrap();
        let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
        let mut control = SendAncillaryBuffer::new(&mut space);
        let rights = [file.as_fd()];
        assert!(control.push(SendAncillaryMessage::ScmRights(&rights)));
        assert_eq!(
            sendmsg(
                &socket,
                &[IoSlice::new(b"F")],
                &mut control,
                SendFlags::NOSIGNAL
            )
            .unwrap(),
            1
        );
        let mut control = RecvAncillaryBuffer::new(&mut space);
        let mut token = [0];
        let msg = recvmsg(
            &socket,
            &mut [IoSliceMut::new(&mut token)],
            &mut control,
            RecvFlags::CMSG_CLOEXEC,
        )
        .unwrap();
        assert!(
            !msg.flags
                .intersects(ReturnFlags::TRUNC | ReturnFlags::CTRUNC)
        );
        assert_eq!((msg.bytes, token), (1, *b"F"));
        let mut messages = control.drain();
        let Some(RecvAncillaryMessage::ScmRights(mut rights)) = messages.next() else {
            panic!("missing test mapping")
        };
        let remote = File::from(rights.next().unwrap());
        assert!(rights.next().is_none() && messages.next().is_none());
        assert!(remote.write_at(&[1], 0).is_err());
        let ring = local.connect(&remote).unwrap();
        // Both initial cursor checks must precede the first publication.
        socket.write_all(b"A").unwrap();
        socket.read_exact(&mut token).unwrap();
        assert_eq!(&token, b"A");
        Self { socket, ring }
    }

    fn send(&mut self, bytes: &[u8], split: bool) {
        if split {
            self.ring.push(&bytes[..2]).unwrap();
            self.ring.push(&bytes[2..]).unwrap();
        } else {
            self.ring.push(bytes).unwrap();
        }
        self.socket.write_all(b"D").unwrap();
    }

    fn receive(&mut self, split: bool, mut accept: impl FnMut(&[u8])) {
        let mut token = [0];
        self.socket.read_exact(&mut token).unwrap();
        assert_eq!(&token, b"D");
        let mut private = [0; SLOT_BYTES];
        for _ in 0..=usize::from(split) {
            let (n, _) = self.ring.pop(&mut private).unwrap();
            accept(&private[..n]);
        }
    }
}

#[test]
#[ignore = "re-executed by the parent over an inherited socketpair"]
fn ring_client() {
    let mut peer = Peer::open(std::io::stdin().as_fd().try_clone_to_owned().unwrap());
    for tag in 0..32 {
        let (request, kind) = match tag {
            0 => (tversion(NOTAG, 8192, b"9P2000.L"), 101),
            1 => (tattach(tag, 0, NOFID, b"", b""), 105),
            _ => (tgetattr(tag, 0), 25),
        };
        peer.send(&request, tag == 15);
        let mut reply = Vec::new();
        peer.receive(tag == 15, |part| reply.extend_from_slice(part));
        let frames = frames(&reply);
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0].kind, kind);
        assert_eq!(frames[0].tag, if tag == 0 { NOTAG } else { tag });
    }
}

#[test]
fn request_and_reply_lengths_can_straddle_slot_fifteen_and_zero() {
    let (parent, child) = socketpair(
        AddressFamily::UNIX,
        SocketType::SEQPACKET,
        SocketFlags::CLOEXEC,
        None,
    )
    .unwrap();
    let mut client = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "ring_client", "--ignored"])
        .stdin(child)
        .spawn()
        .unwrap();
    let mut peer = Peer::open(parent);
    let mut server = Harness::new();
    for tag in 0..32 {
        peer.receive(tag == 15, |part| {
            server.connection.receive(&mut server.export, part).unwrap();
            if part.len() == 2 {
                assert!(server.connection.output().is_empty());
            }
        });
        let reply = server.connection.output();
        assert!(!reply.is_empty());
        peer.send(reply, tag == 15);
        server.connection.sent(reply.len());
    }
    let until = Instant::now() + TIMEOUT;
    loop {
        if let Some(status) = client.try_wait().unwrap() {
            assert!(status.success());
            return;
        }
        if Instant::now() >= until {
            let _ = client.kill();
            let _ = client.wait();
            panic!("client failed to exit");
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}
