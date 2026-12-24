//! Bounded requests in a fresh disposable launch. Only the authenticated
//! rendezvous carries the result. Never send private bytes to diagnostics.
use super::*;
use sophia_9p_client::pipeline::{Pipeline, PipelineLimits, Reply};
use sophia_9p_client::records::Fid;
use std::io;

pub(super) mod hold;

fn invalid() -> io::Error {
    io::ErrorKind::InvalidData.into()
}

struct File {
    wire: Pipeline,
    fid: Fid,
    end: Instant,
}

impl File {
    fn open(stream: UnixStream, path: &[&[u8]], flags: u32) -> Option<Self> {
        let end = Instant::now() + Duration::from_secs(4);
        let mut wire = Pipeline::over(
            stream,
            PipelineLimits {
                msize: 8192,
                max_outstanding: 4,
                max_fids: 2,
                max_buffered_input: 32768,
                max_buffered_output: 8192,
            },
            Duration::from_secs(1),
        )
        .ok()?;
        let (tag, root) = wire.attach(b"", b"").ok()?;
        let Reply::Attach(_) = wire.wait(tag, end).ok()? else {
            return None;
        };
        let (tag, fid) = wire.walk(root, path).ok()?;
        let Reply::Walk(ids) = wire.wait(tag, end).ok()? else {
            return None;
        };
        if ids.len() != path.len() {
            return None;
        }
        let tag = wire.lopen(fid, flags).ok()?;
        let Reply::Lopen { .. } = wire.wait(tag, end).ok()? else {
            return None;
        };
        Some(Self { wire, fid, end })
    }

    fn read(&mut self, offset: u64, count: u32) -> Option<Vec<u8>> {
        while Instant::now() < self.end {
            let tag = self.wire.read(self.fid, offset, count).ok()?;
            match self.wire.wait(tag, self.end).ok()? {
                Reply::Read(data) => return Some(data),
                Reply::Error(e) if e.0 == 11 => std::thread::sleep(Duration::from_millis(5)),
                _ => return None,
            }
        }
        None
    }

    fn write(&mut self, bytes: &[u8]) -> Option<()> {
        let tag = self.wire.write(self.fid, 0, bytes).ok()?;
        match self.wire.wait(tag, self.end).ok()? {
            Reply::Write(n) if n as usize == bytes.len() => Some(()),
            _ => None, // A lost or short write never authorizes another attempt.
        }
    }
}

fn input(stream: UnixStream, intent: &[u8]) -> Option<Vec<u8>> {
    let mut file = File::open(stream, &[b"inject", b"0000000000000001", b"input"], 2)?;
    if !(16..=256).contains(&intent.len()) || !intent.len().is_multiple_of(16) {
        return None;
    }
    for (i, event) in intent.chunks_exact(16).enumerate() {
        file.write(event)?;
        let mut expected = (i as u64 + 1).to_le_bytes().to_vec();
        expected.extend(1u64.to_le_bytes()); // Applied with cause zero
        if file.read(0, 16)? != expected {
            return None;
        }
    }
    Some(b"applied".to_vec())
}

fn scroll(stream: UnixStream, intent: &[u8]) -> Option<Vec<u8>> {
    let intent: &[u8; 16] = intent.try_into().ok()?;
    let [x, y, dx, dy]: [i32; 4] =
        std::array::from_fn(|i| i32::from_le_bytes(intent[i * 4..i * 4 + 4].try_into().unwrap()));
    if !(0..=4096).contains(&x)
        || !(0..=4096).contains(&y)
        || !matches!((dx, dy), (0, -120 | 120) | (-120 | 120, 0))
    {
        return None;
    }
    let mut file = File::open(stream, &[b"input-v1"], 2)?;
    let ids = file.read(16, 192)?;
    if ids.len() != 192
        || ids[..24].chunks_exact(8).any(|id| id == [0; 8])
        || ids[24..].iter().any(|b| *b != 0)
    {
        return None;
    }
    // Use the one completed output once, even if it changes during delivery.
    let mut request = 4u64.to_le_bytes().to_vec();
    request.extend(&ids[..24]);
    request.extend(intent);
    file.write(&request)?;
    let applied = [1u64.to_le_bytes(), 1u64.to_le_bytes()].concat();
    (file.read(0, 16)? == applied).then(|| b"applied".to_vec())
}

