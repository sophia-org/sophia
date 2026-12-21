//! Private t112 fixture peer for t364 step 3. One connected 9P stream on
//! standard input, one mode argument. Prints no wire contents.
use std::io::Write;
use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use sophia_9p_client::pipeline::{Pipeline, PipelineError, PipelineLimits, Reply};
use sophia_9p_client::records::Fid;

const RECORD: usize = 24;
const LEASE: u64 = 1;
const REPLY_WAIT: Duration = Duration::from_secs(2);
const TRIAL: Duration = Duration::from_secs(10);
const PAUSE: Duration = Duration::from_millis(5);
const SNAPSHOT: u8 = 1;
const ACTIVATE: u8 = 2;
const COMPLETE: u8 = 3;
const EAGAIN: u32 = 11;
const EACCES: u32 = 13;
const ESTALE: u32 = 116;

struct Record {
    kind: u8,
    checked: u8,
    can_activate: u8,
    revision: u64,
}

struct Peer {
    wire: Pipeline,
    file: Fid,
    end: Instant,
}

fn transport(error: PipelineError) -> &'static str {
    match error {
        PipelineError::Timeout => "timeout",
        _ => "transport",
    }
}

impl Peer {
    fn limit(&self) -> Instant {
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

    fn accepted(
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

    fn refused(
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
    fn read(&mut self) -> Result<Option<Record>, &'static str> {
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

    fn pause(&self) -> Result<(), &'static str> {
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

    /// Recipient side: poll until the snapshot reaches `target`. Revisions
    /// never go back or pass the target. Revision 1 is the disabled opt-in.
    fn snapshot(
        &mut self,
        from: u64,
        target: u64,
        checked: u8,
        actions: u8,
    ) -> Result<(), &'static str> {
        let mut seen = from;
        loop {
            let Some(r) = self.read()? else {
                if seen != 0 {
                    return Err("snapshot_withdrawn");
                }
                self.pause()?;
                continue;
            };
            if r.kind != SNAPSHOT || r.revision < seen.max(1) || r.revision > target {
                return Err("snapshot_revision");
            }
            seen = r.revision;
            let (want_checked, want_actions) = if seen == target {
                (checked, actions)
            } else {
                (0, if seen == 1 { 0 } else { actions })
            };
            if r.checked != want_checked || r.can_activate != want_actions {
                return Err("snapshot_state");
            }
            if seen == target {
                return Ok(());
            }
            self.pause()?;
        }
    }
}

fn publish(p: &mut Peer) -> Result<(), &'static str> {
    p.accepted(SNAPSHOT, (0, 0), 1, "opt_in")?;
    for revision in 2..=64 {
        p.accepted(SNAPSHOT, (0, 1), revision, "publish")?;
    }
    Ok(())
}

fn producer(p: &mut Peer) -> Result<(), &'static str> {
    publish(p)?;
    p.activation(64)?;
    // An ordinary update cancels the uncommitted request.
    p.accepted(SNAPSHOT, (0, 1), 65, "update")?;
    p.refused(COMPLETE, (1, 1), LEASE, 65, ESTALE, "stale_complete")?;
    p.activation(65)?;
    p.accepted(COMPLETE, (1, 1), 66, "complete")
}

fn recipient(p: &mut Peer) -> Result<(), &'static str> {
    p.snapshot(0, 64, 0, 1)?;
    p.refused(ACTIVATE, (0, 0), LEASE + 1, 64, ESTALE, "wrong_lease")?;
    p.refused(ACTIVATE, (0, 0), LEASE, 63, ESTALE, "stale_activate")?;
    p.accepted(ACTIVATE, (0, 0), 64, "activate")?;
    p.snapshot(64, 65, 0, 1)?;
    p.accepted(ACTIVATE, (0, 0), 65, "activate")?;
    p.snapshot(65, 66, 1, 1)
}

fn observe(p: &mut Peer) -> Result<(), &'static str> {
    p.snapshot(0, 64, 0, 0)?;
    p.refused(ACTIVATE, (0, 0), LEASE, 64, EACCES, "observe_activate")
}

fn run() -> Result<(), &'static str> {
    let mut args = std::env::args();
    let (Some(_), Some(mode), None) = (args.next(), args.next(), args.next()) else {
        return Err("arguments");
    };
    type Role = fn(&mut Peer) -> Result<(), &'static str>;
    let (name, role): (&[u8], Role) = match mode.as_str() {
        "publish" => (b"offers-v1", publish),
        "producer" => (b"offers-v1", producer),
        "recipient" => (b"semantics-v1", recipient),
        "observe" => (b"semantics-v1", observe),
        _ => return Err("mode"),
    };
    let end = Instant::now() + TRIAL;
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
    let tag = wire.lopen(file, 2).map_err(transport)?;
    let Reply::Lopen { .. } = wire.wait(tag, limit).map_err(transport)? else {
        return Err("open");
    };
    let mut peer = Peer { wire, file, end };
    role(&mut peer)?;
    let mut out = std::io::stdout();
    writeln!(out, "semantic_peer {mode} pass")
        .and_then(|()| out.flush())
        .map_err(|_| "stdout")?;
    // Hold the stream until the owner revokes. Only a clean EOF passes.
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
            eprintln!("semantic_peer fail reason={reason}");
            ExitCode::FAILURE
        }
    }
}
