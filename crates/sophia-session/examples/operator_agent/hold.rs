//! Hold one grant until told to queue the next record or command, then prove
//! that the ended grant returns no result. A second grant acts once.
use super::*;

fn record(kind: u8, pressed: u8, code: u32, (x, y): (i32, i32)) -> [u8; 16] {
    let mut r = [0; 16];
    r[0] = 16;
    r[2..4].copy_from_slice(&[kind, pressed]);
    r[4..8].copy_from_slice(&code.to_le_bytes());
    r[8..12].copy_from_slice(&x.to_le_bytes());
    r[12..].copy_from_slice(&y.to_le_bytes());
    r
}

fn apply(file: &mut File, records: &[[u8; 16]]) -> Option<()> {
    for (i, event) in records.iter().enumerate() {
        file.write(event)?;
        let applied = [i as u64 + 1, 1].map(u64::to_le_bytes).concat();
        (file.read(0, 16)? == applied).then_some(())?;
    }
    Some(())
}

/// The next record is accepted, but its result must never arrive.
fn cut(file: &mut File, next: &[u8; 16]) -> Option<()> {
    use io::ErrorKind::{ConnectionReset, UnexpectedEof};
    use sophia_9p_client::pipeline::PipelineError;
    file.end = Instant::now() + Duration::from_secs(4);
    file.write(next)?;
    let tag = file.wire.read(file.fid, 0, 16).ok()?;
    match file.wire.wait(tag, file.end) {
        Ok(Reply::Read(data)) => data.is_empty().then_some(()),
        Ok(Reply::Error(e)) => (e.0 != 11).then_some(()),
        Err(PipelineError::Io(UnexpectedEof | ConnectionReset)) => Some(()),
        _ => None,
    }
}

/// The caller has seen the hold and the owner knows how it will end.
fn held(wire: &mut UnixStream) -> io::Result<()> {
    wire.write_all(&[3])?;
    let mut go = [0];
    wire.read_exact(&mut go)?;
    if go != [4] {
        return Err(invalid());
    }
    Ok(())
}

fn input(wire: &mut UnixStream, stream: UnixStream, drag: bool, first: bool) -> io::Result<()> {
    let key = |code, pressed| record(1, pressed, code, (0, 0));
    let path: [&[u8]; 3] = [b"inject", b"0000000000000001", b"input"];
    let mut file = File::open(stream, &path, 2).ok_or_else(invalid)?;
    if !first {
        return apply(&mut file, &[key(31, 1), key(31, 0)]).ok_or_else(invalid);
    }
    let next = if drag {
        let press = record(2, 1, 272, (12, 34));
        apply(&mut file, &[key(30, 1), key(30, 0), press]).ok_or_else(invalid)?;
        record(3, 0, 0, (-1, 0))
    } else {
        apply(&mut file, &[key(30, 1)]).ok_or_else(invalid)?;
        key(30, 0)
    };
    held(wire)?;
    cut(&mut file, &next).ok_or_else(invalid)
}

/// The first command must never commit. The second grant's must.
fn invoke(
    wire: &mut UnixStream,
    stream: UnixStream,
    grant: &ControlCatalog,
    first: bool,
) -> io::Result<()> {
    let mut client = AdminClient::over(stream).map_err(|_| invalid())?;
    if !first {
        return command(&mut client, grant, Some(0))
            .map(|_| ())
            .ok_or_else(invalid);
    }
    command(&mut client, grant, None).ok_or_else(invalid)?;
    held(wire)?;
    let pending = client.invoke(grant.commands[0].clone());
    if pending.is_ok_and(|(_, outcome, _)| outcome != ControlOutcome::Denied)
        || client.commands().is_ok()
    {
        return Err(invalid());
    }
    Ok(())
}

/// True when the owner will review another grant for this process.
pub(in super::super) fn run(
    wire: &mut UnixStream,
    grant: &ControlCatalog,
    first: bool,
) -> io::Result<bool> {
    let kind = std::env::var("TRIAL_HOLD").map_err(|_| invalid())?;
    let tag = if kind == "command" { b'C' } else { b'I' };
    let stream = agent_io::try_receive_stream(wire, tag)?;
    let copy = stream.try_clone()?;
    match kind.as_str() {
        "command" => invoke(wire, copy, grant, first)?,
        "key" | "drag" => input(wire, copy, kind == "drag", first)?,
        _ => return Err(invalid()),
    }
    stop_barrier(wire)?;
    require_closed(&stream);
    if first {
        eprintln!("operator_hold_agent result=none stream=closed");
    }
    let mut again = [0];
    wire.read_exact(&mut again)?;
    match again {
        [0] => Ok(false),
        [1] if first => Ok(true),
        _ => Err(invalid()),
    }
}
