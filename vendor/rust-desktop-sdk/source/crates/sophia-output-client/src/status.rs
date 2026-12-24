//! Read the optional `status` line (Sophia t257). It has its own fid and
//! stage, so it never delays the topology fetch a publication owes and an
//! untaken result holds nothing on the wire. The session owns transport and
//! ends the connection on any error.
pub use crate::topology::Operation;
use sophia_9p_client::pipeline::Reply;
use sophia_9p_records::{Fid, QidKind};
use sophia_output_protocol::output_files::{OUTPUT_FILE_HEADER_BYTES, OutputFileLimits};

/// The longest line the contract allows, final LF included.
pub const STATUS_BYTES: usize = 160;

/// The server's view of this connection when it opened the file. The journal
/// counts are occupancy then, never the room left.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Status {
    /// An older server: the root has no such name.
    Unsupported,
    Available {
        epoch: u64,
        selected_capabilities: u64,
        journal_records: u32,
        journal_bytes: u32,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    Invalid,
    /// A read is in flight or its result is untaken.
    Busy,
    Remote(u32),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Stage {
    Walk,
    Open,
    Read,
    Clunk,
}

pub struct Fetch {
    epoch: u64,
    selected: u64,
    limits: OutputFileLimits,
    stage: Stage,
    outstanding: bool,
    fid: Fid,
    iounit: u32,
    sent: usize,
    bytes: Vec<u8>,
    value: Option<Status>,
}

fn number(rest: &mut &[u8], prefix: &[u8]) -> Option<u64> {
    *rest = rest.strip_prefix(prefix)?;
    let digits = rest.iter().take_while(|byte| byte.is_ascii_digit()).count();
    let (text, tail) = rest.split_at(digits);
    if text.is_empty() || (text.len() > 1 && text[0] == b'0') {
        return None;
    }
    *rest = tail;
    std::str::from_utf8(text).ok()?.parse().ok()
}

/// The exact line a negotiated connection may be given: its own epoch and
/// selected mask (never `none`) and counts within its journal limits.
pub fn parse(line: &[u8], epoch: u64, selected: u64, limits: OutputFileLimits) -> Option<Status> {
    let mut rest = line;
    let found_epoch = number(&mut rest, b"sophia-output-status version=1 epoch=")?;
    let found_selected = number(&mut rest, b" selected=")?;
    let records = number(&mut rest, b" journal_records=")?;
    let bytes = number(&mut rest, b" journal_bytes=")?;
    if rest != b"\n"
        || found_epoch != epoch
        || found_selected != selected
        || records > u64::from(limits.journal_records)
        || bytes > u64::from(limits.journal_bytes)
        || (records == 0) != (bytes == 0)
        || bytes < records * OUTPUT_FILE_HEADER_BYTES as u64
    {
        return None;
    }
    Some(Status::Available {
        epoch,
        selected_capabilities: selected,
        journal_records: records as u32,
        journal_bytes: bytes as u32,
    })
}

impl Fetch {
    pub fn new(epoch: u64, selected: u64, limits: OutputFileLimits) -> Self {
        Self {
            epoch,
            selected,
            limits,
            stage: Stage::Walk,
            outstanding: false,
            fid: Fid::NOFID,
            iounit: 0,
            sent: 0,
            bytes: vec![],
            value: None,
        }
    }
    pub fn operation(&self, msize: u32) -> Result<Option<Operation>, Error> {
        if self.outstanding {
            return Ok(None);
        }
        Ok(Some(match self.stage {
            Stage::Walk => Operation::Walk,
            Stage::Open => Operation::Open(self.fid),
            Stage::Read => {
                // One more read at the ceiling finds the end; it is never
                // appended. Every read stays within the open's iounit.
                let mut count = (STATUS_BYTES - self.bytes.len()).max(1).min(
                    msize
                        .checked_sub(11)
                        .filter(|n| *n != 0)
                        .ok_or(Error::Invalid)? as usize,
                ) as u32;
                if self.iounit != 0 {
                    count = count.min(self.iounit);
                }
                Operation::Read {
                    fid: self.fid,
                    offset: self.bytes.len() as u64,
                    count,
                }
            }
            Stage::Clunk => Operation::Clunk(self.fid),
        }))
    }
    /// Call after the pipeline accepts the request; only Walk supplies a fid.
    pub fn issued(&mut self, msize: u32, fid: Fid) -> Result<(), Error> {
        let op = self.operation(msize)?.ok_or(Error::Busy)?;
        if matches!(op, Operation::Walk) != (fid != Fid::NOFID) {
            return Err(Error::Invalid);
        }
        self.sent = if let Operation::Read { count, .. } = op {
            count as usize
        } else {
            0
        };
        if matches!(op, Operation::Walk) {
            self.fid = fid;
        }
        self.outstanding = true;
        Ok(())
    }
    /// `Some` once the read is over. A malformed or contradictory line is an
    /// error here, at dispatch, whether or not anyone takes the result.
    pub fn reply(&mut self, reply: Reply) -> Result<Option<Status>, Error> {
        if !self.outstanding {
            return Err(Error::Invalid);
        }
        self.outstanding = false;
        match (self.stage, reply) {
            // Only a walk that finds no such name is an older server.
            (Stage::Walk, Reply::Error(errno)) if errno.0 == 2 => {
                return Ok(Some(Status::Unsupported));
            }
            (_, Reply::Error(errno)) => return Err(Error::Remote(errno.0)),
            (Stage::Walk, Reply::Walk(qids))
                if qids.len() == 1 && qids[0].kind == QidKind::File =>
            {
                self.stage = Stage::Open
            }
            (Stage::Open, Reply::Lopen { qid, iounit }) if qid.kind == QidKind::File => {
                self.iounit = iounit;
                self.stage = Stage::Read;
            }
            (Stage::Read, Reply::Read(data)) => {
                if data.len() > self.sent || data.len() > STATUS_BYTES - self.bytes.len() {
                    return Err(Error::Invalid);
                }
                if data.is_empty() {
                    self.value = Some(
                        parse(&self.bytes, self.epoch, self.selected, self.limits)
                            .ok_or(Error::Invalid)?,
                    );
                    self.stage = Stage::Clunk;
                } else {
                    self.bytes.extend_from_slice(&data);
                }
            }
            (Stage::Clunk, Reply::Clunk) => return Ok(self.value.take()),
            _ => return Err(Error::Invalid),
        }
        Ok(None)
    }
}
