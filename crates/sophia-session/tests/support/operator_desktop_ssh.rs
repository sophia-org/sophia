//! Optional loopback SSH trial. Only the relay gets Session's 9P streams.
use super::*;
use std::os::fd::AsRawFd;
use std::process::{Child, Command};

fn purposes(resumed: bool) -> &'static str {
    if resumed { "admit" } else { "enroll,admit" }
}

pub(super) fn relay(
    wire: &mut UnixStream,
    resumed: bool,
    replies: &SyncSender<Reply>,
    next: impl Fn() -> Event,
) {
    let disconnect = !resumed && std::env::var("SOPHIA_TRIAL_DISCONNECT").unwrap() == "1";
    let (control, relay_control) = UnixStream::pair().unwrap();
    let (owner, relay_io) = UnixStream::pair().unwrap();
    let mut owner = bounded(owner);
    let mut cmd = Command::new("/build/ssh-relay");
    cmd.env_clear()
        .args(["relay", purposes(resumed)])
        .stdin(OwnedFd::from(relay_io.try_clone().unwrap()))
        .stdout(OwnedFd::from(relay_io))
        .env("CONTROL", relay_control.as_raw_fd().to_string());
    if disconnect {
        cmd.env("HOLD_AFTER_LOSS", "1");
    }
    sophia_linux_peer::inherit_one_fd_on_exec(&mut cmd, relay_control.into()).unwrap();
    let mut child = cmd.spawn().unwrap();
    drop(cmd);
    let pid = rustix::process::Pid::from_raw(child.id().try_into().unwrap()).unwrap();
    let mut transports = Vec::new();
    for tag in if resumed { &b"A"[..] } else { &b"EA"[..] } {
        let (server, client) = UnixStream::pair().unwrap();
        send_stream(wire, *tag, client);
        transports.push(server);
    }
    let mut first = None;
    for server in transports {
        let (watch, signal) = UnixStream::pair().unwrap();
        send_stream(&control, b'T', server.try_clone().unwrap());
        send_stream(&control, b'W', signal);
        let key = read(&mut owner);
        let host = read(&mut owner);
        let [len] = read(&mut owner);
        assert!(matches!(len, 32 | 48 | 64));
        let mut id = vec![0; usize::from(len)];
        owner.read_exact(&mut id).unwrap();
        if let Some((old_key, old_host, old_id)) = first.take() {
            assert!((key, host) == (old_key, old_host) && id != old_id);
        } else {
            first = Some((key, host, id.clone()));
        }
        let peer = Peer::relay(
            rustix::process::pidfd_open(pid, rustix::process::PidfdFlags::empty()).unwrap(),
            watch,
            key,
            host,
            id,
        );
        replies.send(Reply::Relay(Box::new((peer, key)))).unwrap();
        let Event::Challenge(ch) = next() else {
            panic!()
        };
        answer(&mut owner, None, &ch, replies);
        if ch.statement.purpose == Purpose::Enroll {
            assert!(matches!(next(), Event::Enrolled));
            owner.write_all(&[1]).unwrap();
            continue;
        }
        let event = next();
        let Event::Granted(streams) = &event else {
            panic!()
        };
        let copies = disconnect.then(|| {
            [
                streams.commands.as_ref().unwrap().try_clone().unwrap(),
                streams.inspection.as_ref().unwrap().try_clone().unwrap(),
            ]
        });
        deliver(&control, event);
        owner.write_all(&[1]).unwrap();
        wire.write_all(&[0]).unwrap();
        assert_eq!(read::<1>(wire), [1]);
        if let Some(copies) = copies {
            assert!(copies.iter().all(console_connected));
            server.shutdown(std::net::Shutdown::Both).unwrap();
            assert_eq!(read::<1>(&mut owner), *b"X");
            for stream in &copies {
                require_closed(stream);
            }
            assert!(child.try_wait().unwrap().is_none());
            replies.send(Reply::Disconnected).unwrap();
            assert!(matches!(next(), Event::Stopped));
            owner.write_all(b"X").unwrap();
            eprintln!("operator_trial transport_lost=pass retained_streams=2");
        } else {
            replies.send(Reply::Stop).unwrap();
            assert!(matches!(next(), Event::Stopped));
        }
        wire.write_all(&[2]).unwrap();
    }
    assert!(child.wait().unwrap().success());
    eprintln!("operator_trial ssh_relay=pass");
}

pub(super) fn operator(wire: &mut UnixStream, scope: &[String]) -> (UnixStream, UnixStream, Child) {
    let resumed = std::env::var("RESUMED").unwrap().parse::<bool>().unwrap();
    let enroll = (!resumed).then(|| receive_stream(wire, b'E'));
    let admit = receive_stream(wire, b'A');
    let (commands, input) = UnixStream::pair().unwrap();
    let (view, output) = UnixStream::pair().unwrap();
    let mut cmd = Command::new("/ssh-operator");
    cmd.env_clear()
        .args([
            "operator",
            if resumed { "3" } else { "1" },
            purposes(resumed),
        ])
        .arg(std::env::var("TRIAL_EXPIRES").unwrap())
        .args(scope)
        .stdin(OwnedFd::from(input))
        .stdout(OwnedFd::from(output))
        .env("ADMIT_TRANSPORT", admit.as_raw_fd().to_string());
    if let Some(socket) = &enroll {
        cmd.env("ENROLL_TRANSPORT", socket.as_raw_fd().to_string());
    }
    sophia_linux_peer::inherit_launch_fds_on_exec(&mut cmd, admit.into(), enroll.map(Into::into))
        .unwrap();
    let child = cmd.spawn().unwrap();
    drop(cmd);
    assert_eq!(read::<1>(wire), [0]);
    (commands, view, child)
}
