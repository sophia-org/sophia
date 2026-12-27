//! One handoff per invocation. The requester has neither a signing key nor
//! a way to initiate review. A fresh instruction can follow a declined one.
use super::*;
use sophia_runtime::AdminClient;

fn number(wire: &mut UnixStream) -> io::Result<u64> {
    let mut buf = [0; 8];
    wire.read_exact(&mut buf)?;
    Ok(u64::from_le_bytes(buf))
}

fn request(wire: &mut UnixStream, op: u8) -> io::Result<Statement> {
    let lease_ms = number(wire)?;
    // The local launch record has 92 fixed bytes before the catalog length.
    // The demo permission has its steps after the tag in byte 82.
    let mut fixed = 96;
    let mut bytes = vec![0; fixed];
    wire.read_exact(&mut bytes)?;
    if bytes[82] == DEMO_TAG {
        fixed += DemoSteps::BYTES;
        bytes.resize(fixed, 0);
        wire.read_exact(&mut bytes[96..])?;
    }
    let n = u32::from_le_bytes(read(&mut &bytes[fixed - 4..])?) as usize;
    if n > ADMIN_CATALOG_MAX_BYTES {
        return Err(denied());
    }
    bytes.resize(fixed + n, 0);
    wire.read_exact(&mut bytes[fixed..])?;
    let mut record = bytes.as_slice();
    let (policy, source, generation) = decode_record(&mut record)?;
    let EnrollmentSource::Launch {
        principal,
        namespace: 2,
        audience,
    } = source
    else {
        return Err(denied());
    };
    if !record.is_empty()
        || !policy.offered_by_login()
        || policy
            .commands
            .commands
            .iter()
            .any(|c| sophia_protocol::control_session_operation(&c.name))
    {
        return Err(denied());
    }
    remaining(policy.expires_unix)?;
    let mut seat = [0; 32];
    wire.read_exact(&mut seat)?;
    let session = number(wire)?;
    let launch = number(wire)?;
    let attempt = number(wire)?;
    let lock_epoch = number(wire)?;
    if number(wire)? != policy.commands.generation
        || NonZeroU64::new(number(wire)?) != policy.inspection
    {
        return Err(denied());
    }
    let (purpose, credential) = match (op, generation) {
        (1 | 3, 0) => (Purpose::Enroll, attempt),
        (2, 1..) => (Purpose::Admit, generation),
        _ => return Err(denied()),
    };
    let window = if purpose == Purpose::Admit && policy.demo().is_some() {
        let mut facts = [0; WindowInput::BYTES];
        wire.read_exact(&mut facts)?;
        Some(WindowInput::decode(&facts).ok_or_else(denied)?)
    } else {
        None
    };
    let statement = Statement {
        purpose,
        seat,
        session,
        attempt,
        credential,
        lock_epoch,
        lease_ms,
        desktop: Desktop::Personal,
        policy,
        window,
        channel: Channel::Launch {
            principal,
            namespace: 2,
            audience,
            launch,
        },
    };
    if !statement.valid_personal_request() {
        return Err(denied());
    }
    Ok(statement)
}

pub(super) fn continues(last: &Statement, next: &Statement) -> bool {
    last.seat == next.seat
        && last.session == next.session
        && last.channel == next.channel
        && last.attempt < next.attempt
        && last.lock_epoch <= next.lock_epoch
        && last.policy.key == next.policy.key
        && last.policy.principal == next.policy.principal
        && last.policy.expires_unix == next.policy.expires_unix
        && last.policy.commands.commands == next.policy.commands.commands
        && last.policy.inspection.is_some() == next.policy.inspection.is_some()
        && last.policy.window_access == next.policy.window_access
        && (last.policy.consent == next.policy.consent
            || next.policy.consent == AssistantConsent::AskEveryTime)
}

/// Private executable entry. The independently protected signer and
/// presenter enforce the selected action, key, consent and lease.
pub fn run_assistant_action() -> io::Result<()> {
    run_assistant_client(
        |s| s.policy.commands.commands.len() == 1 && s.policy.inspection.is_none(),
        |s, commands, _| {
            // Even a lost result spends the invocation.
            let _ = commands
                .ok_or_else(denied)?
                .invoke(s.policy.commands.commands[0].clone());
            Ok(())
        },
    )
}

/// Private entry for a registered, confined Assistant. Check the proposed
/// scope before every proof. Only a grant delivers the selected 9P streams.
/// Returning drops the streams. Never replay work after a transport error.
pub fn run_assistant_client(
    accepts: fn(&Statement) -> bool,
    mut granted: impl FnMut(&Statement, Option<&mut AdminClient>, Option<UnixStream>) -> io::Result<()>,
) -> io::Result<()> {
    let mut wire = UnixStream::connect("/run/sophia-assistant/owner")?;
    let timeout = Some(Duration::from_millis(CHALLENGE_MSEC));
    wire.set_read_timeout(timeout)?;
    wire.set_write_timeout(timeout)?;
    let mut last = None;
    let mut pending = false;
    loop {
        // Idle between owner gestures, with no outstanding 9P connection.
        control::wait(&wire, None, None)?;
        let mut tag = [0];
        let mut reply = sophia_linux_peer::receive_rights(wire.as_fd(), &mut tag)?;
        match (reply.bytes, tag[0], reply.count) {
            (0, _, 0) => return Ok(()),
            (1, op @ 1..=3, 0) => {
                let s = request(&mut wire, op)?;
                if !accepts(&s) || last.as_ref().is_some_and(|prior| !continues(prior, &s)) {
                    return Err(denied());
                }
                wire.write_all(&s.binding()?)?;
                pending = s.purpose == Purpose::Admit;
                last = Some(s);
            }
            (1, b'C' | b'V' | b'I', 1) if pending => {
                pending = false;
                let s = last.as_ref().ok_or_else(denied)?;
                let commands = !s.policy.commands.commands.is_empty();
                let expected = match s.policy.demo() {
                    Some(_) => b'I',
                    None if commands => b'C',
                    None => b'V',
                };
                if tag[0] != expected {
                    return Err(denied());
                }
                let first = UnixStream::from(reply.descriptors[0].take().ok_or_else(denied)?);
                if !commands {
                    granted(s, None, Some(first))?;
                    continue;
                }
                // Consume the whole handoff before attaching to either stream.
                let view = if s.policy.inspection.is_some() {
                    control::wait(
                        &wire,
                        Some(Instant::now() + Duration::from_millis(s.lease_ms)),
                        None,
                    )?;
                    let mut view = sophia_linux_peer::receive_rights(wire.as_fd(), &mut tag)?;
                    if (view.bytes, tag[0], view.count) != (1, b'V', 1) {
                        return Err(denied());
                    }
                    Some(UnixStream::from(
                        view.descriptors[0].take().ok_or_else(denied)?,
                    ))
                } else {
                    None
                };
                let Ok(mut client) = AdminClient::over(first) else {
                    continue;
                };
                let Ok(advertised) = client.commands() else {
                    continue;
                };
                if advertised != s.policy.commands {
                    return Err(denied());
                }
                granted(s, Some(&mut client), view)?;
            }
            _ => return Err(denied()),
        }
    }
}
