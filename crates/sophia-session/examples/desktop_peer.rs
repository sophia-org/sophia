//! Private t364 step 4 desktop trial peer. One connected 9P stream on
//! standard input, one mode argument. Prints no content, pixels or input.
use std::io::Write;
use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use sophia_9p_client::pipeline::{Pipeline, PipelineError, PipelineLimits, Reply};
use sophia_9p_client::records::Fid;

const REPLY_WAIT: Duration = Duration::from_secs(2);
const TRIAL: Duration = Duration::from_secs(10);
const OBSERVE: Duration = Duration::from_secs(4);
const PAUSE: Duration = Duration::from_millis(5);
const EAGAIN: u32 = 11;
const EACCES: u32 = 13;
const ESTALE: u32 = 116;
const XR24: u32 = u32::from_le_bytes(*b"XR24");
const KEY: u8 = 1;
const BUTTON: u8 = 2;
const MOTION: u8 = 3;
const SCROLL: u8 = 4;

#[derive(Clone, Copy, Eq, PartialEq)]
struct Header {
    topology: u64,
    scene: u64,
    output: u64,
    serial: u32,
    width: u32,
    height: u32,
}

struct Peer {
    wire: Pipeline,
    file: Fid,
    end: Instant,
    sequence: u64,
}

fn transport(error: PipelineError) -> &'static str {
    match error {
        PipelineError::Timeout => "timeout",
        _ => "transport",
    }
}

fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

fn u64_at(bytes: &[u8], at: usize) -> u64 {
    u64::from(u32_at(bytes, at)) | u64::from(u32_at(bytes, at + 4)) << 32
}

impl Peer {
    fn limit(&self) -> Instant {
        (Instant::now() + REPLY_WAIT).min(self.end)
    }

