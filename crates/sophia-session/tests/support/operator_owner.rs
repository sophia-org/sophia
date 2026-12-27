//! Independent local owner on a private pair. The signer has no approval endpoint.
use super::*;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
#[path = "operator_review.rs"]
pub(super) mod review;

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

/// Another test may fork at any time, and its child holds a copy of the socket
/// until it executes. So a close alone does not always end the connection.
fn hang_up(owner: UnixStream) {
    owner.shutdown(std::net::Shutdown::Both).unwrap();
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
    if stage != "active" {
        let shown = display.receipt();
        let lines = shown.presented_lines();
        let standing = frame["consent"] == "AlwaysAllowWhileUnlocked";
        let purpose = if stage == "enroll" {
            "Review enrollment"
        } else {
            "Review control"
        };
        assert_eq!(
            lines[0],
            format!("{purpose}  |  Agent 42  |  Personal  |  Assistant")
        );
        assert_eq!(
            lines[1],
            format!("Key fingerprint  |  {}", frame["key"].as_str().unwrap())
        );
        assert_eq!(
            lines[2],
            format!(
                "Credential {}  |  Expires at Unix time {}  |  Up to 60 min left at review",
                frame["credential"], frame["expires"],
            )
        );
        let consent = if standing {
            "Always allow while unlocked"
        } else {
            "Ask every time"
        };
        assert_eq!(lines[3], format!("Consent  |  {consent}"));
        assert_eq!(
            lines[4],
            format!("SSH host SHA256 (hex)  |  {}", "03".repeat(32))
        );
        if stage == "admit" {
            assert_eq!(
                lines[5],
                format!("This invocation  |  Up to {} ms", frame["lease"])
            );
        }
        let instruction = if stage == "admit" && standing {
            "Standing access can start without F12. For one use hold F12 1-5 s and release. Pause stops."
        } else {
            "Hold F12 for 1-5 seconds and release to confirm. Pause stops."
        };
        assert_eq!(
            &lines[5 + usize::from(stage == "admit")..],
            [
                "No window inspection",
                "Allowed commands: 1  |  Catalog 5",
                "  > focus next",
                instruction,
            ]
        );
    }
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
fn a_stalled_signer_cannot_prevent_stop_or_answer_after_it() {
    let (_f, mut seat, lock, c) = fixture();
    let _owner = console(&mut seat);
    let who = Signer::new(42);
    let start = |seat: &mut AuthenticatedSeat| {
        seat.begin(
            Request::Enroll(who.policy(c.clone())),
            who.peer(),
            &lock,
            &c,
        )
        .unwrap();
    };
    start(&mut seat);
    let held = challenge(&mut seat, &lock, &c);
    let idle = |_: Challenge| panic!("repeated challenge");
    for _ in 0..8 {
        assert!(
            seat.admission_turn(&lock, &c, None, None, None, idle)
                .unwrap()
                .is_none()
        );
    }
    assert!(seat.stop_current());
    let late = (held.statement.attempt, who.sign(&held));
    assert!(
        seat.admission_turn(&lock, &c, None, None, Some(late), idle)
            .is_err()
    );
    assert!(!seat.needs_notice());
    start(&mut seat);
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        assert!(Instant::now() < deadline);
        if let Err(error) = seat.admission_turn(&lock, &c, None, None, None, |ch| {
            assert!(ch.statement.attempt > held.statement.attempt);
            Err(io::ErrorKind::BrokenPipe.into())
        }) {
            assert_eq!(error.kind(), io::ErrorKind::BrokenPipe);
            break;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(!seat.stop_current());
    assert!(!seat.needs_notice());
}

pub(super) fn creator_pair() -> (std::process::Child, UnixStream, UnixStream, UnixStream) {
    use std::os::fd::{AsFd, OwnedFd};
    use std::process::Command;
    let module = module_path!().split_once("::").unwrap().1;
    let (barrier, child) = UnixStream::pair().unwrap();
    let presenter = Command::new(std::env::current_exe().unwrap())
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
    let owner = UnixStream::from(pair.descriptors[1].take().unwrap());
    (presenter, barrier, session, owner)
}

#[test]
fn presenter_exit_ends_review_and_grant() {
    for during_review in [true, false] {
        let (_f, mut seat, lock, c) = fixture();
        let (mut presenter, mut barrier, session, mut owner) = creator_pair();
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
    let _held_by_a_fork = owner.try_clone().unwrap();
    hang_up(owner);
    // No intervening owner turn.
    assert!(client.commands().is_err());
}

#[test]
fn cancelled_question_drains_only_a_matching_decline_or_expected_button_answer() {
    for (button, choice, corrupt, extra, reuse) in [
        (false, b'D', false, false, true),
        (false, b'D', true, false, false),
        (false, b'E', false, false, false),
        (true, b'D', false, false, true),
        (true, b'E', false, false, true),
        (true, b'E', true, false, false),
        (true, b'E', false, true, false),
        (true, b'A', false, false, false),
        (true, b'V', false, false, false),
    ] {
        let (_f, mut seat, lock, c) = fixture();
        let mut owner = console(&mut seat);
        if button {
            seat.test_button();
        }
        let mut display = TrialDisplay::new();
        let who = Signer::new(42);
        let enroll = || Request::Enroll(who.policy(c.clone()));
        who.prove(&mut seat, enroll(), &lock, &c);
        let mut receipt = request(&mut seat, &mut display, &owner, &lock, &c, "enroll");
        seat.interrupt();
        assert!(!seat.needs_notice());
        assert!(seat.begin(enroll(), who.peer(), &lock, &c).is_err());
        owner.write_all(&[choice]).unwrap();
        assert!(seat.begin(enroll(), who.peer(), &lock, &c).is_err());
        receipt[0] ^= u8::from(corrupt);
        owner.write_all(&receipt).unwrap();
        if extra {
            owner.write_all(b"!").unwrap();
        }
        if reuse {
            who.prove(&mut seat, enroll(), &lock, &c);
            let fresh = request(&mut seat, &mut display, &owner, &lock, &c, "enroll");
            assert!(fresh != receipt);
        } else {
            assert!(seat.begin(enroll(), who.peer(), &lock, &c).is_err());
            assert!(seat.begin(enroll(), who.peer(), &lock, &c).is_err());
        }
        assert!(seat.begin(who.request(), who.peer(), &lock, &c).is_err());
    }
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
            hang_up(owner);
        }
        assert!(seat.poll_owner(display.receipt(), None, &lock, &c).is_err());
        assert!(!seat.needs_notice());
    }
}
