//! One request in a fresh disposable launch. Only the authenticated
//! rendezvous carries the result. Never send private bytes to diagnostics.
use super::*;
use sophia_9p_client::pipeline::{Pipeline, PipelineLimits, Reply};
use sophia_9p_client::records::Fid;
use std::io;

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
                max_outstanding: 1,
                max_fids: 2,
                max_buffered_input: 8192,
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

fn capture(stream: UnixStream) -> Option<Vec<u8>> {
    let mut file = File::open(stream, &[b"capture-v1"], 0)?;
    let header = file.read(0, 48)?;
    let word = |offset: usize| u32::from_le_bytes(header[offset..offset + 4].try_into().unwrap());
    if header.len() != 48
        || header[..8] == [0; 8]
        || header[8..16] == [0; 8]
        || header[16..24] == [0; 8]
    {
        return None;
    }
    let (serial, width, height) = (word(24), word(28), word(32));
    let pixels = width.checked_mul(height)?;
    if serial == 0
        || !(1..=4194304).contains(&pixels)
        || word(36) != width * 4
        || &header[40..44] != b"XR24"
        || word(44) != 0
    {
        return None;
    }
    let mut ppm = format!("P6\n{width} {height}\n255\n").into_bytes();
    for offset in (0..pixels * 4).step_by(4096) {
        let n = (pixels * 4 - offset).min(4096);
        let data = file.read(u64::from(serial) << 32 | u64::from(offset), n)?;
        if data.len() != n as usize {
            return None;
        }
        for p in data.chunks_exact(4) {
            ppm.extend([p[2], p[1], p[0]]);
        }
    }
    Some(ppm)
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
            let catalog = client.commands().ok()?;
            if &catalog != grant {
                return None;
            }
            if mode == "commands" {
                let names: Vec<_> = catalog.commands.iter().map(|c| &c.name).collect();
                return serde_json::to_vec(&names).ok();
            }
            let [command] = catalog.commands.as_slice() else {
                return None;
            };
            let (_, outcome, _) = client.invoke(command.clone()).ok()?;
            (outcome == ControlOutcome::Committed).then(|| b"committed".to_vec())
        }
        "inspect" => {
            let mut view = Client::over(stream, ClientLimits::default()).ok()?;
            let root = view.attach(b"", b"").ok()?;
            let mut file = view.walk(&root, &[b"snapshot"]).ok()?;
            view.open(&mut file, false).ok()?;
            let bytes = view
                .read_to_end(&file, INSPECTION_MAX_SNAPSHOT_BYTES)
                .ok()?;
            let record = decode_inspection_snapshot(&bytes).ok()?;
            (record.generation == generation && record.snapshot.state == InspectionState::Ready)
                .then_some(bytes)
        }
        "input" => input(stream, intent),
        "capture" => capture(stream),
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

pub(super) fn run(
    mode: &str,
    wire: &mut UnixStream,
    grant: &ControlCatalog,
    generation: u64,
) -> io::Result<()> {
    let tag = match mode {
        "commands" | "invoke" => b'C',
        "inspect" => b'V',
        "input" => b'I',
        "capture" => b'F',
        "copy" | "paste" => b'P',
        _ => return Err(invalid()),
    };
    let mut intent = vec![];
    std::fs::File::open("/intent")?
        .take(4097)
        .read_to_end(&mut intent)?;
    if intent.len() > 4096 {
        return Err(invalid());
    }
    let stream = receive_stream(wire, tag);
    let result =
        execute(mode, stream.try_clone()?, &intent, grant, generation).ok_or_else(invalid)?;
    wire.write_all(&(result.len() as u32).to_le_bytes())?;
    wire.write_all(&result)?;
    stop_barrier(wire);
    require_closed(&stream);
    Ok(())
}
