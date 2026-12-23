//! Hold one fixed input until told to queue the next record, then prove that
//! the ended grant returns no result. A second grant sends a different pair.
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

/// True when the owner will review another grant for this process.
pub(in super::super) fn run(wire: &mut UnixStream, first: bool) -> io::Result<bool> {
    let key = |code, pressed| record(1, pressed, code, (0, 0));
    let (held, next) = match std::env::var("TRIAL_HOLD").as_deref() {
        Ok("key") => (vec![key(30, 1)], key(30, 0)),
        Ok("drag") => (
            vec![key(30, 1), key(30, 0), record(2, 1, 272, (12, 34))],
            record(3, 0, 0, (-1, 0)),
        ),
        _ => return Err(invalid()),
    };
    let stream = agent_io::try_receive_stream(wire, b'I')?;
    let mut file = File::open(
        stream.try_clone()?,
        &[b"inject", b"0000000000000001", b"input"],
        2,
    )
    .ok_or_else(invalid)?;
    if first {
        apply(&mut file, &held).ok_or_else(invalid)?;
        wire.write_all(&[3])?;
        let mut go = [0];
        wire.read_exact(&mut go)?;
        if go != [4] {
            return Err(invalid());
        }
        cut(&mut file, &next).ok_or_else(invalid)?;
    } else {
        apply(&mut file, &[key(31, 1), key(31, 0)]).ok_or_else(invalid)?;
    }
    drop(file);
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
