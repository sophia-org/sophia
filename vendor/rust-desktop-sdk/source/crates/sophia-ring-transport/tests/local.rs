#![cfg(all(
    target_os = "linux",
    target_pointer_width = "64",
    target_has_atomic = "64"
))]
use rustix::net::{
    AddressFamily, SendAncillaryBuffer, SendAncillaryMessage, SendFlags, SocketFlags, SocketType,
    sendmsg, socketpair,
};
use sophia_ring_transport::{
    Local, RingStream,
    local::{Binding, Packet},
};
use std::{
    io::{ErrorKind, IoSlice, Read, Write},
    mem::MaybeUninit,
    os::{
        fd::{AsFd, BorrowedFd},
        unix::net::UnixStream,
    },
};

fn fixtures() -> Vec<Vec<u8>> {
    include_str!("../../../spec/transport-v1.txt")
        .lines()
        .filter(|l| !l.starts_with('#'))
        .map(|l| {
            let data = l.split_whitespace().last().unwrap();
            (0..data.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&data[i..i + 2], 16).unwrap())
                .collect()
        })
        .collect()
}
fn send(socket: BorrowedFd<'_>, data: &[u8], files: &[BorrowedFd<'_>]) {
    let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(2))];
    let mut control = SendAncillaryBuffer::new(&mut space);
    if !files.is_empty() {
        assert!(control.push(SendAncillaryMessage::ScmRights(files)));
    }
    assert_eq!(
        sendmsg(
            socket,
            &[IoSlice::new(data)],
            &mut control,
            SendFlags::DONTWAIT
        )
        .unwrap(),
        data.len()
    );
}
#[test]
fn validate_all_binding_bytes_before_adopting_one_distinct_fd() {
    let v = fixtures();
    let binding = Binding::parse(&v[0]).unwrap();
    let (tx, rx) = socketpair(
        AddressFamily::UNIX,
        SocketType::SEQPACKET,
        SocketFlags::CLOEXEC,
        None,
    )
    .unwrap();
    let (_a, a) = Local::create().unwrap();
    let (_b, b) = Local::create().unwrap();
    for (direction, expected) in [(Packet::Offer, &v[1]), (Packet::Ready, &v[2])] {
        let packet = binding.packet(direction);
        assert_eq!(packet.as_slice(), expected);
        let receive = || binding.receive(rx.as_fd(), direction, &a);
        for i in 0..packet.len() {
            let mut bad = packet;
            bad[i] ^= 1;
            send(tx.as_fd(), &bad, &[b.as_fd()]);
            assert!(receive().is_err());
            send(tx.as_fd(), &packet[..i], &[b.as_fd()]);
            assert!(receive().is_err());
        }
        let mut extra = expected.clone();
        extra.push(0);
        send(tx.as_fd(), &extra, &[b.as_fd()]);
        assert!(receive().is_err());
        for files in [vec![], vec![a.as_fd()], vec![b.as_fd(), a.as_fd()]] {
            send(tx.as_fd(), &packet, &files);
            assert!(receive().is_err());
        }
        binding.send(tx.as_fd(), direction, &b).unwrap();
        let f = receive().unwrap();
        assert!(
            rustix::io::fcntl_getfd(f)
                .unwrap()
                .contains(rustix::io::FdFlags::CLOEXEC)
        );
    }
}
#[test]
fn a_visit_spends_four_fragments_even_across_short_reads() {
    let (a, fa) = Local::create().unwrap();
    let (b, fb) = Local::create().unwrap();
    let (tx, rx) = UnixStream::pair().unwrap();
    let mut out = RingStream::local(a.connect(&fb).unwrap(), tx).unwrap();
    let mut input = RingStream::local(b.connect(&fa).unwrap(), rx).unwrap();
    let mut data = vec![0; 65536];
    for n in 1..10 {
        out.begin_service();
        assert_eq!(out.write(&vec![n; 65536]).unwrap(), 16384);
        assert_eq!(out.write(&[0]).unwrap_err().kind(), ErrorKind::WouldBlock);
        input.begin_service();
        input.read_exact(&mut data[..1]).unwrap();
        assert_eq!(input.read(&mut data[1..]).unwrap(), 16383);
        assert!(data[..16384].iter().all(|b| *b == n));
        assert_eq!(
            input.read(&mut data).unwrap_err().kind(),
            ErrorKind::WouldBlock
        );
    }
}
