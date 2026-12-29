//! Private t364 step 4 desktop trial peer. One connected 9P stream on
//! standard input, one mode argument. Prints no content, pixels or input.
use std::io::Write;
use std::os::fd::{AsFd, BorrowedFd};
use std::os::unix::net::UnixStream;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use sophia_9p_client::pipeline::{Pipeline, PipelineError, PipelineLimits, Reply};
use sophia_9p_client::records::{Fid, Tag};

const REPLY_WAIT: Duration = Duration::from_secs(2);
const TRIAL: Duration = Duration::from_secs(10);
const OBSERVE: Duration = Duration::from_secs(4);
const PAUSE: Duration = Duration::from_millis(5);
const EAGAIN: u32 = 11;
const EACCES: u32 = 13;
const EBUSY: u32 = 16;
const EINVAL: u32 = 22;
const ESTALE: u32 = 116;
const XR24: u32 = u32::from_le_bytes(*b"XR24");
const KEY: u8 = 1;
const BUTTON: u8 = 2;
const MOTION: u8 = 3;
const SCROLL: u8 = 4;
const FILL: [u8; 4] = [0x7c, 0x36, 0xad, 0xff];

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
    /// The topology its frames must name, or zero to accept any.
    topology: u64,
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
    fn write(&mut self, record: &[u8]) -> Result<u32, &'static str> {
        let tag = self.wire.write(self.file, 0, record).map_err(transport)?;
        match self.wire.wait(tag, self.limit()).map_err(transport)? {
            Reply::Write(count) if count as usize == record.len() => Ok(0),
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
            if data.as_chunks::<4>().0.iter().any(|p| *p != pixel) {
                return Err("pixels");
            }
        }
        Ok(())
    }

    /// Pin the latest installed frame: packed XR24 without row
    /// padding, at most 32 MiB. None while there is no frame.
    fn pin(&mut self) -> Result<Option<Header>, &'static str> {
        let h = match self.read(0, 48)? {
            Ok(h) => h,
            Err(EAGAIN) => return Ok(None),
            Err(_) => return Err("header_refused"),
        };
        let f = Header {
            topology: u64_at(&h, 0),
            scene: u64_at(&h, 8),
            output: u64_at(&h, 16),
            serial: u32_at(&h, 24),
            width: u32_at(&h, 28),
            height: u32_at(&h, 32),
        };
        let pixels = u64::from(f.width) * u64::from(f.height);
        if f.topology == 0
            || (self.topology != 0 && f.topology != self.topology)
            || f.scene == 0
            || f.output == 0
            || f.serial == 0
            || pixels == 0
            || pixels > 8 << 20
            || u64::from(u32_at(&h, 36)) != u64::from(f.width) * 4
            || u32_at(&h, 40) != XR24
            || u32_at(&h, 44) != 0
        {
            return Err("header_format");
        }
        Ok(Some(f))
    }

    /// The column of the last of 32 consecutive `fill` pixels in one row of
    /// `rows`, and that row. None when the pin was withdrawn or no row has
    /// such a run. Every inspected pixel must be opaque.
    fn scan(
        &mut self,
        f: Header,
        rows: std::ops::Range<usize>,
        fill: [u8; 4],
    ) -> Result<Option<(usize, usize)>, &'static str> {
        let width = f.width as usize;
        let total = rows.end.min(f.height as usize) * width * 4;
        let mut run = 0;
        for index in (rows.start * width * 4..total).step_by(4096) {
            let offset = u64::from(f.serial) << 32 | index as u64;
            let data = match self.read(offset, (total - index).min(4096))? {
                Ok(data) => data,
                Err(ESTALE) => return Ok(None),
                Err(_) => return Err("pixels_refused"),
            };
            for (i, pixel) in data.as_chunks::<4>().0.iter().enumerate() {
                let at = index / 4 + i;
                if pixel[3] != 0xff {
                    return Err("alpha");
                }
                if at.is_multiple_of(width) {
                    run = 0;
                }
                run = if *pixel == fill { run + 1 } else { 0 };
                if run == 32 {
                    return Ok(Some((at % width, at / width)));
                }
            }
        }
        Ok(None)
    }

    /// True when the pinned frame shows the witness mark exactly at `at` with
    /// `fill` on both sides. False when it is not there or the pin went.
    fn marked(
        &mut self,
        f: Header,
        fill: [u8; 4],
        at: (i32, i32),
        mark: [u8; 4],
    ) -> Result<bool, &'static str> {
        let index = (at.1 as u64 * u64::from(f.width) + at.0 as u64 - 1) * 4;
        match self.read(u64::from(f.serial) << 32 | index, 12)? {
            Ok(p) => Ok(p[..4] == fill && p[4..8] == mark && p[8..] == fill),
            Err(ESTALE) => Ok(false),
            Err(_) => Err("pixels_refused"),
        }
    }

    /// On interruption one pixel read may still complete before the close.
    fn closed(&mut self, mut pixels: Option<Tag>) -> Result<(), &'static str> {
        use std::io::ErrorKind::{ConnectionReset, UnexpectedEof};
        let interrupted = pixels.is_some();
        loop {
            let left = self.end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err("no_eof");
            }
            self.wire.wait_for_io(left).map_err(transport)?;
            // A poll can decode the pixel reply and observe EOF in the same pass.
            let status = self.wire.poll();
            while let Some((tag, reply)) = self.wire.take_reply() {
                if pixels.take() != Some(tag) || !matches!(reply, Reply::Read(d) if d.len() == 4096)
                {
                    return Err("unexpected_reply");
                }
            }
            match status {
                Ok(()) => {}
                Err(PipelineError::Io(UnexpectedEof)) => return Ok(()),
                Err(PipelineError::Io(ConnectionReset)) if interrupted => return Ok(()),
                Err(_) => return Err("close"),
            }
        }
    }

    /// Poll until a frame not yet scanned shows the first fill.
    fn first_fill(&mut self) -> Result<(Header, (usize, usize)), &'static str> {
        let mut seen = 0;
        loop {
            if let Some(f) = self.pin()?
                && f.serial != seen
            {
                seen = f.serial;
                if let Some(hit) = self.scan(f, 0..f.height as usize, FILL)? {
                    return Ok((f, hit));
                }
            }
            self.pause()?;
        }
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

