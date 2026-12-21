//! The offers-v1 producer of the private t112 fixture, shared by the
//! standalone peer and the installed native witness. Prints nothing.
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

use sophia_9p_client::pipeline::{Pipeline, PipelineError, PipelineLimits, Reply};
use sophia_9p_client::records::Fid;

const RECORD: usize = 24;
pub const LEASE: u64 = 1;
const REPLY_WAIT: Duration = Duration::from_secs(2);
const PAUSE: Duration = Duration::from_millis(5);
pub const SNAPSHOT: u8 = 1;
pub const ACTIVATE: u8 = 2;
const COMPLETE: u8 = 3;
const EAGAIN: u32 = 11;
pub const ESTALE: u32 = 116;

pub struct Record {
    pub kind: u8,
    pub checked: u8,
    pub can_activate: u8,
    pub revision: u64,
}

pub struct Peer {
    pub(super) wire: Pipeline,
    pub(super) file: Fid,
    end: Instant,
}

fn transport(error: PipelineError) -> &'static str {
    match error {
        PipelineError::Timeout => "timeout",
        _ => "transport",
    }
}

impl Peer {
    /// Version, attach, walk and open the one file on a connected stream.
    pub fn over(stream: UnixStream, name: &[u8], end: Instant) -> Result<Peer, &'static str> {
        let limits = PipelineLimits {
            msize: 8192,
            max_outstanding: 2,
            max_fids: 2,
            max_buffered_output: 8192,
            max_buffered_input: 8192,
        };
        let mut wire = Pipeline::over(stream, limits, REPLY_WAIT).map_err(transport)?;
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
        let flags = match name {
            b"send-v1" => 1,
            b"receive-v1" => 0,
            b"offers-v1" | b"semantics-v1" => 2,
            _ => return Err("file"),
        };
        let tag = wire.lopen(file, flags).map_err(transport)?;
        let Reply::Lopen { .. } = wire.wait(tag, limit).map_err(transport)? else {
            return Err("open");
        };
        Ok(Peer { wire, file, end })
    }

    /// Hold the stream until the owner revokes. Only a clean EOF passes.
    pub fn closed(&mut self) -> Result<(), &'static str> {
        loop {
            let left = self.end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err("no_eof");
            }
            self.wire.wait_for_io(left).map_err(transport)?;
            match self.wire.poll() {
                Ok(()) => {}
                Err(PipelineError::Io(std::io::ErrorKind::UnexpectedEof)) => return Ok(()),
                Err(_) => return Err("close"),
            }
            if self.wire.take_reply().is_some() {
                return Err("unexpected_reply");
            }
        }
    }

    pub(super) fn limit(&self) -> Instant {
        (Instant::now() + REPLY_WAIT).min(self.end)
    }

    /// Zero for a full Rwrite, otherwise the server's error number.
    fn write(
        &mut self,
        kind: u8,
        state: (u8, u8),
        lease: u64,
        revision: u64,
    ) -> Result<u32, &'static str> {
        let mut record = [0u8; RECORD];
        record[0] = kind;
        record[1] = state.0;
        record[2] = state.1;
        record[8..16].copy_from_slice(&lease.to_le_bytes());
        record[16..].copy_from_slice(&revision.to_le_bytes());
        let tag = self.wire.write(self.file, 0, &record).map_err(transport)?;
        match self.wire.wait(tag, self.limit()).map_err(transport)? {
            Reply::Write(24) => Ok(0),
            Reply::Error(errno) if errno.0 != 0 => Ok(errno.0),
            _ => Err("write_reply"),
        }
    }

    pub fn accepted(
        &mut self,
        kind: u8,
        state: (u8, u8),
        revision: u64,
        why: &'static str,
    ) -> Result<(), &'static str> {
        match self.write(kind, state, LEASE, revision)? {
            0 => Ok(()),
            _ => Err(why),
        }
    }

    pub fn refused(
        &mut self,
        kind: u8,
        state: (u8, u8),
        lease: u64,
        revision: u64,
        errno: u32,
        why: &'static str,
    ) -> Result<(), &'static str> {
        if self.write(kind, state, lease, revision)? == errno {
            Ok(())
        } else {
            Err(why)
        }
    }

    /// One whole record, or None while the server answers EAGAIN.
    pub fn read(&mut self) -> Result<Option<Record>, &'static str> {
        let tag = self
            .wire
            .read(self.file, 0, RECORD as u32)
            .map_err(transport)?;
        let data = match self.wire.wait(tag, self.limit()).map_err(transport)? {
            Reply::Read(data) => data,
            Reply::Error(errno) if errno.0 == EAGAIN => return Ok(None),
            _ => return Err("read_reply"),
        };
        let record: [u8; RECORD] = data.try_into().map_err(|_| "length")?;
        let mut word = [0u8; 8];
        word.copy_from_slice(&record[8..16]);
        if record[3..8] != [0; 5] || record[1] > 1 || record[2] > 1 {
            return Err("malformed");
        }
        if u64::from_le_bytes(word) != LEASE {
            return Err("lease");
        }
        word.copy_from_slice(&record[16..]);
        Ok(Some(Record {
            kind: record[0],
            checked: record[1],
            can_activate: record[2],
            revision: u64::from_le_bytes(word),
        }))
    }

    pub fn pause(&self) -> Result<(), &'static str> {
        if Instant::now() + PAUSE >= self.end {
            return Err("timeout");
        }
        std::thread::sleep(PAUSE);
        Ok(())
    }

    /// Producer side: the pending request for exactly this revision.
    fn activation(&mut self, revision: u64) -> Result<(), &'static str> {
        loop {
            match self.read()? {
                None => self.pause()?,
                Some(r)
                    if r.kind == ACTIVATE
                        && r.checked == 0
                        && r.can_activate == 0
                        && r.revision == revision =>
                {
                    return Ok(());
                }
                Some(_) => return Err("activation"),
            }
        }
    }
}

pub fn publish(p: &mut Peer) -> Result<(), &'static str> {
    p.accepted(SNAPSHOT, (0, 0), 1, "opt_in")?;
    for revision in 2..=64 {
        p.accepted(SNAPSHOT, (0, 1), revision, "publish")?;
    }
    Ok(())
}

pub fn producer(p: &mut Peer) -> Result<(), &'static str> {
    publish(p)?;
    p.activation(64)?;
    // An ordinary update cancels the uncommitted request.
    p.accepted(SNAPSHOT, (0, 1), 65, "update")?;
    p.refused(COMPLETE, (1, 1), LEASE, 65, ESTALE, "stale_complete")?;
    p.activation(65)?;
    p.accepted(COMPLETE, (1, 1), 66, "complete")
}
