//! Optional loopback SSH trial. Only the relay gets Session's 9P streams.
use super::*;
use rustix::net::{AddressFamily, SocketFlags, SocketType, socketpair};
use sha2::{Digest, Sha256};
use ssh_key::private::Ed25519Keypair;
use std::os::fd::AsRawFd;
use std::process::Command;
use std::time::{Duration, Instant};

fn purposes(resumed: bool) -> &'static str {
    if resumed { "admit" } else { "enroll,admit" }
}

pub(super) fn relay(
    wire: &mut UnixStream,
    resumed: bool,
    replies: &SyncSender<Reply>,
    next: impl Fn() -> Result<Event, std::sync::mpsc::RecvTimeoutError>,
) -> TrialResult {
    let disconnect = !resumed && std::env::var("SOPHIA_TRIAL_DISCONNECT")? == "1";
    let desktop = std::path::Path::new("/build/desktop-peer").is_file();
    let (control, relay_control) = UnixStream::pair()?;
    let (owner, relay_io) = UnixStream::pair()?;
    let mut owner = bounded(owner)?;
    let mut cmd = Command::new("/build/ssh-relay");
    cmd.env_clear()
        .args(["relay", purposes(resumed)])
        .stdin(OwnedFd::from(relay_io.try_clone()?))
        .stdout(OwnedFd::from(relay_io))
        .env("CONTROL", relay_control.as_raw_fd().to_string());
    if disconnect {
        cmd.env("HOLD_AFTER_LOSS", "1");
    }
    if desktop {
        cmd.env("REMOTE_DESKTOP", "1");
    }
    sophia_linux_peer::inherit_one_fd_on_exec(&mut cmd, relay_control.into())?;
    let mut child = cmd.spawn()?;
    drop(cmd);
    let exchange = (|| -> TrialResult {
        // Independent pins for the public keys in tools/probes/operator_ssh.
        let host = ssh_key::PublicKey::from(Ed25519Keypair::from_seed(&[3; 32]).public);
        let relay = RelayRegistration {
            pid: child.id(),
            uid: rustix::process::geteuid().as_raw(),
            device_key: Ed25519Keypair::from_seed(&[42; 32]).public.0,
            host_key_sha256: Sha256::digest(host.to_bytes()?).into(),
        };
        let mut transports = Vec::new();
        for tag in if resumed { &b"A"[..] } else { &b"EA"[..] } {
            let (server, client) = UnixStream::pair()?;
            send_stream(wire, *tag, client)?;
            let purpose = if *tag == b'E' {
                Purpose::Enroll
            } else {
                Purpose::Admit
            };
            transports.push((server, purpose));
        }
        for (server, purpose) in transports {
            let (receipt, report) = socketpair(
                AddressFamily::UNIX,
                SocketType::SEQPACKET,
                SocketFlags::CLOEXEC,
                None,
            )?;
            send_stream(&control, b'T', server.try_clone()?)?;
            send_stream(&control, b'H', report.into())?;
            let peer = relay.receive(receipt, purpose, Instant::now() + Duration::from_secs(10))?;
            replies.send(Reply::Relay(Box::new((peer, relay.device_key))))?;
            let Event::Challenge(ch) = next()? else {
                return Err("unexpected relay event".into());
            };
            answer(&mut owner, None, &ch, replies)?;
            if ch.statement.purpose == Purpose::Enroll {
                require(
                    matches!(next()?, Event::Enrolled),
                    "missing enrollment confirmation",
                )?;
                owner.write_all(&[1])?;
                continue;
            }
            if desktop {
                let Event::Prompt(binding) = next()? else {
                    return Err("missing remote prompt".into());
                };
                owner.write_all(b"P")?;
                owner.write_all(&binding)?;
                let reply = read(&mut owner)?;
                require(read::<1>(&mut owner)? == [1], "missing test response")?;
                replies.send(Reply::Pam(reply))?;
            }
            let event = next()?;
            require(
                matches!(
                    (&event, desktop),
                    (Event::Desktop(_), true) | (Event::Granted(_), false)
                ),
                "unexpected relay event",
            )?;
            let copies = if disconnect {
                let pair = match &event {
                    Event::Granted(s) => (&s.commands, &s.inspection),
                    Event::Desktop(s) => (&s.frames, &s.input),
                    _ => return Err("unexpected relay streams".into()),
                };
                Some([
                    pair.0.as_ref().ok_or("missing first stream")?.try_clone()?,
                    pair.1
                        .as_ref()
                        .ok_or("missing second stream")?
                        .try_clone()?,
                ])
            } else {
                None
            };
            deliver(&control, event)?;
            owner.write_all(&[1])?;
            wire.write_all(&[0])?;
            require(read::<1>(wire)? == [1], "missing relay completion")?;
            if let Some(copies) = copies {
                require(
                    copies.iter().all(console_connected),
                    "inactive stream before disconnect",
                )?;
                server.shutdown(std::net::Shutdown::Both)?;
                require(
                    read::<1>(&mut owner)? == *b"X",
                    "missing disconnect confirmation",
                )?;
                for stream in &copies {
                    let mut copy = stream;
                    stream.set_nonblocking(false)?;
                    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
                    match copy.read(&mut [0]) {
                        Ok(0) => (),
                        Err(e) if e.kind() == std::io::ErrorKind::ConnectionReset => (),
                        _ => return Err("retained stream survived transport loss".into()),
                    }
                }
                require(
                    child.try_wait()?.is_none(),
                    "relay exited before stream check",
                )?;
                replies.send(Reply::Disconnected)?;
                require(
                    matches!(next()?, Event::Stopped),
                    "missing disconnect settlement",
                )?;
                owner.write_all(b"X")?;
                eprintln!("operator_trial transport_lost=pass retained_streams=2");
            } else {
                replies.send(Reply::Stop)?;
                require(
                    matches!(next()?, Event::Stopped),
                    "missing stop confirmation",
                )?;
            }
            wire.write_all(&[2])?;
        }
        Ok(())
    })();
    if exchange.is_err() {
        let _ = child.kill();
        let _ = child.wait();
        return exchange;
    }
    require(child.wait()?.success(), "relay failed")?;
    eprintln!("operator_trial ssh_relay=pass");
    Ok(())
}