    fn pause(&self) -> Result<(), &'static str> {
        if Instant::now() + PAUSE >= self.end {
            return Err("timeout");
        }
        std::thread::sleep(PAUSE);
        Ok(())
    }

    /// Exactly `count` bytes, or the server's error number.
    fn read(&mut self, offset: u64, count: usize) -> Result<Result<Vec<u8>, u32>, &'static str> {
        let tag = self
            .wire
            .read(self.file, offset, count as u32)
            .map_err(transport)?;
        match self.wire.wait(tag, self.limit()).map_err(transport)? {
            Reply::Read(data) if data.len() == count => Ok(Ok(data)),
            Reply::Read(_) => Err("length"),
            Reply::Error(errno) if errno.0 != 0 => Ok(Err(errno.0)),
            _ => Err("read_reply"),
        }
    }

    /// Zero for a full Rwrite, otherwise the server's error number.
    fn write(&mut self, record: &[u8; 48]) -> Result<u32, &'static str> {
        let tag = self.wire.write(self.file, 0, record).map_err(transport)?;
        match self.wire.wait(tag, self.limit()).map_err(transport)? {
            Reply::Write(48) => Ok(0),
            Reply::Error(errno) if errno.0 != 0 => Ok(errno.0),
            _ => Err("write_reply"),
        }
    }

    /// Queue one transition and require the next applied result.
    fn apply(&mut self, record: [u8; 48]) -> Result<(), &'static str> {
        if self.write(&record)? != 0 {
            return Err("refused");
        }
        let Ok(result) = self.read(0, 16)? else {
            return Err("result_refused");
        };
        self.sequence += 1;
        // Outcome 1 applied, cause 0, as in docs/sophia-driver-files.md.
        if u64_at(&result, 0) != self.sequence
            || u32_at(&result, 8) != 1
            || u32_at(&result, 12) != 0
        {
            return Err("result");
        }
        Ok(())
    }

    fn header(&mut self, want: Header, repeated: Option<Header>) -> Result<(), &'static str> {
        loop {
            match self.read(0, 48)? {
                Err(EAGAIN) => {}
                Err(_) => return Err("header_refused"),
                Ok(h) => {
                    let found = Header {
                        topology: u64_at(&h, 0),
                        scene: u64_at(&h, 8),
                        output: u64_at(&h, 16),
                        serial: u32_at(&h, 24),
                        width: u32_at(&h, 28),
                        height: u32_at(&h, 32),
                    };
                    if u32_at(&h, 36) != found.width.wrapping_mul(4)
                        || u32_at(&h, 40) != XR24
                        || u32_at(&h, 44) != 0
                    {
                        return Err("header_format");
                    }
                    if found == want {
                        return Ok(());
                    }
                    // Anything but the frame already seen is an obsolete or foreign frame.
                    if Some(found) != repeated {
                        return Err("header");
                    }
                }
            }
            self.pause()?;
        }
    }

    fn pixels(&mut self, serial: u32, total: usize, pixel: [u8; 4]) -> Result<(), &'static str> {
        for index in (0..total).step_by(4096) {
            let count = (total - index).min(4096);
            let Ok(data) = self.read(u64::from(serial) << 32 | index as u64, count)? else {
                return Err("pixels_refused");
            };
            if data.chunks_exact(4).any(|p| p != pixel) {
                return Err("pixels");
            }
        }
        Ok(())
    }

    /// True at 32 consecutive `fill` pixels in one row. False when the pin
    /// was withdrawn or the frame has no such run. Every pixel must be opaque.
    fn scan(
        &mut self,
        serial: u32,
        width: usize,
        total: usize,
        fill: [u8; 4],
    ) -> Result<bool, &'static str> {
        let mut run = 0;
        for index in (0..total).step_by(4096) {
            let offset = u64::from(serial) << 32 | index as u64;
            let data = match self.read(offset, (total - index).min(4096))? {
                Ok(data) => data,
                Err(ESTALE) => return Ok(false),
                Err(_) => return Err("pixels_refused"),
            };
            for (i, pixel) in data.chunks_exact(4).enumerate() {
                if pixel[3] != 0xff {
                    return Err("alpha");
                }
                if (index / 4 + i).is_multiple_of(width) {
                    run = 0;
                }
                run = if pixel == fill { run + 1 } else { 0 };
                if run == 32 {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }
}

fn event(
    kind: u8,
    pressed: u8,
    code: u32,
    place: (u64, u64),
    at: (i32, i32),
    vertical: i32,
) -> [u8; 48] {
    let mut r = [0u8; 48];
    r[0] = kind;
    r[1] = pressed;
    r[4..8].copy_from_slice(&code.to_le_bytes());
    r[8..16].copy_from_slice(&1u64.to_le_bytes());
    r[16..24].copy_from_slice(&place.0.to_le_bytes());
    r[24..32].copy_from_slice(&place.1.to_le_bytes());
    r[32..36].copy_from_slice(&at.0.to_le_bytes());
    r[36..40].copy_from_slice(&at.1.to_le_bytes());
    r[44..48].copy_from_slice(&vertical.to_le_bytes());
    r
}

fn input(p: &mut Peer) -> Result<(), &'static str> {
    let (first, second) = ((11, 1), (21, 2));
    // Pause is a physical stop and is never queued.
    if p.write(&event(KEY, 1, 119, first, (0, 0), 0))? != EACCES {
        return Err("pause");
    }
    p.apply(event(KEY, 1, 30, first, (0, 0), 0))?;
    p.apply(event(KEY, 0, 30, first, (0, 0), 0))?;
    p.apply(event(MOTION, 0, 0, first, (12, 34), 0))?;
    p.apply(event(MOTION, 0, 0, second, (8, 10), 0))?;
    p.apply(event(SCROLL, 0, 0, second, (8, 10), 120))?;
    p.apply(event(BUTTON, 1, 272, second, (8, 10), 0))?;
    p.apply(event(MOTION, 0, 0, second, (10, 12), 0))?;
    p.apply(event(BUTTON, 0, 272, second, (10, 12), 0))
}

fn frames(p: &mut Peer) -> Result<(), &'static str> {
    let first = Header {
        topology: 1,
        scene: 11,
        output: 1,
        serial: 1,
        width: 64,
        height: 32,
    };
    let second = Header {
        topology: 2,
        scene: 22,
        output: 2,
        serial: 3,
        width: 32,
        height: 16,
    };
    p.header(first, None)?;
    p.pixels(1, 64 * 32 * 4, [0x11, 0x22, 0x33, 0xff])?;
    if p.read(2 << 32, 4096)? != Err(ESTALE) {
        return Err("wrong_serial");
    }
    let mut out = std::io::stdout();
    writeln!(out, "desktop_peer frames first")
        .and_then(|()| out.flush())
        .map_err(|_| "stdout")?;
    p.header(second, Some(first))?;
    p.pixels(3, 32 * 16 * 4, [0x44, 0x55, 0x66, 0xff])
}

