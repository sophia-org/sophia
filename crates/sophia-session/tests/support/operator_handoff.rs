//! Exercise the private startup handoff with independent descriptor records.
use super::*;
use std::{
    io::Write,
    os::{
        fd::{AsFd, BorrowedFd},
        unix::net::UnixStream,
    },
};

pub(super) fn send_handoff(
    fds: &[std::os::fd::BorrowedFd<'_>],
    tag: u8,
    len: usize,
    end: bool,
    digest: u8,
) -> io::Result<SessionHandoff> {
    let (parent, child) = UnixStream::pair().unwrap();
    let mut header = [digest; 34];
    header[0] = tag;
    send(&parent, &header[..len], fds);
    if end {
        parent.shutdown(std::net::Shutdown::Write).unwrap();
    }
    SessionHandoff::receive(child)
}

#[test]
fn handoff_requires_exact_header_descriptors_and_end_of_request() {
    let file = std::fs::File::open("/dev/null").unwrap();
    let (console, _owner) = UnixStream::pair().unwrap();
    let fds = [file.as_fd(), console.as_fd(), file.as_fd()];
    for (tag, len, count, end, digest) in [
        (0, 32, 2, true, 0),
        (0, 34, 2, true, 0),
        (0, 33, 1, true, 0),
        (0, 33, 2, false, 0),
        (0, 33, 2, true, 1),
        (2, 33, 2, true, 0),
        (2, 33, 3, true, 0),
        (0, 33, 3, true, 0),
        (4, 33, 2, true, 0),
    ] {
        assert!(send_handoff(&fds[..count], tag, len, end, digest).is_err());
    }
}

pub(super) fn send(parent: &impl AsFd, bytes: &[u8], fds: &[BorrowedFd<'_>]) {
    use rustix::net::{SendAncillaryBuffer, SendAncillaryMessage, SendFlags, sendmsg};
    use std::io::IoSlice;
    let mut storage = [std::mem::MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(4))];
    let mut control = SendAncillaryBuffer::new(&mut storage);
    assert!(control.push(SendAncillaryMessage::ScmRights(fds)));
    assert_eq!(
        sendmsg(
            parent,
            &[IoSlice::new(bytes)],
            &mut control,
            SendFlags::NOSIGNAL
        )
        .unwrap(),
        bytes.len()
    );
}

fn handoff(count: u8, records: &[(u64, [u8; 32], BorrowedFd<'_>)]) -> io::Result<SessionHandoff> {
    let file = std::fs::File::open("/dev/null").unwrap();
    let (console, _owner) = UnixStream::pair().unwrap();
    with_channels(count, records, file.as_fd(), &console)
}

pub(super) fn with_channels(
    count: u8,
    records: &[(u64, [u8; 32], BorrowedFd<'_>)],
    file: BorrowedFd<'_>,
    console: &UnixStream,
) -> io::Result<SessionHandoff> {
    with_instructions(count, records, file, console, None)
}

fn with_instructions(
    count: u8,
    records: &[(u64, [u8; 32], BorrowedFd<'_>)],
    file: BorrowedFd<'_>,
    console: &UnixStream,
    instructions: Option<BorrowedFd<'_>>,
) -> io::Result<SessionHandoff> {
    use rustix::fs::{Mode, OFlags, open};
    let (parent, child) = UnixStream::pair().unwrap();
    let node = open("/tmp", OFlags::PATH | OFlags::CLOEXEC, Mode::empty()).unwrap();
    let mut header = [0; 33];
    header[0] = 2 | (count << 2);
    send(
        &parent,
        &header,
        &[file.as_fd(), console.as_fd(), node.as_fd()],
    );
    for (agent, key, fd) in records {
        let mut rights = vec![*fd];
        rights.extend(instructions);
        send(&parent, &[&agent.to_le_bytes()[..], key].concat(), &rights);
    }
    parent.shutdown(std::net::Shutdown::Write).unwrap();
    SessionHandoff::receive(child)
}

#[test]
fn registration_requires_one_signer_and_a_separate_packet_channel() {
    use rustix::net::{AddressFamily, SocketFlags, SocketType, socketpair};
    let file = std::fs::File::open("/dev/null").unwrap();
    let (console, _owner) = UnixStream::pair().unwrap();
    let (a, _a) = UnixStream::pair().unwrap();
    let (b, _b) = UnixStream::pair().unwrap();
    let (packet, _launcher) = socketpair(
        AddressFamily::UNIX,
        SocketType::SEQPACKET,
        SocketFlags::CLOEXEC,
        None,
    )
    .unwrap();
    let records = [(1, [1; 32], a.as_fd()), (2, [2; 32], b.as_fd())];
    let receive = |n: u8, fd| {
        with_instructions(
            n,
            &records[..usize::from(n)],
            file.as_fd(),
            &console,
            Some(fd),
        )
    };
    assert!(receive(1, b.as_fd()).is_err());
    assert!(receive(2, packet.as_fd()).is_err());
    let mut handoff = receive(1, packet.as_fd()).unwrap();
    assert!(handoff.take_program().is_err());
}

#[test]
fn personal_entry_refuses_a_headless_session_before_opening_the_handoff() {
    let startup = handoff(0, &[]).unwrap();
    let error = crate::run_assistant_session(&["--no-config".into()], startup).unwrap_err();
    assert_eq!(
        error.to_string(),
        "personal review requires protected native startup"
    );
}

#[test]
fn only_distinct_quiet_pairs_can_reach_their_own_agent() {
    let (a, _owner) = UnixStream::pair().unwrap();
    let (b, mut owner) = UnixStream::pair().unwrap();
    let file = std::fs::File::open("/dev/null").unwrap();
    let pair = [(1, [1; 32], a.as_fd()), (2, [2; 32], b.as_fd())];
    for count in [0, 1, 3, 17] {
        assert!(handoff(count, &pair).is_err());
    }
    for wrong in [
        (0, [2; 32], b.as_fd()),
        (2, [0; 32], b.as_fd()),
        (1, [2; 32], b.as_fd()),
        (2, [1; 32], b.as_fd()),
        (2, [2; 32], a.as_fd()),
        (2, [2; 32], file.as_fd()),
    ] {
        assert!(handoff(2, &[pair[0], wrong]).is_err());
    }
    let h = handoff(2, &pair).unwrap();
    for id in [2, 1] {
        let agent = NonZeroU64::new(id).unwrap();
        assert!(h.assistant_key(agent).unwrap() == [id as u8; 32]);
    }
    owner.write_all(b"!").unwrap();
    assert!(handoff(2, &pair).is_err());
}
