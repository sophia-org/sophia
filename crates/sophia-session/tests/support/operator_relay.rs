//! The relay owns the far end of the watch even after the report socket closes.
use super::*;
use rustix::net::{AddressFamily, SocketFlags, SocketType, socketpair};
use sophia_factotum::operator::Purpose;
use std::io::Write;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::os::unix::net::UnixStream;

#[cfg(all(feature = "assistant-login", feature = "operator-trial"))]
#[path = "operator_relay_service.rs"]
mod service;

fn pair() -> (OwnedFd, OwnedFd) {
    socketpair(
        AddressFamily::UNIX,
        SocketType::SEQPACKET,
        SocketFlags::CLOEXEC,
        None,
    )
    .unwrap()
}

fn registration() -> RelayRegistration {
    RelayRegistration {
        pid: std::process::id(),
        uid: rustix::process::geteuid().as_raw(),
        device_key: Signer::new(42).key().public.0,
        host_key_sha256: [3; 32],
    }
}

fn report(id: &[u8]) -> Vec<u8> {
    let r = registration();
    [
        b"SOPHRL01A".as_slice(),
        &r.device_key,
        &r.host_key_sha256,
        id,
    ]
    .concat()
}

#[test]
fn fresh_relay_receipts_still_require_a_new_transport_and_live_watch() {
    let (_f, mut seat, lock, catalog) = fixture();
    let signer = Signer::new(42);
    signer.enroll(&mut seat, signer.policy(catalog.clone()), &lock, &catalog);
    let receive = |id: &[u8]| {
        let (watch, signal) = UnixStream::pair().unwrap();
        let (tx, rx) = pair();
        handoff::send(&tx, &report(id), &[watch.as_fd()]);
        let end = Instant::now() + Duration::from_secs(1);
        let peer = registration().receive(rx, Purpose::Admit, end).unwrap();
        (peer, signal)
    };
    for n in [32, 48, 64] {
        let id = vec![7; n];
        let (peer, signal) = receive(&id);
        seat.begin(signer.request(), peer, &lock, &catalog).unwrap();
        let ch = challenge(&mut seat, &lock, &catalog);
        assert!(
            matches!(&ch.statement.channel, Channel::Ssh { session_id, .. } if *session_id == id)
        );
        signal.shutdown(std::net::Shutdown::Write).unwrap();
        seat.observe(&lock, catalog.generation);
        assert!(!seat.admission_pending());
        let (repeated, _signal) = receive(&id);
        assert!(
            seat.begin(signer.request(), repeated, &lock, &catalog)
                .is_err()
        );
    }
}

#[test]
fn a_transport_report_cannot_change_purpose_at_handoff_or_at_admission() {
    let (_f, mut seat, lock, catalog) = fixture();
    let signer = Signer::new(42);
    signer.enroll(&mut seat, signer.policy(catalog.clone()), &lock, &catalog);
    let (watch, _signal) = UnixStream::pair().unwrap();
    let mut packet = report(&[7; 32]);
    let receive = |purpose, bytes: &[u8]| {
        let (tx, rx) = pair();
        handoff::send(&tx, bytes, &[watch.as_fd()]);
        registration().receive(rx, purpose, Instant::now() + Duration::from_secs(1))
    };
    let enroll = Request::Enroll(signer.policy(catalog.clone()));
    let peer = receive(Purpose::Admit, &packet).unwrap();
    assert!(seat.begin(enroll, peer, &lock, &catalog).is_err());
    packet[8] = b'E';
    assert!(receive(Purpose::Admit, &packet).is_err());
    let peer = receive(Purpose::Enroll, &packet).unwrap();
    assert!(seat.begin(signer.request(), peer, &lock, &catalog).is_err());
    assert!(!seat.admission_pending());
}

#[test]
fn relay_receipt_requires_exact_pins_and_one_quiet_watch_from_the_expected_process() {
    let expected = registration();
    let packet = report(&[7; 32]);
    let (watch, mut signal) = UnixStream::pair().unwrap();
    let receive = |r: RelayRegistration, message: &[u8], descriptors: &[BorrowedFd<'_>]| {
        let (tx, rx) = pair();
        handoff::send(&tx, message, descriptors);
        r.receive(rx, Purpose::Admit, Instant::now() + Duration::from_secs(1))
    };
    let fds = [watch.as_fd()];
    assert!(receive(expected, &packet, &fds).is_ok());
    let mut wrong = expected;
    wrong.pid = if expected.pid == 1 { 2 } else { 1 };
    assert!(receive(wrong, &packet, &fds).is_err());
    wrong = expected;
    wrong.uid ^= 1;
    assert!(receive(wrong, &packet, &fds).is_err());
    for i in [0, 8, 9, 41] {
        let mut changed = packet.clone();
        changed[i] ^= 1;
        assert!(receive(expected, &changed, &fds).is_err(), "offset {i}");
    }
    for bad in [vec![0; 32], vec![1; 31], vec![1; 33], vec![1; 65]] {
        assert!(receive(expected, &report(&bad), &fds).is_err());
    }
    assert!(receive(expected, &packet, &[watch.as_fd(), signal.as_fd()]).is_err());
    assert!(receive(expected, &packet, &[pair().0.as_fd()]).is_err());
    signal.write_all(b"!").unwrap();
    assert!(receive(expected, &packet, &fds).is_err());
    let (dead, other) = UnixStream::pair().unwrap();
    other.shutdown(std::net::Shutdown::Both).unwrap();
    assert!(receive(expected, &packet, &[dead.as_fd()]).is_err());
}

#[test]
fn relay_receipt_is_one_packet_before_the_deadline() {
    let (watch, _signal) = UnixStream::pair().unwrap();
    let packet = report(&[7; 32]);
    let receive = |tx: &OwnedFd, rx: OwnedFd, end| {
        handoff::send(tx, &packet, &[watch.as_fd()]);
        registration().receive(rx, Purpose::Admit, end)
    };
    let (tx, rx) = pair();
    assert!(receive(&tx, rx, Instant::now()).is_err());
    let end = Instant::now() + Duration::from_secs(1);
    let (tx, rx) = pair();
    handoff::send(&tx, &packet, &[watch.as_fd()]);
    assert!(receive(&tx, rx, end).is_err());
    let (tx, rx) = pair();
    handoff::send(&tx, &packet, &[watch.as_fd()]);
    rustix::net::shutdown(&tx, rustix::net::Shutdown::Write).unwrap();
    assert!(registration().receive(rx, Purpose::Admit, end).is_err());
    let (tx, rx) = UnixStream::pair().unwrap();
    assert!(receive(&tx.into(), rx.into(), end).is_err());
    let (tx, rx) = pair();
    rustix::net::send(&tx, &packet, rustix::net::SendFlags::empty()).unwrap();
    assert!(registration().receive(rx, Purpose::Admit, end).is_err());
}
