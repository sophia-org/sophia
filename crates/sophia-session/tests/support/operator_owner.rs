//! Independent local owner on a private pair. The signer has no approval endpoint.
use super::*;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
#[path = "operator_review.rs"]
mod review;

pub(super) fn console(seat: &mut AuthenticatedSeat) -> UnixStream {
    let (session, owner) = UnixStream::pair().unwrap();
    owner
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    seat.bind_owner(session).unwrap();
    review::pin(seat);
    assert!(seat.bind_owner(owner.try_clone().unwrap()).is_err());
    owner
}

fn request(
    seat: &mut AuthenticatedSeat,
    display: &mut TrialDisplay,
    owner: &UnixStream,
    lock: &SessionLockState,
    catalog: &ControlCatalog,
    stage: &str,
) -> [u8; 16] {
    let receipt = seat.present_on(display).unwrap().unwrap();
    assert!(
        seat.poll_owner(receipt, None, lock, catalog)
            .unwrap()
            .is_none()
    );
    let mut line = String::new();
    BufReader::new(owner).read_line(&mut line).unwrap();
    let frame: serde_json::Value = serde_json::from_str(&line).unwrap();
    assert_eq!(frame["stage"], stage);
    assert_eq!(frame["principal"]["agent"], 42);
    assert_eq!(frame["profile"], "Assistant");
    assert_eq!(frame["desktop"], "Personal");
    assert_eq!(frame["commands"], serde_json::json!(["focus next"]));
    serde_json::from_value(frame["receipt"].clone()).unwrap()
}

pub(super) fn standing_grant(
    seat: &mut AuthenticatedSeat,
    display: &mut TrialDisplay,
    owner: &mut UnixStream,
    lock: &SessionLockState,
    c: &ControlCatalog,
) -> (Box<Indicator>, AdminClient) {
    let admit = request(seat, display, owner, lock, c, "admit");
    owner.write_all(&[&b"S"[..], &admit].concat()).unwrap();
    assert!(
        seat.poll_owner(display.receipt(), None, lock, c)
            .unwrap()
            .is_none()
    );
    assert!(seat.poll_owner(display.receipt(), None, lock, c).is_err());
    let active = request(seat, display, owner, lock, c, "active");
    owner.write_all(&[&b"V"[..], &active].concat()).unwrap();
    let Some(OwnerEvent::Granted(indicator, streams)) =
        seat.poll_owner(display.receipt(), None, lock, c).unwrap()
    else {
        panic!("missing grant")
    };
    (
        indicator,
        AdminClient::over(streams.commands.unwrap()).unwrap(),
    )
}

// The child creates the console, then leaves both descriptors with this
// test process. This keeps the socket connected after its creator exits.
#[test]
#[ignore = "private console creator for presenter_exit_ends_review_and_grant"]
fn presenter_child() {
    use rustix::net::{SendAncillaryBuffer, SendAncillaryMessage, SendFlags, sendmsg};
    use std::io::{IoSlice, Read};
    use std::os::fd::AsFd;
    let (session, owner) = UnixStream::pair().unwrap();
    let fds = [session.as_fd(), owner.as_fd()];
    let mut storage = [std::mem::MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(2))];
    let mut ancillary = SendAncillaryBuffer::new(&mut storage);
    assert!(ancillary.push(SendAncillaryMessage::ScmRights(&fds)));
    let mut barrier = UnixStream::from(std::io::stdin().as_fd().try_clone_to_owned().unwrap());
    assert_eq!(
        sendmsg(
            &barrier,
            &[IoSlice::new(b"C")],
            &mut ancillary,
            SendFlags::NOSIGNAL
        )
        .unwrap(),
        1
    );
    barrier
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    let mut done = [0];
    barrier.read_exact(&mut done).unwrap();
    assert_eq!(done, *b"X");
}

#[test]
fn presenter_exit_ends_review_and_grant() {
    use std::os::fd::{AsFd, OwnedFd};
    use std::process::Command;
    let module = module_path!().split_once("::").unwrap().1;
    for during_review in [true, false] {
        let (_f, mut seat, lock, c) = fixture();
        let (mut barrier, child) = UnixStream::pair().unwrap();
        let mut presenter = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "--ignored",
                &format!("{module}::presenter_child"),
            ])
            .stdin(OwnedFd::from(child))
            .spawn()
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(4);
        let mut tag = [0];
        let mut pair = loop {
            match sophia_linux_peer::receive_rights(barrier.as_fd(), &mut tag) {
                Ok(r) => break r,
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    assert!(Instant::now() < deadline);
                    std::thread::sleep(Duration::from_millis(1));
                }
                Err(e) => panic!("console transfer: {e}"),
            }
        };
        assert_eq!((tag, pair.bytes, pair.count), (*b"C", 1, 2));
        let session = UnixStream::from(pair.descriptors[0].take().unwrap());
        let mut owner = UnixStream::from(pair.descriptors[1].take().unwrap());
        owner
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        seat.bind_owner(session).unwrap();
        review::pin(&mut seat);
        let who = Signer::new(42);
        let mut display = TrialDisplay::new();
        who.prove(&mut seat, Request::Enroll(who.policy(c.clone())), &lock, &c);
        let enroll = request(&mut seat, &mut display, &owner, &lock, &c, "enroll");
        owner.write_all(&[&b"E"[..], &enroll].concat()).unwrap();
        review::confirm(&mut seat);
        let mut exit = || {
            barrier.write_all(b"X").unwrap();
            assert!(presenter.wait().unwrap().success());
        };
        if during_review {
            exit();
            assert!(seat.poll_owner(display.receipt(), None, &lock, &c).is_err());
            assert!(!seat.needs_notice());
        } else {
            assert!(matches!(
                seat.poll_owner(display.receipt(), None, &lock, &c),
                Ok(Some(OwnerEvent::Enrolled))
            ));
            who.prove(&mut seat, who.request(), &lock, &c);
            let (_indicator, mut client) =
                standing_grant(&mut seat, &mut display, &mut owner, &lock, &c);
            assert_eq!(client.commands().unwrap(), c);
            exit();
            assert!(client.commands().is_err());
        }
        // The seat retains its endpoint. Neither refusal was caused by EOF.
        owner.write_all(b"!").unwrap();
    }
}

