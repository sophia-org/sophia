//! Exercise the private startup handoff with independent descriptor records.
use super::*;
use std::{
    io::{Read, Write},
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

fn send(parent: &UnixStream, bytes: &[u8], fds: &[BorrowedFd<'_>]) {
    use rustix::net::{SendAncillaryBuffer, SendAncillaryMessage, SendFlags, sendmsg};
    use std::io::IoSlice;
    let mut storage = [std::mem::MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(3))];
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
    use rustix::fs::{Mode, OFlags, open};
    let (parent, child) = UnixStream::pair().unwrap();
    let node = open("/tmp", OFlags::PATH | OFlags::CLOEXEC, Mode::empty()).unwrap();
    let file = std::fs::File::open("/dev/null").unwrap();
    let (console, _owner) = UnixStream::pair().unwrap();
    let mut header = [0; 33];
    header[0] = 2 | (count << 2);
    send(
        &parent,
        &header,
        &[file.as_fd(), console.as_fd(), node.as_fd()],
    );
    for (agent, key, fd) in records {
        send(&parent, &[&agent.to_le_bytes()[..], key].concat(), &[*fd]);
    }
    parent.shutdown(std::net::Shutdown::Write).unwrap();
    SessionHandoff::receive(child)
}

#[test]
fn only_distinct_quiet_pairs_can_reach_their_own_agent_once() {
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
    let mut h = handoff(2, &pair).unwrap();
    for id in [2, 1] {
        let agent = NonZeroU64::new(id).unwrap();
        assert!(h.take_assistant(agent).unwrap().public_key() == [id as u8; 32]);
        assert!(h.take_assistant(agent).is_none());
    }
    owner.write_all(b"!").unwrap();
    assert!(handoff(2, &pair).is_err());
}

fn request() -> Challenge {
    let mut statement = presenter_wire::statement(sophia_factotum::operator::Purpose::Enroll);
    statement.channel = Channel::Launch {
        principal: 42,
        namespace: 2,
        audience: 2,
        launch: 3,
    };
    Challenge {
        statement,
        nonce: [7; 32],
    }
}

fn link(ch: &Challenge, wire: &UnixStream) -> AssistantLink {
    handoff(1, &[(42, ch.statement.policy.key, wire.as_fd())])
        .unwrap()
        .take_assistant(NonZeroU64::new(42).unwrap())
        .unwrap()
}

#[test]
fn a_failed_signer_exchange_is_terminal() {
    let ch = request();
    let digest = ch.statement.binding().unwrap();
    for timeout in [true, false] {
        let (wire, mut signer) = UnixStream::pair().unwrap();
        let mut endpoint = link(&ch, &wire);
        drop(wire);
        let deadline = Instant::now() + Duration::from_millis(40);
        let asked = if timeout { digest } else { [0; 32] };
        assert!(endpoint.request(&ch, asked, deadline).is_err());
        assert!(
            endpoint
                .request(&ch, digest, Instant::now() + Duration::from_secs(1))
                .is_err()
        );
        let mut bytes = Vec::new();
        signer.read_to_end(&mut bytes).unwrap();
        assert_eq!(bytes.len(), if timeout { 104 } else { 0 });
    }
}

#[test]
fn signer_exit_refuses_the_reply_even_with_both_sockets_retained() {
    let (mut process, mut barrier, wire, mut retained) = owner::creator_pair();
    let ch = request();
    let mut endpoint = link(&ch, &wire);
    let deadline = Instant::now() + Duration::from_secs(4);
    std::thread::scope(|scope| {
        let worker =
            scope.spawn(|| endpoint.request(&ch, ch.statement.binding().unwrap(), deadline));
        retained
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let mut bytes = [0; 104];
        retained.read_exact(&mut bytes).unwrap();
        assert!(bytes[40..72] == ch.statement.binding().unwrap() && bytes[72..] == ch.nonce);
        barrier.write_all(b"X").unwrap();
        assert!(process.wait().unwrap().success());
        let proof = Signer::new(42).sign(&ch);
        retained
            .write_all(&(proof.len() as u32).to_le_bytes())
            .unwrap();
        retained.write_all(&proof).unwrap();
        assert!(worker.join().unwrap().is_err());
    });
}
