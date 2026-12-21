//! One action per invocation. The requester has neither a signing key nor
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
    let mut bytes = vec![0; 96];
    wire.read_exact(&mut bytes)?;
    let n = u32::from_le_bytes(read(&mut &bytes[92..])?) as usize;
    if n > ADMIN_CATALOG_MAX_BYTES {
        return Err(denied());
    }
    bytes.resize(96 + n, 0);
    wire.read_exact(&mut bytes[96..])?;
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
        || policy.profile != OperatorProfile::Assistant
        || policy.inspection.is_some()
        || policy.commands.commands.len() != 1
        || sophia_protocol::control_session_operation(&policy.commands.commands[0].name)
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
    if number(wire)? != policy.commands.generation || number(wire)? != 0 {
        return Err(denied());
    }
    let (purpose, credential) = match (op, generation) {
        (1 | 3, 0) => (Purpose::Enroll, attempt),
        (2, 1..) => (Purpose::Admit, generation),
        _ => return Err(denied()),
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
        window: None,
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

fn continues(last: &Statement, next: &Statement) -> bool {
    last.seat == next.seat
        && last.session == next.session
        && last.channel == next.channel
        && last.attempt < next.attempt
        && last.lock_epoch <= next.lock_epoch
        && last.policy.key == next.policy.key
        && last.policy.principal == next.policy.principal
        && last.policy.expires_unix == next.policy.expires_unix
        && last.policy.commands.commands == next.policy.commands.commands
        && (last.policy.consent == next.policy.consent
            || next.policy.consent == AssistantConsent::AskEveryTime)
}

/// Private executable entry. The independently protected signer and
/// presenter enforce the selected action, key, consent and lease.
pub fn run_assistant_action() -> io::Result<()> {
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
                if last.as_ref().is_some_and(|prior| !continues(prior, &s)) {
                    return Err(denied());
                }
                wire.write_all(&s.binding()?)?;
                pending = s.purpose == Purpose::Admit;
                last = Some(s);
            }
            (1, b'C', 1) if pending => {
                pending = false;
                let s = last.as_ref().ok_or_else(denied)?;
                let stream = UnixStream::from(reply.descriptors[0].take().ok_or_else(denied)?);
                let Ok(mut client) = AdminClient::over(stream) else {
                    continue;
                };
                let Ok(advertised) = client.commands() else {
                    continue;
                };
                if advertised != s.policy.commands {
                    return Err(denied());
                }
                // Even a lost result spends this invocation. Close the grant
                // immediately and wait for separate owner intent.
                let _ = client.invoke(advertised.commands[0].clone());
            }
            _ => return Err(denied()),
        }
    }
}