fn pictures(stream: UnixStream, frames: bool) -> Option<Vec<u8>> {
    let path: &[u8] = if frames { b"frames-v1" } else { b"capture-v1" };
    let mut file = File::open(stream, &[path], 0)?;
    let mut result = Vec::new();
    let mut previous = 0;
    let mut output = None;
    while Instant::now() < file.end {
        let header: [u8; 48] = file.read(0, 48)?.try_into().ok()?;
        let serial = u32::from_le_bytes(header[24..28].try_into().unwrap());
        let id = |i: usize| u64::from_le_bytes(header[i..i + 8].try_into().unwrap());
        let identity = (id(0), id(16));
        if serial == 0 || serial < previous || *output.get_or_insert(identity) != identity {
            return None;
        }
        if serial == previous {
            std::thread::sleep(Duration::from_millis(5));
            continue;
        }
        let ppm = pixels(&mut file, &header)?;
        if !frames {
            return (serial == 1).then_some(ppm);
        }
        if result.len() + 8 + ppm.len() > 13_000_000 {
            return None;
        }
        result.extend(serial.to_le_bytes());
        result.extend((ppm.len() as u32).to_le_bytes());
        result.extend(ppm);
        if previous != 0 {
            return Some(result);
        }
        previous = serial;
    }
    None
}

fn pixels(file: &mut File, header: &[u8; 48]) -> Option<Vec<u8>> {
    let word = |offset: usize| u32::from_le_bytes(header[offset..offset + 4].try_into().unwrap());
    if header[..8] == [0; 8] || header[8..16] == [0; 8] || header[16..24] == [0; 8] {
        return None;
    }
    let (serial, width, height) = (word(24), word(28), word(32));
    let pixels = width.checked_mul(height)?;
    if !(1..=4194304).contains(&pixels)
        || word(36) != width * 4
        || &header[40..44] != b"XR24"
        || word(44) != 0
    {
        return None;
    }
    let mut ppm = format!("P6\n{width} {height}\n255\n").into_bytes();
    // Only immutable chunks of the pinned image can be read ahead.
    let mut offsets = (0..pixels * 4).step_by(4096).peekable();
    let mut pending = Vec::with_capacity(4);
    while offsets.peek().is_some() {
        for offset in offsets.by_ref().take(4) {
            let n = (pixels * 4 - offset).min(4096);
            let at = u64::from(serial) << 32 | u64::from(offset);
            pending.push((file.wire.read(file.fid, at, n).ok()?, n));
        }
        for (tag, n) in pending.drain(..) {
            let Reply::Read(data) = file.wire.wait(tag, file.end).ok()? else {
                return None;
            };
            if data.len() != n as usize {
                return None;
            }
            for p in data.chunks_exact(4) {
                ppm.extend([p[2], p[1], p[0]]);
            }
        }
    }
    Some(ppm)
}

fn command(
    client: &mut AdminClient,
    grant: &ControlCatalog,
    index: Option<usize>,
) -> Option<Vec<u8>> {
    let catalog = client.commands().ok()?;
    if &catalog != grant {
        return None;
    }
    let Some(index) = index else {
        let names: Vec<_> = catalog.commands.iter().map(|c| &c.name).collect();
        return serde_json::to_vec(&names).ok();
    };
    let (_, outcome, _) = client.invoke(catalog.commands.get(index)?.clone()).ok()?;
    match outcome {
        ControlOutcome::Indeterminate | ControlOutcome::Completed | ControlOutcome::Unchanged => {
            None
        }
        _ => Some(outcome.name().as_bytes().to_vec()),
    }
}

fn execute(
    mode: &str,
    stream: UnixStream,
    intent: &[u8],
    grant: &ControlCatalog,
    generation: u64,
) -> Option<Vec<u8>> {
    match mode {
        "commands" | "invoke" => {
            let mut client = AdminClient::over(stream).ok()?;
            if mode == "invoke" && grant.commands.len() != 1 {
                return None;
            }
            command(&mut client, grant, (mode == "invoke").then_some(0))
                .filter(|reply| mode != "invoke" || reply == b"committed")
        }
        "inspect" => encode_inspection_snapshot(
            &watch::View::open(stream, generation)?.snapshot(watch::deadline())?,
        )
        .ok(),
        "input" => input(stream, intent),
        "capture" | "frames" => pictures(stream, mode == "frames"),
        "scroll" => scroll(stream, intent),
        "launch" => {
            let mut file = File::open(stream, &[b"launch-v1"], 2)?;
            file.write(&1u64.to_le_bytes())?;
            let started = [1u64.to_le_bytes(), 1u64.to_le_bytes()].concat();
            (file.read(0, 16)? == started).then(|| b"started".to_vec())
        }
        "copy" => File::open(stream, &[b"receive-v1"], 0)?.read(0, 4096),
        "paste" => {
            if !(1..=4096).contains(&intent.len()) || std::str::from_utf8(intent).is_err() {
                return None;
            }
            let mut file = File::open(stream, &[b"send-v1"], 1)?;
            file.write(intent)?;
            // The native receiver ends the transfer after its read.
            loop {
                let left = file.end.checked_duration_since(Instant::now())?;
                file.wire.wait_for_io(left).ok()?;
                match file.wire.poll() {
                    Err(sophia_9p_client::pipeline::PipelineError::Io(
                        io::ErrorKind::UnexpectedEof,
                    )) => break,
                    Ok(()) if file.wire.take_reply().is_none() => (),
                    _ => return None,
                }
            }
            Some(b"delivered".to_vec())
        }
        _ => None,
    }
}

