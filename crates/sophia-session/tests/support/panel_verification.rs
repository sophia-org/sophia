#![cfg(test)]
use super::{Admission, InitialClaim, UnixStream, verification};
use sophia_renderer_live::panel_exchange::Source;
use std::{
    io::{Read, Write},
    os::fd::AsFd,
    time::{Duration, Instant},
};

const BUDGET: Duration = Duration::from_secs(5);
const SOURCE: Source = Source {
    dev: 2,
    ino: 47,
    bytes: 184_320,
};

fn pair() -> (UnixStream, UnixStream) {
    let (link, owner) = UnixStream::pair().unwrap();
    owner.set_read_timeout(Some(BUDGET)).unwrap();
    (link, owner)
}

fn debit(owner: &mut UnixStream) {
    let mut buf = [0; 25];
    owner.read_exact(&mut buf).unwrap();
    assert_eq!(buf[0], b'E');
    for (word, expected) in
        buf[1..]
            .as_chunks::<8>()
            .0
            .iter()
            .zip([SOURCE.dev, SOURCE.ino, SOURCE.bytes])
    {
        assert_eq!(*word, expected.to_le_bytes());
    }
}

fn next(owner: &mut UnixStream, expected: u8) {
    let mut byte = [0];
    owner.read_exact(&mut byte).unwrap();
    assert_eq!(byte, [expected]);
}

fn no_check(_: InitialClaim) -> Result<bool, &'static str> {
    panic!("unexpected image decision")
}

fn pending() -> (Admission, UnixStream) {
    let (link, mut owner) = pair();
    let start = Instant::now();
    let (mut admission, register) = Admission::begin(link, start);
    assert_eq!(admission.deadline(start), Some(start + BUDGET));
    let work = std::thread::spawn(move || register(SOURCE, start + BUDGET));
    debit(&mut owner);
    // While the worker is waiting the owner can still turn. No claim or
    // permission can arrive through the yet-untransferred link.
    assert_eq!(admission.turn(Instant::now(), no_check), Ok(false));
    owner.write_all(b"A").unwrap();
    assert!(work.join().unwrap());
    let mut claim = [0xa5; 144];
    claim[..8].copy_from_slice(&SOURCE.dev.to_le_bytes());
    claim[8..16].copy_from_slice(&SOURCE.ino.to_le_bytes());
    for chunk in claim.chunks(9) {
        owner.write_all(chunk).unwrap();
        let now = Instant::now();
        assert_eq!(admission.turn(now, no_check), Ok(false));
        assert!(admission.deadline(now).unwrap() <= now + Duration::from_millis(4));
    }
    next(&mut owner, b'P');
    owner.write_all(b"W").unwrap();
    assert_eq!(admission.turn(Instant::now(), no_check), Ok(false));
    let mut seen = None;
    assert_eq!(
        admission.turn(Instant::now(), |claim| {
            assert_eq!((claim.dev, claim.ino), (SOURCE.dev, SOURCE.ino));
            assert_eq!(claim.discovery, [0xa5; 128]);
            seen = Some(claim);
            Ok(false)
        }),
        Ok(false)
    );
    assert!(seen.is_some());
    assert!(!admission.check_before_service());
    (admission, owner)
}

fn decision(yes: bool) -> (Admission, UnixStream) {
    let (mut admission, mut owner) = pending();
    assert_eq!(
        admission.turn(Instant::now(), |claim| {
            assert_eq!(claim.discovery, [0xa5; 128]);
            assert_eq!((claim.dev, claim.ino), (2, 47));
            if yes { Ok(true) } else { Err("sheet_refused") }
        }),
        Ok(false)
    );
    next(&mut owner, if yes { b'Y' } else { b'N' });
    assert!(admission.check_before_service());
    assert_eq!(admission.turn(Instant::now(), no_check), Ok(false));
    (admission, owner)
}