/// Installed witness: a topology 1 frame showing the fixed fill.
fn observe(p: &mut Peer) -> Result<(), &'static str> {
    let mut seen = 0;
    loop {
        match p.read(0, 48)? {
            Err(EAGAIN) => {}
            Err(_) => return Err("header_refused"),
            Ok(h) => {
                let (serial, width) = (u32_at(&h, 24), u32_at(&h, 28));
                let pixels = u64::from(width) * u64::from(u32_at(&h, 32));
                // At most 32 MiB of packed XR24, no row padding.
                if u64_at(&h, 0) != 1
                    || u64_at(&h, 8) == 0
                    || u64_at(&h, 16) == 0
                    || serial == 0
                    || pixels == 0
                    || pixels > 8 << 20
                    || u64::from(u32_at(&h, 36)) != u64::from(width) * 4
                    || u32_at(&h, 40) != XR24
                    || u32_at(&h, 44) != 0
                {
                    return Err("header_format");
                }
                let total = pixels as usize * 4;
                if serial != seen
                    && p.scan(serial, width as usize, total, [0x7c, 0x36, 0xad, 0xff])?
                {
                    return Ok(());
                }
                seen = serial;
            }
        }
        p.pause()?;
    }
}

fn run() -> Result<(), &'static str> {
    let mut args = std::env::args();
    let (Some(_), Some(mode), None) = (args.next(), args.next(), args.next()) else {
        return Err("arguments");
    };
    type Run = fn(&mut Peer) -> Result<(), &'static str>;
    let (name, flags, role): (&[u8], u32, Run) = match mode.as_str() {
        "input" => (b"input-v1", 2, input),
        "frames" => (b"frames-v1", 0, frames),
        "observe" => (b"frames-v1", 0, observe),
        _ => return Err("mode"),
    };
    let end = Instant::now() + if mode == "observe" { OBSERVE } else { TRIAL };
    let owned = std::io::stdin()
        .as_fd()
        .try_clone_to_owned()
        .map_err(|_| "stdin")?;
    let limits = PipelineLimits {
        msize: 8192,
        max_outstanding: 2,
        max_fids: 2,
        max_buffered_output: 8192,
        max_buffered_input: 8192,
    };
    let mut wire =
        Pipeline::over(UnixStream::from(owned), limits, REPLY_WAIT).map_err(transport)?;
    let limit = Instant::now() + REPLY_WAIT;
    let (tag, root) = wire.attach(b"", b"").map_err(transport)?;
    let Reply::Attach(_) = wire.wait(tag, limit).map_err(transport)? else {
        return Err("attach");
    };
    let (tag, file) = wire.walk(root, &[name]).map_err(transport)?;
    match wire.wait(tag, limit).map_err(transport)? {
        Reply::Walk(qids) if qids.len() == 1 => {}
        _ => return Err("walk"),
    }
    let tag = wire.lopen(file, flags).map_err(transport)?;
    let Reply::Lopen { .. } = wire.wait(tag, limit).map_err(transport)? else {
        return Err("open");
    };
    let mut peer = Peer {
        wire,
        file,
        end,
        sequence: 0,
    };
    role(&mut peer)?;
    let mut out = std::io::stdout();
    writeln!(out, "desktop_peer {mode} pass")
        .and_then(|()| out.flush())
        .map_err(|_| "stdout")?;
    // The agent keeps a clone through stop: leave without clunk or EOF.
    if mode == "observe" {
        return Ok(());
    }
    // Hold the stream until the owner closes it. Only a clean EOF passes.
    loop {
        let left = end.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err("no_eof");
        }
        peer.wire.wait_for_io(left).map_err(transport)?;
        match peer.wire.poll() {
            Ok(()) => {}
            Err(PipelineError::Io(std::io::ErrorKind::UnexpectedEof)) => return Ok(()),
            Err(_) => return Err("close"),
        }
        if peer.wire.take_reply().is_some() {
            return Err("unexpected_reply");
        }
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(reason) => {
            eprintln!("desktop_peer fail reason={reason}");
            ExitCode::FAILURE
        }
    }
}