#[test]
fn explicit_decisions_require_their_stage_and_a_live_local_owner() {
    let (_f, mut seat, lock, c) = fixture();
    let mut owner = console(&mut seat);
    let mut display = TrialDisplay::new();
    let who = Signer::new(42);
    let s = who.prove(&mut seat, Request::Enroll(who.policy(c.clone())), &lock, &c);
    let enroll = request(&mut seat, &mut display, &owner, &lock, &c, "enroll");
    assert!(
        seat.settle_visible(
            display.receipt(),
            &s,
            Decision::ConfirmEnrollment,
            &lock,
            &c
        )
        .is_err()
    );
    owner.write_all(b"E").unwrap();
    assert!(
        seat.poll_owner(display.receipt(), None, &lock, &c)
            .unwrap()
            .is_none()
    );
    owner.write_all(&enroll).unwrap();
    // A complete positive reply is held until fresh local confirmation.
    assert!(
        seat.poll_owner(display.receipt(), None, &lock, &c)
            .unwrap()
            .is_none()
    );
    review::confirm(&mut seat);
    assert!(matches!(
        seat.poll_owner(display.receipt(), None, &lock, &c),
        Ok(Some(OwnerEvent::Enrolled))
    ));

    who.prove(&mut seat, who.request(), &lock, &c);
    let (_indicator, mut client) = standing_grant(&mut seat, &mut display, &mut owner, &lock, &c);
    assert_eq!(client.commands().unwrap(), c);
    drop(owner);
    // No intervening owner turn.
    assert!(client.commands().is_err());
}

#[test]
fn a_refused_replayed_or_wrong_stage_answer_spends_the_review() {
    let (_f, mut seat, lock, c) = fixture();
    let mut owner = console(&mut seat);
    let mut display = TrialDisplay::new();
    let who = Signer::new(42);
    let mut old: Option<[u8; 16]> = None;
    for action in [b'D', b'V', b'A', b'S', b'E'] {
        who.prove(&mut seat, Request::Enroll(who.policy(c.clone())), &lock, &c);
        let challenge = request(&mut seat, &mut display, &owner, &lock, &c, "enroll");
        owner.write_all(&[action]).unwrap();
        owner
            .write_all(if action == b'E' {
                old.as_ref().unwrap()
            } else {
                &challenge
            })
            .unwrap();
        old = Some(challenge);
        assert!(seat.poll_owner(display.receipt(), None, &lock, &c).is_err());
        assert!(!seat.needs_notice());
        assert!(seat.begin(who.request(), who.peer(), &lock, &c).is_err());
    }
}

#[test]
fn stop_withdraws_standing_consent_and_a_fresh_approval_cannot_confirm_visibility() {
    let (_f, mut seat, lock, c) = fixture();
    let mut owner = console(&mut seat);
    let mut display = TrialDisplay::new();
    let who = Signer::new(42);
    who.prove(&mut seat, Request::Enroll(who.policy(c.clone())), &lock, &c);
    let enroll = request(&mut seat, &mut display, &owner, &lock, &c, "enroll");
    owner.write_all(&[&b"E"[..], &enroll].concat()).unwrap();
    review::confirm(&mut seat);
    assert!(matches!(
        seat.poll_owner(display.receipt(), None, &lock, &c),
        Ok(Some(OwnerEvent::Enrolled))
    ));
    seat.stop(who.principal());
    for action in [b'S', b'A'] {
        who.prove(&mut seat, who.request(), &lock, &c);
        let receipt = request(&mut seat, &mut display, &owner, &lock, &c, "admit");
        owner.write_all(&[action]).unwrap();
        owner.write_all(&receipt).unwrap();
        let result = seat.poll_owner(display.receipt(), None, &lock, &c);
        if action == b'S' {
            assert!(result.is_err());
        } else {
            assert!(result.unwrap().is_none());
            review::confirm(&mut seat);
            assert!(
                seat.poll_owner(display.receipt(), None, &lock, &c)
                    .unwrap()
                    .is_none()
            );
            let current = request(&mut seat, &mut display, &owner, &lock, &c, "active");
            assert_ne!(current, receipt);
            owner.write_all(&[&b"V"[..], &receipt].concat()).unwrap();
            assert!(seat.poll_owner(display.receipt(), None, &lock, &c).is_err());
        }
        assert!(!seat.needs_notice());
    }
}

#[test]
fn no_consent_from_queued_bytes_or_a_closed_console() {
    for extra in [true, false] {
        let (_f, mut seat, lock, c) = fixture();
        let mut owner = console(&mut seat);
        let who = Signer::new(42);
        let mut display = TrialDisplay::new();
        who.prove(&mut seat, Request::Enroll(who.policy(c.clone())), &lock, &c);
        let receipt = request(&mut seat, &mut display, &owner, &lock, &c, "enroll");
        owner.write_all(&[&b"E"[..], &receipt].concat()).unwrap();
        if extra {
            owner.write_all(b"A").unwrap();
        } else {
            drop(owner);
        }
        assert!(seat.poll_owner(display.receipt(), None, &lock, &c).is_err());
        assert!(!seat.needs_notice());
    }
}
