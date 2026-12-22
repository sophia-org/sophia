//! Window driver contract peer for t364, over the pinned SDK's 9P pipeline.
//! One connected 9P stream on standard input. Arguments: a window in another
//! namespace, then after a reconnect the retired window too. Prints no wire
//! contents.
use sophia_9p_client::pipeline::{Pipeline, PipelineLimits, Reply};
use sophia_9p_client::records::{Fid, Tag};
use std::io::{Read, Write};
use std::os::{fd::AsFd, unix::net::UnixStream};
use std::process::ExitCode;
use std::time::{Duration, Instant};

const TRIAL: Duration = Duration::from_secs(6);
const ENOENT: u32 = 2;
const ESTALE: u32 = 116;
const RREADDIR: u8 = 41;
type Result<T> = std::result::Result<T, &'static str>;

struct Peer {
    wire: Pipeline,
    /// The same socket, for the one request the pinned pipeline lacks.
    stream: UnixStream,
    root: Fid,
    inject: Fid,
    end: Instant,
}

impl Peer {
    fn over(stream: UnixStream) -> Result<Self> {
        let end = Instant::now() + TRIAL;
        let limits = PipelineLimits {
            msize: 8192,
            max_outstanding: 2,
            max_fids: 8,
            max_buffered_output: 16384,
            max_buffered_input: 16384,
        };
        let raw = stream.try_clone().map_err(|_| "stdin")?;
        let mut wire = Pipeline::over(stream, limits, TRIAL).map_err(|_| "version")?;
        let (tag, root) = wire.attach(b"", b"").map_err(|_| "attach")?;
        let Ok(Reply::Attach(_)) = wire.wait(tag, end) else {
            return Err("attach");
        };
        let mut peer = Self {
            wire,
            stream: raw,
            root,
            inject: root,
            end,
        };
        peer.inject = peer.walk(root, &[b"inject"])?.map_err(|_| "walk")?;
        Ok(peer)
    }

    fn wait(&mut self, tag: Tag) -> Result<Reply> {
        self.wire.wait(tag, self.end).map_err(|_| "transport")
    }

    /// The new fid, or the server's error number.
    fn walk(&mut self, from: Fid, names: &[&[u8]]) -> Result<std::result::Result<Fid, u32>> {
        let (tag, fid) = self.wire.walk(from, names).map_err(|_| "transport")?;
        match self.wait(tag)? {
            Reply::Walk(qids) if qids.len() == names.len() => Ok(Ok(fid)),
            Reply::Error(e) => Ok(Err(e.0)),
            _ => Err("short_walk"),
        }
    }

    fn open(&mut self, fid: Fid, flags: u32) -> Result<()> {
        let tag = self.wire.lopen(fid, flags).map_err(|_| "transport")?;
        match self.wait(tag)? {
            Reply::Lopen { .. } => Ok(()),
            _ => Err("open"),
        }
    }

    fn refused(&mut self, name: &[u8], why: &'static str) -> Result<()> {
        match self.walk(self.inject, &[name])? {
            Err(ENOENT) => Ok(()),
            _ => Err(why),
        }
    }

    /// The only window this grant lists. Nothing else is in flight.
    // shortcut: use the raw directory request until the pinned pipeline supports readdir.
    fn only(&mut self) -> Result<Vec<u8>> {
        let fid = self.walk(self.root, &[b"inject"])?.map_err(|_| "walk")?;
        self.open(fid, 0)?;
        let mut request = 23u32.to_le_bytes().to_vec();
        request.extend([RREADDIR - 1, 0xF0, 0xFF]);
        request.extend(fid.0.to_le_bytes());
        request.extend(0u64.to_le_bytes());
        request.extend(4096u32.to_le_bytes());
        let mut exchange = || -> std::io::Result<Vec<u8>> {
            self.stream.set_nonblocking(false)?;
            self.stream.set_read_timeout(Some(TRIAL))?;
            self.stream.write_all(&request)?;
            let mut size = [0; 4];
            self.stream.read_exact(&mut size)?;
            let size = u32::from_le_bytes(size) as usize;
            let mut reply = vec![0; size.clamp(4, 4096) - 4];
            self.stream.read_exact(&mut reply)?;
            self.stream.set_nonblocking(true)?;
            Ok(reply)
        };
        let reply = exchange().map_err(|_| "transport")?;
        // Type, tag and byte count, then one entry: qid, cookie, dtype, name.
        let header = [RREADDIR, 0xF0, 0xFF, 40, 0, 0, 0];
        if reply.len() != 47 || reply[..7] != header || reply[28..31] != [4, 16, 0] {
            return Err("listing");
        }
        Ok(reply[31..].to_vec())
    }

