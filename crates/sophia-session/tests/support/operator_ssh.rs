use super::*;

/// An independent client and relay supply real SSH transport observations.
/// The test sends neither the digest nor any secret to the peer.
#[test]
#[ignore = "requires SOPHIA_OPERATOR_SSH_PEER, a supplied SSH interoperability peer"]
fn independent_ssh_client_signs_its_own_channel_and_scope() {
    ssh_trial("SOPHIA_OPERATOR_SSH_PEER", false);
}

#[test]
#[ignore = "requires SOPHIA_OPERATOR_SSH_WATCH_PEER with per-transport lifetime reporting"]
fn independent_ssh_transport_ends_before_relay_exit() {
    ssh_trial("SOPHIA_OPERATOR_SSH_WATCH_PEER", true);
}

fn ssh_trial(executable: &str, watched: bool) {
    use std::io::{Read, Write};
    use std::os::fd::AsRawFd;
    use std::os::unix::net::UnixStream;
    use std::process::{Command, Stdio};
    let (_f, mut seat, lock, c) = fixture();
    let mut cmd = Command::new("/usr/bin/timeout");
    cmd.arg("25s")
        .arg(std::env::var_os(executable).unwrap())
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped());
    let (first, enrollment) = UnixStream::pair().unwrap();
    let (second, admission) = UnixStream::pair().unwrap();
    // The legacy proof fixture exercises process lifetime alone.
    let _legacy = if watched {
        cmd.env("ENROLL_WATCH", first.as_raw_fd().to_string());
        cmd.env("ADMIT_WATCH", second.as_raw_fd().to_string());
        sophia_linux_peer::inherit_launch_fds_on_exec(&mut cmd, first.into(), Some(second.into()))
            .unwrap();
        None
    } else {
        Some((first, second))
    };
    let mut peer = cmd.spawn().unwrap();
    drop(cmd);
    let pid = rustix::process::Pid::from_raw(peer.id() as i32).unwrap();
    let mut input = peer.stdin.take().unwrap();
    let mut output = peer.stdout.take().unwrap();
    let expires = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
        + 600;
    let principal = Principal::ConfinedAgent(NonZeroU64::MIN);
    let mut client = None;
    let mut _display = None;
    let mut pinned = None;
    for (decision, watch) in [
        (Decision::ConfirmEnrollment, enrollment),
        (Decision::ApproveOnce, admission),
    ] {
        let mut key = [0; 32];
        let mut host = [0; 32];
        let mut n = [0; 1];
        output.read_exact(&mut key).unwrap();
        output.read_exact(&mut host).unwrap();
        output.read_exact(&mut n).unwrap();
        assert!(matches!(n[0], 32 | 48 | 64));
        let mut transport = vec![0; usize::from(n[0])];
        output.read_exact(&mut transport).unwrap();
        assert!(pinned.get_or_insert((key, host)) == &(key, host));
        let peer = Peer::relay(
            rustix::process::pidfd_open(pid, rustix::process::PidfdFlags::empty()).unwrap(),
            watch,
            key,
            host,
            transport,
        );
        let request = if decision == Decision::ConfirmEnrollment {
            Request::Enroll(Policy {
                principal,
                key,
                expires_unix: expires,
                profile: OperatorProfile::Assistant,
                consent: AssistantConsent::AskEveryTime,
                commands: c.clone(),
                inspection: None,
                window_access: None,
                desktop_access: None,
            })
        } else {
            Request::Admit {
                principal,
                lease_ms: 10000,
            }
        };
        seat.begin(request, peer, &lock, &c).unwrap();
        let ch = challenge(&mut seat, &lock, &c);
        input.write_all(&ch.statement.seat).unwrap();
        input
            .write_all(&ch.statement.session.to_le_bytes())
            .unwrap();
        input.write_all(&expires.to_le_bytes()).unwrap();
        input.write_all(&ch.nonce).unwrap();
        let mut len = [0; 4];
        output.read_exact(&mut len).unwrap();
        let len = u32::from_le_bytes(len) as usize;
        assert!((1..=sophia_factotum::operator::MAX_PROOF_BYTES).contains(&len));
        let mut proof = vec![0; len];
        output.read_exact(&mut proof).unwrap();
        seat.submit_proof(ch.statement.attempt, &proof).unwrap();
        let Progress::Verified(s) = progress(&mut seat, &lock, &c).unwrap() else {
            panic!()
        };
        let streams = seat.settle(&s, decision, &lock, &c).unwrap().map(|shown| {
            let streams = seat.presented(&shown, None, &lock, &c).unwrap();
            _display = Some(shown);
            streams
        });
        if decision == Decision::ConfirmEnrollment {
            assert!(streams.is_none());
        } else {
            let mut reader = AdminClient::over(streams.unwrap().commands.unwrap()).unwrap();
            assert_eq!(reader.commands().unwrap(), c);
            client = Some(reader);
        }
        input.write_all(&[1]).unwrap();
    }
    if watched {
        let mut closed = [0; 1];
        output.read_exact(&mut closed).unwrap();
        assert_eq!(&closed, b"X");
        assert!(peer.try_wait().unwrap().is_none());
        assert!(client.as_mut().unwrap().commands().is_err());
        // Keep the independent relay alive until the refusal was observed.
        input.write_all(b"X").unwrap();
    }
    drop(input);
    assert!(peer.wait().unwrap().success());
    assert!(client.unwrap().commands().is_err());
}