fn respond(wire: &mut UnixStream, result: Option<Vec<u8>>) -> io::Result<()> {
    let result = result.ok_or_else(invalid)?;
    wire.write_all(&(result.len() as u32).to_le_bytes())?;
    wire.write_all(&result)
}

// A new proof is allowed only after both previous streams have closed.
pub(super) fn session(
    wire: &mut UnixStream,
    grant: &ControlCatalog,
    generation: u64,
    invoke: bool,
) -> io::Result<bool> {
    let commands = receive_stream(wire, b'C');
    let inspection = receive_stream(wire, b'V');
    let mut requests = bounded(receive_stream(wire, b'Q'));
    let mut client = AdminClient::over(commands.try_clone()?).map_err(|_| invalid())?;
    let mut view = watch::View::open(inspection.try_clone()?, generation).ok_or_else(invalid)?;
    let mut caller = None;
    for i in 0..=8 {
        let result = match read::<1>(&mut requests)[0] {
            op @ (0 | 11) if i > 0 => {
                wire.write_all(&[if op == 11 { 3 } else { 1 }])?;
                assert_eq!(read::<1>(wire), [2]);
                require_closed(&commands);
                require_closed(&inspection);
                return Ok(op == 11);
            }
            _ if i == 8 => return Err(invalid()),
            1 => command(&mut client, grant, None),
            2 => encode_inspection_snapshot(
                &view
                    .inspect(&mut caller, watch::deadline())
                    .ok_or_else(invalid)?,
            )
            .ok(),
            12 => serde_json::to_vec(
                &view
                    .wait(&mut caller, watch::deadline())
                    .ok_or_else(invalid)?,
            )
            .ok(),
            op @ 3..=10 if invoke => {
                let mut witness = None;
                let before = view
                    .inspect(&mut witness, watch::deadline())
                    .ok_or_else(invalid)?;
                let mut reply =
                    command(&mut client, grant, Some(usize::from(op - 3))).ok_or_else(invalid)?;
                // The command reply can precede publication of the new focus.
                let end = watch::deadline();
                while reply == b"committed" && Instant::now() < end {
                    match view.wait(&mut witness, end).ok_or_else(invalid)? {
                        watch::Update::Changed(after) => {
                            if switched_focus(&before.snapshot, &after.snapshot) {
                                reply = b"switched".to_vec();
                                break;
                            }
                        }
                        watch::Update::Timeout | watch::Update::Gap(_) => break,
                    }
                }
                view.close(&mut witness).ok_or_else(invalid)?;
                Some(reply)
            }
            _ => return Err(invalid()),
        };
        respond(&mut requests, result)?;
    }
    Err(invalid())
}

pub(super) fn run(
    mode: &str,
    wire: &mut UnixStream,
    grant: &ControlCatalog,
    generation: u64,
) -> io::Result<()> {
    let tag = match mode {
        "commands" | "invoke" => b'C',
        "inspect" => b'V',
        "input" | "scroll" => b'I',
        "capture" | "frames" => b'F',
        "launch" => b'L',
        "copy" | "paste" => b'P',
        _ => return Err(invalid()),
    };
    let mut intent = vec![];
    if std::env::var("TRIAL_AGENT").as_deref() == Ok("chosen") {
        let mut header = [0];
        wire.read_exact(&mut header)?;
        let [count] = header;
        if mode != "input" || !(1..=16).contains(&count) {
            return Err(invalid());
        }
        intent.resize(usize::from(count) * 16, 0);
        wire.read_exact(&mut intent)?;
    } else if matches!(mode, "input" | "paste" | "scroll") {
        std::fs::File::open("/intent")?
            .take(4097)
            .read_to_end(&mut intent)?;
        if intent.len() > 4096 {
            return Err(invalid());
        }
    }
    let stream = agent_io::try_receive_stream(wire, tag)?;
    respond(
        wire,
        execute(mode, stream.try_clone()?, &intent, grant, generation),
    )?;
    stop_barrier(wire)?;
    require_closed(&stream);
    Ok(())
}