fn input(p: &mut Peer, two: bool) -> Result<(), &'static str> {
    let Ok(views) = p.read(16, 192)? else {
        return Err("views_refused");
    };
    let first = (u64_at(&views, 8), u64_at(&views, 16));
    let second = (u64_at(&views, 32), u64_at(&views, 40));
    if u64_at(&views, 0) != 1
        || first.0 == 0
        || first.1 == 0
        || (two && (first != (11, 1) || u64_at(&views, 24) != 1 || second != (21, 2)))
        || views[if two { 48 } else { 24 }..].iter().any(|b| *b != 0)
    {
        return Err("views");
    }
    // Pause is a physical stop and is never queued.
    if p.write(&event(KEY, 1, 119, first, (0, 0), 0))? != EACCES {
        return Err("pause");
    }
    p.apply(event(KEY, 1, 30, first, (0, 0), 0))?;
    p.apply(event(KEY, 0, 30, first, (0, 0), 0))?;
    if !two {
        return Ok(());
    }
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
    p.first_fill().map(|_| ())
}

/// Find the first fill and apply key, scroll and press inside it. The first
/// image stays pinned.
fn begin(frames: &mut Peer, input: &mut Peer) -> Result<(Header, usize, (i32, i32)), &'static str> {
    let (first, (end, row)) = frames.first_fill()?;
    // Inside the run and the rows below it, with room for the drag.
    if row + 6 >= first.height as usize {
        return Err("hit_edge");
    }
    let (x, y) = (end as i32 - 16, row as i32 + 5);
    let place = (first.scene, first.output);
    input.apply(event(KEY, 1, 30, place, (0, 0), 0))?;
    input.apply(event(KEY, 0, 30, place, (0, 0), 0))?;
    input.apply(event(SCROLL, 0, 0, place, (x, y), 120))?;
    input.apply(event(BUTTON, 1, 272, place, (x, y), 0))?;
    Ok((first, row, (x, y)))
}

/// The owner stops the grant when the drag motion is queued. The motion gets
/// its full Rwrite and then both streams end. No release is written here.
fn interrupt(frames: &mut Peer, input: &mut Peer) -> Result<(), &'static str> {
    use std::io::ErrorKind::{ConnectionReset, UnexpectedEof};
    let (first, _, (x, y)) = begin(frames, input)?;
    // Leave a pixel read outstanding on the pinned image.
    let pixels = frames
        .wire
        .read(frames.file, u64::from(first.serial) << 32, 4096)
        .map_err(transport)?;
    frames.wire.poll().map_err(transport)?;
    let motion = event(MOTION, 0, 0, (first.scene, first.output), (x + 4, y + 1), 0);
    if input.write(&motion)? != 0 {
        return Err("motion_write");
    }
    // Ask for the motion result. The close must come in its place.
    let result = input.wire.read(input.file, 0, 16).map_err(transport)?;
    match input.wire.wait(result, input.limit()) {
        Err(PipelineError::Io(UnexpectedEof | ConnectionReset)) => {}
        _ => return Err("motion_reply"),
    }
    frames.closed(Some(pixels))
}

