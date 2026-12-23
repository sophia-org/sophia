//! Private exchanges between the trial worker and its supervised agent.
use super::*;

// The monitor and the idle SDK command connection must both remain quiet.
pub(super) fn console_connected(console: &UnixStream) -> bool {
    use rustix::event::{PollFd, PollFlags, Timespec, poll};
    let mut fds = [PollFd::new(console, PollFlags::IN)];
    matches!(poll(&mut fds, Some(&Timespec::default())), Ok(0))
}

pub(super) fn operate(
    rx: &Receiver<Event>,
    replies: &SyncSender<Reply>,
    resumed: bool,
    mut result_channel: Option<UnixStream>,
    retired: bool,
    interactive: bool,
) -> TrialResult {
    let next = || rx.recv_timeout(Duration::from_secs(8));
    let Event::Launched(supervisor, mut wire, launch) = next()? else {
        return Err("unexpected operator trial event".into());
    };
    if retired {
        require(matches!(next()?, Event::Stopped), "unexpected writer grant")?;
        wire.write_all(b"R")?;
        wait_success(*supervisor)?;
        eprintln!(
            "operator_trial writer=refused admission=denied reenroll=denied replacement=denied rename=denied"
        );
        return Ok(());
    } else if std::path::Path::new("/build/ssh-relay").is_file() {
        ssh::relay(&mut wire, resumed, replies, next)?;
    } else {
        let prove = |wire: &mut UnixStream| -> TrialResult {
            let Event::Challenge(ch) = next()? else {
                return Err("unexpected operator trial event".into());
            };
            answer(wire, Some(launch), &ch, replies)
        };
        if !resumed {
            prove(&mut wire)?;
        }
        loop {
            prove(&mut wire)?;
            let event = next()?;
            deliver(&wire, event)?;
            if !interactive {
                break;
            }
            // Traffic on the approval socket revokes the indicator. Give the approved
            // agent a separate private stream, never the console itself.
            let (caller, agent) = UnixStream::pair()?;
            send_stream(
                result_channel.as_ref().ok_or("missing console")?,
                b'Q',
                caller,
            )?;
            send_stream(&wire, b'Q', agent)?;
            match read::<1>(&mut wire)? {
                [1] => {
                    result_channel.take();
                    break;
                }
                [3] => {
                    replies.send(Reply::Renew)?;
                    require(matches!(next()?, Event::Stopped), "missing renewal stop")?;
                    wire.write_all(&[2])?;
                }
                _ => return Err("unexpected grant completion".into()),
            }
        }
        complete(
            &mut wire,
            rx,
            replies,
            result_channel.as_ref(),
            interactive,
            None,
        )?;
    }
    wait_success(*supervisor)?;
    eprintln!("operator_trial stop=pass");
    Ok(())
}

pub(super) fn complete(
    wire: &mut UnixStream,
    rx: &Receiver<Event>,
    replies: &SyncSender<Reply>,
    result_channel: Option<&UnixStream>,
    interactive: bool,
    inspected: Option<sophia_protocol::SurfaceId>,
) -> TrialResult {
    let next = || rx.recv_timeout(Duration::from_secs(8));
    let mut result = vec![];
    if result_channel.is_some() {
        let size = u32::from_le_bytes(read(wire)?) as usize;
        require(
            (1..=13_000_000).contains(&size),
            "invalid agent result size",
        )?;
        result.resize(size, 0);
        wire.read_exact(&mut result)?;
        if let Some(target) = inspected {
            choice::check_snapshot(&result, target)?;
        }
    }
    if !interactive {
        require(read::<1>(wire)? == [1], "missing agent completion")?;
    }
    replies.send(Reply::Stop)?;
    require(
        matches!(next()?, Event::Stopped),
        "missing stop confirmation",
    )?;
    wire.write_all(&[2])?;
    // Large responses never block the owner loop or prolong a grant.
    if let Some(mut channel) = result_channel {
        channel.write_all(&(result.len() as u32).to_le_bytes())?;
        let end = Instant::now() + Duration::from_secs(3);
        let mut remaining = result.as_slice();
        while !remaining.is_empty() {
            match channel.write(remaining) {
                Ok(0) => return Err("console closed".into()),
                Ok(n) => remaining = &remaining[n..],
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    super::operator_launch::check_time(end)?;
                }
                Err(e) => return Err(e.into()),
            }
        }
    }
    Ok(())
}

pub(super) fn answer(
    wire: &mut UnixStream,
    launch: Option<u64>,
    ch: &Challenge,
    replies: &SyncSender<Reply>,
) -> TrialResult {
    let s = &ch.statement;
    wire.write_all(&s.seat)?;
    wire.write_all(&s.session.to_le_bytes())?;
    if let Some(launch) = launch {
        wire.write_all(&launch.to_le_bytes())?;
    }
    wire.write_all(&s.policy.commands.generation.to_le_bytes())?;
    wire.write_all(&s.policy.inspection.map_or(0, NonZeroU64::get).to_le_bytes())?;
    wire.write_all(&ch.nonce)?;
    replies.send(Reply::Proof(s.attempt, read_proof(wire)?))?;
    Ok(())
}

pub(super) fn deliver(target: &UnixStream, event: Event) -> TrialResult {
    if let Event::Application(stream) = event {
        send_stream(target, b'L', stream)?;
        return Ok(());
    }
    if let Event::Desktop(streams) = event {
        if let Some(stream) = streams.frames {
            send_stream(target, b'F', stream)?;
        }
        if let Some(keys) = streams.input {
            send_stream(target, b'I', keys)?;
        }
        return Ok(());
    }
    if let Event::Window(stream, intent) = event {
        if let Some(records) = intent {
            let mut target = target;
            target.write_all(&[(records.len() / 16) as u8])?;
            target.write_all(&records)?;
        }
        send_stream(target, b'I', stream)?;
        return Ok(());
    }
    if let Event::Clipboard(stream) = event {
        send_stream(target, b'P', stream)?;
        return Ok(());
    }
    if let Event::Toggle(stream) = event {
        send_stream(target, b'T', stream)?;
        return Ok(());
    }
    let (Event::Granted(streams) | Event::Preview(streams, _)) = event else {
        return Err("unexpected operator trial event".into());
    };
    require(
        streams.commands.is_some() || streams.inspection.is_some(),
        "empty operator grant",
    )?;
    if let Some(commands) = streams.commands {
        send_stream(target, b'C', commands)?;
    }
    if let Some(inspection) = streams.inspection {
        send_stream(target, b'V', inspection)?;
    }
    Ok(())
}