#[test]
fn registration_and_exact_receipt_precede_service_then_idle() {
    let (mut admission, mut owner) = decision(true);
    owner.write_all(b"I").unwrap();
    assert_eq!(admission.turn(Instant::now(), no_check), Ok(true));
    assert_eq!(admission.deadline(Instant::now()), None);
    assert_eq!(admission.turn(Instant::now() + BUDGET, no_check), Ok(true));
    drop(owner);
    assert_eq!(
        admission.turn(Instant::now(), no_check),
        Err("verifier_lost")
    );
}

#[test]
fn only_a_received_refusal_closes_as_sheet_refused() {
    let (mut admission, mut owner) = decision(false);
    owner.write_all(b"R").unwrap();
    assert_eq!(
        admission.turn(Instant::now(), no_check),
        Err("sheet_refused")
    );
    assert_eq!(admission.deadline(Instant::now()), None);
    for (yes, wrong) in [
        (true, &b"R"[..]),
        (true, b"II"),
        (false, b"I"),
        (false, b"RR"),
    ] {
        let (mut admission, mut owner) = decision(yes);
        owner.write_all(wrong).unwrap();
        assert_eq!(
            admission.turn(Instant::now(), no_check),
            Err("verifier_lost")
        );
    }
    for yes in [false, true] {
        let (mut admission, owner) = decision(yes);
        drop(owner);
        assert_eq!(
            admission.turn(Instant::now(), no_check),
            Err("verifier_lost")
        );
    }
}

#[test]
fn pending_and_receipt_never_renew_the_login_deadline() {
    for (mut admission, _owner) in [pending(), decision(true), decision(false)] {
        assert_eq!(
            admission.turn(Instant::now() + BUDGET, no_check),
            Err("verifier_timeout")
        );
        assert_eq!(admission.deadline(Instant::now()), None);
    }
}

#[test]
fn refusal_or_stop_during_debit_cannot_return_the_channel() {
    for stop in [false, true] {
        let (link, mut owner) = pair();
        let now = Instant::now();
        let (mut admission, register) = Admission::begin(link, now);
        let work = std::thread::spawn(move || register(SOURCE, now + BUDGET));
        debit(&mut owner);
        if stop {
            admission.stop();
            owner.write_all(b"A").unwrap();
        } else {
            owner.write_all(b"N").unwrap();
        }
        assert!(!work.join().unwrap());
        assert_eq!(
            admission.turn(Instant::now(), no_check),
            Err("verifier_lost")
        );
    }
}

#[test]
fn invalid_or_expired_registration_never_writes() {
    let (link, mut owner) = pair();
    let now = Instant::now();
    for (ino, bytes, until) in [
        (0, 1, now + BUDGET),
        (1, 0, now + BUDGET),
        (1, 4_194_305, now + BUDGET),
        (1, 1, now),
    ] {
        assert!(!verification::register(link.as_fd(), 2, ino, bytes, until));
    }
    drop(link);
    assert_eq!(owner.read(&mut [0; 1]).unwrap(), 0);
}

#[test]
fn a_closed_verifier_wakes_an_idle_accepted_panel_without_a_timer() {
    use rustix::event::{PollFlags, Timespec, poll};
    let (mut admission, mut owner) = decision(true);
    owner.write_all(b"I").unwrap();
    assert_eq!(admission.turn(Instant::now(), no_check), Ok(true));
    assert_eq!(admission.deadline(Instant::now()), None);
    {
        let mut fds = [admission.wait_fd().unwrap()];
        assert_eq!(poll(&mut fds, Some(&Timespec::default())).unwrap(), 0);
        drop(owner);
        assert_eq!(poll(&mut fds, Some(&Timespec::default())).unwrap(), 1);
        assert!(
            fds[0]
                .revents()
                .intersects(PollFlags::RDHUP | PollFlags::HUP)
        );
    }
    assert_eq!(
        admission.turn(Instant::now(), no_check),
        Err("verifier_lost")
    );
    assert!(admission.wait_fd().is_none());
}