/// Installed combined grant. Find the first fill, act inside it, then see
/// the second fill in a newer frame.
fn act(frames: &mut Peer, input: &mut Peer) -> Result<(), &'static str> {
    const NEXT: [u8; 4] = [0xda, 0x7c, 0x31, 0xff];
    // The witness marks its delivered press and release points.
    const PRESS: [u8; 4] = [0x00, 0xe0, 0xff, 0xff];
    const RELEASE: [u8; 4] = [0xff, 0xe0, 0x00, 0xff];
    let (first, row, (x, y)) = begin(frames, input)?;
    let place = (first.scene, first.output);
    input.apply(event(MOTION, 0, 0, place, (x + 4, y + 1), 0))?;
    input.apply(event(BUTTON, 0, 272, place, (x + 4, y + 1), 0))?;
    let mut seen = first.serial;
    loop {
        if let Some(f) = frames.pin()?
            && f.serial > first.serial
            && f.serial != seen
        {
            // A repaint may advance the scene. The output may not change.
            if (f.output, f.width, f.height) != (first.output, first.width, first.height) {
                return Err("identity");
            }
            seen = f.serial;
            // The same row and the two marks: a whole frame is hundreds of
            // round trips, and a moved layout would break the aim anyway.
            if frames.scan(f, row..row + 1, NEXT)?.is_some()
                && frames.marked(f, NEXT, (x, y), PRESS)?
                && frames.marked(f, NEXT, (x + 4, y + 1), RELEASE)?
            {
                return Ok(());
            }
        }
        frames.pause()?;
    }
}

/// A missing pin cannot establish that the notice was absent.
fn checked_lock_frame(frames: &mut Peer, f: Header) -> Result<Header, &'static str> {
    const NOTICE: [u8; 4] = [0x25, 0x19, 0x7e, 0xff];
    let total = 40 * f.width as usize * 4;
    for index in (0..total).step_by(4096) {
        let offset = u64::from(f.serial) << 32 | index as u64;
        let data = match frames.read(offset, (total - index).min(4096))? {
            Ok(data) => data,
            Err(ESTALE) => return Err("withdrawn"),
            Err(_) => return Err("pixels_refused"),
        };
        for pixel in data.as_chunks::<4>().0 {
            if pixel[3] != 255 {
                return Err("alpha");
            }
            if *pixel == NOTICE {
                return Err("notice");
            }
        }
    }
    frames.pin()?.ok_or("withdrawn")
}

/// The locked login paints one color per accepted step. Hold the last key until
/// the owner ends both streams. The virtual guest owns its topology number.
fn locked_login(frames: &mut Peer, input: &mut Peer) -> Result<(), &'static str> {
    const COLORS: [[u8; 4]; 4] = [
        [0xce, 0x12, 0x6f, 0xff],
        [0xde, 0x60, 0x23, 0xff],
        [0x54, 0x99, 0x17, 0xff],
        [0xc3, 0x36, 0x91, 0xff],
    ];
    frames.topology = 0;
    let mut last: Option<Header> = None;
    for (stage, color) in COLORS.into_iter().enumerate() {
        let (f, (x, y)) = loop {
            if let Some(f) = frames.pin()?
                && last.is_none_or(|l| f.serial > l.serial)
                && let Some(hit) = frames.scan(f, 0..8, color)?
            {
                break (f, hit);
            }
            frames.pause()?;
        };
        frames.topology = f.topology;
        if (f.width, f.height) != (1280, 720)
            || last.is_some_and(|l| (l.scene, l.output) != (f.scene, f.output))
        {
            return Err("changed_route");
        }
        last = Some(f);
        eprintln!("remote_test=color {stage}");
        // The host samples its scanout at each color.
        std::thread::sleep(Duration::from_millis(300));
        let place = (f.scene, f.output);
        let mut step = match stage {
            0 | 1 => {
                let at = (x as i32 - 10, y as i32 + 5);
                event(BUTTON, u8::from(stage == 0), 272, place, at, 0)
            }
            2 => event(KEY, 1, 45, place, (0, 0), 0),
            _ => break,
        };
        step[8..16].copy_from_slice(&f.topology.to_le_bytes());
        input.apply(step)?;
    }
    let f = last.ok_or("no_frame")?;
    // The host samples for 300 ms. A newer publication can be valid, but
    // it must pass the same checks and remain current through the scan.
    let latest = checked_lock_frame(frames, f)?;
    if latest != f {
        if latest.serial <= f.serial {
            return Err("changed_image");
        }
        if latest
            != (Header {
                serial: latest.serial,
                ..f
            })
        {
            return Err("changed_route");
        }
        if frames.scan(latest, 0..8, COLORS[3])?.is_none()
            || checked_lock_frame(frames, latest)? != latest
        {
            return Err("changed_image");
        }
    }
    eprintln!("remote_test=held");
    input.closed(None)?;
    frames.closed(None)
}