    fn input(&mut self, window: &[u8]) -> Result<Fid> {
        let names: [&[u8]; 2] = [window, b"input"];
        let fid = self.walk(self.inject, &names)?.map_err(|_| "walk")?;
        self.open(fid, 2)?;
        Ok(fid)
    }

    /// evdev 30 down or up. Zero once accepted, or the server's error number.
    fn submit(&mut self, fid: Fid, press: bool) -> Result<u32> {
        let mut record = [0; 16];
        record[..5].copy_from_slice(&[16, 0, 1, u8::from(press), 30]);
        let tag = self.wire.write(fid, 0, &record).map_err(|_| "transport")?;
        match self.wait(tag)? {
            Reply::Write(16) => Ok(0),
            Reply::Error(e) => Ok(e.0),
            _ => Err("short_write"),
        }
    }

    /// The result cell's bytes, or the server's error number.
    fn result(&mut self, fid: Fid) -> Result<std::result::Result<Vec<u8>, u32>> {
        let tag = self.wire.read(fid, 0, 16).map_err(|_| "transport")?;
        match self.wait(tag)? {
            Reply::Read(data) => Ok(Ok(data)),
            Reply::Error(e) => Ok(Err(e.0)),
            _ => Err("result"),
        }
    }

    fn applied(&mut self, fid: Fid, press: bool, sequence: u64) -> Result<()> {
        let mut expected = sequence.to_le_bytes().to_vec();
        expected.extend(1u64.to_le_bytes()); // Applied with cause zero
        if self.submit(fid, press)? != 0 || self.result(fid)? != Ok(expected) {
            return Err("applied");
        }
        Ok(())
    }

    fn replace(&mut self, foreign: &[u8]) -> Result<()> {
        let window = self.only()?;
        self.refused(foreign, "foreign")?;
        let old = self.input(&window)?;
        self.applied(old, true, 1)?;
        // The owner replaces the window while this release is pending.
        if self.submit(old, false)? != 0 {
            return Err("release");
        }
        if self.result(old)? != Err(ESTALE) {
            return Err("stale_result");
        }
        if self.submit(old, true)? != ESTALE {
            return Err("stale_write");
        }
        self.refused(&window, "stale_name")?;
        self.refused(foreign, "foreign_again")?;
        let next = self.only()?;
        if next == window {
            return Err("reused_name");
        }
        let new = self.input(&next)?;
        self.applied(new, true, 3)?;
        // Leave without this release's result.
        match self.submit(new, false)? {
            0 => Ok(()),
            _ => Err("release"),
        }
    }

    fn reconnect(&mut self, foreign: &[u8], retired: &[u8]) -> Result<()> {
        let window = self.only()?;
        self.refused(foreign, "foreign")?;
        self.refused(retired, "retired")?;
        let file = self.input(&window)?;
        if self.result(file)? != Ok(Vec::new()) {
            return Err("inherited");
        }
        self.applied(file, true, 1)?;
        self.applied(file, false, 2)
    }
}

fn run() -> Result<()> {
    let names: Vec<String> = std::env::args().skip(1).collect();
    let owned = std::io::stdin()
        .as_fd()
        .try_clone_to_owned()
        .map_err(|_| "stdin")?;
    let mut peer = Peer::over(UnixStream::from(owned))?;
    let phase = match names.as_slice() {
        [foreign] => {
            peer.replace(foreign.as_bytes())?;
            "replace"
        }
        [foreign, retired] => {
            peer.reconnect(foreign.as_bytes(), retired.as_bytes())?;
            "reconnect"
        }
        _ => return Err("arguments"),
    };
    writeln!(std::io::stdout(), "driver_contract_peer {phase} pass").map_err(|_| "stdout")
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(reason) => {
            eprintln!("driver_contract_peer fail reason={reason}");
            ExitCode::FAILURE
        }
    }
}
