//! One 9P file of an agent's private stream.
use sophia_9p_client::pipeline::{Pipeline, PipelineLimits, Reply};
use sophia_9p_client::records::Fid;
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

pub struct File {
    pub wire: Pipeline,
    pub fid: Fid,
    /// Of the whole exchange.
    pub end: Instant,
}

impl File {
    pub fn open(stream: UnixStream, path: &[&[u8]], flags: u32) -> Option<Self> {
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

    pub fn read(&mut self, offset: u64, count: u32) -> Option<Vec<u8>> {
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

    pub fn write(&mut self, bytes: &[u8]) -> Option<()> {
        let tag = self.wire.write(self.fid, 0, bytes).ok()?;
        match self.wire.wait(tag, self.end).ok()? {
            Reply::Write(n) if n as usize == bytes.len() => Some(()),
            _ => None, // A lost or short write never authorizes another attempt.
        }
    }
}