/// Version, attach, walk and open one preassigned stream.
fn open(fd: BorrowedFd<'_>, name: &[u8], flags: u32, end: Instant) -> Result<Peer, &'static str> {
    let owned = fd.try_clone_to_owned().map_err(|_| "stream")?;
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
    Ok(Peer {
        wire,
        file,
        end,
        sequence: 0,
        topology: 1,
    })
}

/// One start through the sole launch file. Nothing about it is printed.
fn launch(p: &mut Peer) -> Result<(), &'static str> {
    // No result before a control: an empty Rread.
    let tag = p.wire.read(p.file, 0, 16).map_err(transport)?;
    match p.wire.wait(tag, p.limit()).map_err(transport)? {
        Reply::Read(data) if data.is_empty() => {}
        _ => return Err("early_result"),
    }
    if p.write(&2u64.to_le_bytes())? != EINVAL {
        return Err("invalid");
    }
    if p.write(&1u64.to_le_bytes())? != 0 {
        return Err("refused");
    }
    // Sequence 1, outcome 1 started, cause 0.
    match p.read(0, 16)? {
        Ok(result) if result == [1, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0] => {}
        Ok(_) => return Err("result"),
        Err(_) => return Err("result_refused"),
    }
    // One start per grant, also after its result was read.
    if p.write(&1u64.to_le_bytes())? != EBUSY {
        return Err("second");
    }
    Ok(())
}

fn run() -> Result<(), &'static str> {
    let mut args = std::env::args();
    let (Some(_), Some(mode), None) = (args.next(), args.next(), args.next()) else {
        return Err("arguments");
    };
    let quick = matches!(
        mode.as_str(),
        "capture" | "observe" | "act" | "interrupt" | "launch" | "keys"
    );
    let end = Instant::now() + if quick { OBSERVE } else { TRIAL };
    if mode == "locked-login" {
        let end = Instant::now() + Duration::from_secs(12);
        let mut frames = open(std::io::stdin().as_fd(), b"frames-v1", 0, end)?;
        let mut input = open(std::io::stdout().as_fd(), b"input-v1", 2, end)?;
        return locked_login(&mut frames, &mut input);
    }
    if matches!(mode.as_str(), "act" | "interrupt") {
        // Standard output is the input stream here. Never print to it.
        let mut frames = open(std::io::stdin().as_fd(), b"frames-v1", 0, end)?;
        let mut input = open(std::io::stdout().as_fd(), b"input-v1", 2, end)?;
        if mode == "act" {
            act(&mut frames, &mut input)?;
        } else {
            interrupt(&mut frames, &mut input)?;
        }
        eprintln!("desktop_peer {mode} pass");
        return Ok(());
    }
    type Run = fn(&mut Peer) -> Result<(), &'static str>;
    let (name, flags, role): (&[u8], u32, Run) = match mode.as_str() {
        "send" => (b"send-v1", 1, |p| {
            if p.write(&[0xff])? != EINVAL {
                return Err("invalid_text");
            }
            loop {
                match p.write(b"paste")? {
                    EAGAIN => p.pause()?,
                    0 => break,
                    _ => return Err("send"),
                }
            }
            if p.write(b"paste")? != EBUSY {
                return Err("repeated_send");
            }
            Ok(())
        }),
        "receive" => (b"receive-v1", 0, |p| {
            loop {
                let tag = p.wire.read(p.file, 0, 4096).map_err(transport)?;
                match p.wire.wait(tag, p.limit()).map_err(transport)? {
                    Reply::Read(bytes) if bytes == b"paste" => return Ok(()),
                    Reply::Error(e) if e.0 == EAGAIN => p.pause()?,
                    _ => return Err("receive"),
                }
            }
        }),
        "input" => (b"input-v1", 2, |p| input(p, true)),
        "keys" => (b"input-v1", 2, |p| input(p, false)),
        "frames" => (b"frames-v1", 0, frames),
        "observe" => (b"frames-v1", 0, observe),
        "capture" => (b"capture-v1", 0, |p| {
            let (first, _) = p.first_fill()?;
            if first.serial != 1 || p.pin()? != Some(first) {
                return Err("capture_changed");
            }
            Ok(())
        }),
        "launch" => (b"launch-v1", 2, launch),
        _ => return Err("mode"),
    };
    let mut peer = open(std::io::stdin().as_fd(), name, flags, end)?;
    role(&mut peer)?;
    let mut out = std::io::stdout();
    writeln!(out, "desktop_peer {mode} pass")
        .and_then(|()| out.flush())
        .map_err(|_| "stdout")?;
    // The agent keeps a clone through stop: leave without clunk or EOF.
    if quick {
        return Ok(());
    }
    // Hold the stream until the owner closes it.
    peer.closed(None)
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
