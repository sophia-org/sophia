//! A nonblocking, pipelined, write-capable 9P2000.L client over a Unix
//! stream socket, for Sophia's own role clients (the shell client's file
//! wire first; the admin CLI later).
//!
//! WHAT IT DOES. Blocking version negotiation within a deadline (the same
//! acceptance rules as [`crate::client::Client::over`]), then a stream
//! switched to nonblocking for the rest of its life. Requests are queued
//! without ever blocking -- attach, walk, lopen, read, write, clunk and
//! flush -- each returning the [`Tag`] it was sent under; [`Pipeline::poll`]
//! makes bounded nonblocking progress writing queued bytes and reading
//! replies, and [`Pipeline::take_reply`] drains completed replies in arrival
//! order. Every reply is checked against the request it answers: its tag
//! must be outstanding, its type must match (or be `Rlerror`), and its shape
//! exact. [`Pipeline::wait`] is a blocking convenience, via `poll(2)` on the
//! socket, for handshake-style call sequences that want one tag's answer
//! without hand-rolling a loop. It shares its request encoders and reply
//! decoders with [`crate::client::Client`] through the private
//! `crate::client_codec` module; it shares only the protocol's value records
//! with the server core, exactly as `Client` does.
//!
//! A tag or a fid is reserved from the moment its request is queued until
//! every trace of it is gone. A tag is reused only once its slot has both
//! matched a reply (or been dropped by a settling `Rflush`) *and* that
//! reply, if any, has been taken by [`Pipeline::take_reply`]/[`Pipeline::wait`]
//! -- never earlier, so a stale, undrained reply can never be handed back
//! for a request that reused its number. A fid an attach or walk would
//! create is reserved the same way, released if the walk turns out partial
//! or either request errors. Flushing follows flush(5)
//! <https://9p.io/magic/man2html/5/flush>: a flushed tag's own reply, if it
//! beats the `Rflush`, is still delivered normally; either way the tag is
//! not reused before that `Rflush`, and `Rlerror` answering a `Tflush` is a
//! protocol violation (flush can never fail). A clunk frees its fid the
//! moment it is queued (clunk(5) <https://9p.io/magic/man2html/5/clunk>: a
//! clunk always releases the fid), so flushing an unanswered clunk would
//! leave this pipeline and the server unable to agree on whether the fid
//! still exists; [`Pipeline::flush`] refuses to try. A flush is otherwise
//! never starved: every non-flush request reserves one flush's worth of tag
//! space, output bytes and reply-byte budget for it, so a flush can always
//! be queued even at the ordinary budget's limit (see
//! `PipelineLimits::validate`).
//!
//! WHAT IT DOES NOT. It never resynchronises a stream it cannot trust: a
//! reply with an unmatched tag, a type that does not fit the request it
//! answers, a malformed body, an I/O error, or a `Tflush` answered with
//! anything but `Rflush`, poisons the pipeline, which shuts its socket and
//! refuses every later call. `Rlerror` is not such a failure: it is
//! delivered as [`Reply::Error`] like any other reply, and the pipeline
//! stays usable. It performs no admission or interpretation of its own on
//! fid or tag values; callers reuse [`crate::records::Fid`] and
//! [`crate::records::Tag`] however their own bookkeeping wants, subject only
//! to the bounds in [`PipelineLimits`].

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::io::{self, Read, Write};
use std::os::fd::{AsFd, BorrowedFd};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::{Duration, Instant};

use rustix::event::{PollFd, PollFlags, Timespec, poll};

use crate::client_codec::{self, HEADER};
use crate::records::{Errno, Fid, Qid, Tag};
mod version;
pub use version::VersionHandshake;

/// Nonblocking progress reads and writes at most this many bytes...
const IO_BYTE_BUDGET: usize = 256 * 1024;
/// ...in at most this many syscalls, per direction, per [`Pipeline::poll`]
/// call. The same bound the shell client's file wire uses.
const IO_SYSCALL_BUDGET: usize = 64;
/// One `read(2)`'s buffer.
const READ_CHUNK: usize = 4096;
/// `size[4] type[1] tag[2] oldtag[2]`: the whole `Tflush` frame.
const FLUSH_FRAME_SIZE: usize = HEADER + 2;
/// `fid[4] offset[8] count[4]`, plus the frame header: every `Twrite`'s
/// overhead before its data.
const WRITE_OVERHEAD: usize = HEADER + 4 + 8 + 4;
/// A floor charged against every completed reply, payload or not: roughly
/// the `Tag`, enum discriminant and `Vec` header it costs to hold one, so a
/// flood of zero-payload replies (`Rclunk`, `Rflush`, `Rlerror`, an empty
/// `Rread`) still counts toward `max_buffered_input`.
const REPLY_BASE_COST: usize = 16;
/// One `Rwalk` qid on the wire.
const QID_SIZE: usize = 13;

/// Bounds a pipeline holds itself to.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PipelineLimits {
    /// Offered at version; the server may answer smaller.
    pub msize: u32,
    /// Ordinary (non-flush) tags in flight or completed-but-undrained at
    /// once. Every one of them also reserves room for one flush of its own,
    /// so a flush can never be starved; see the module doc.
    pub max_outstanding: u16,
    /// Fids reserved at once. An attach or walk reserves its new fid the
    /// moment the request is queued, before any reply arrives, and frees it
    /// again if the reply turns out to be a partial walk or an error.
    pub max_fids: u32,
    /// Request bytes queued but not yet written to the socket, plus a
    /// flush's own small reserved allowance (see the module doc).
    pub max_buffered_output: usize,
    /// The worst-case footprint of every outstanding reply, reserved the
    /// moment its request is queued and trued up once the reply arrives, is
    /// bounded by this (plus a flush's own small reserved allowance). Past
    /// it, [`Pipeline::poll`] stops reading further replies off the socket
    /// until [`Pipeline::take_reply`] drains some; nothing is lost.
    pub max_buffered_input: usize,
}

impl PipelineLimits {
    pub const MIN_MSIZE: u32 = client_codec::MIN_MSIZE;
    pub const MAX_MSIZE: u32 = client_codec::MAX_MSIZE;
    /// One less than the tag space: `NOTAG` can never be a real tag.
    pub const MAX_OUTSTANDING: u16 = u16::MAX - 1;

    fn validate(&self) -> Result<(), PipelineError> {
        if !(Self::MIN_MSIZE..=Self::MAX_MSIZE).contains(&self.msize) {
            return Err(PipelineError::Limit("msize outside 4096..=16 MiB"));
        }
        if self.max_outstanding == 0 {
            return Err(PipelineError::Limit("no outstanding requests"));
        }
        // Every outstanding request reserves a flush of its own on top of
        // the ordinary budget (see the module doc), so twice as many tags
        // must fit the tag space.
        if u32::from(self.max_outstanding) * 2 > u32::from(Self::MAX_OUTSTANDING) {
            return Err(PipelineError::Limit(
                "max_outstanding too large: 2x must fit the tag space",
            ));
        }
        if self.max_fids == 0 {
            return Err(PipelineError::Limit("no fids"));
        }
        if (self.max_buffered_output as u64) < u64::from(self.msize) {
            return Err(PipelineError::Limit(
                "max_buffered_output smaller than msize",
            ));
        }
        if (self.max_buffered_input as u64) < u64::from(self.msize) {
            return Err(PipelineError::Limit(
                "max_buffered_input smaller than msize",
            ));
        }
        Ok(())
    }
}

impl Default for PipelineLimits {
    fn default() -> Self {
        Self {
            msize: 65536,
            max_outstanding: 128,
            max_fids: 128,
            max_buffered_output: 4 * 65536,
            max_buffered_input: 4 * 65536,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PipelineError {
    /// The socket failed; the pipeline is poisoned.
    Io(io::ErrorKind),
    /// The server broke the protocol; the pipeline is poisoned.
    Protocol(&'static str),
    /// The server refused the version handshake with `Rlerror`, carrying its
    /// wire errno exactly (after the handshake, `Rlerror` is delivered as
    /// [`Reply::Error`] instead).
    Remote(Errno),
    /// An earlier failure poisoned the pipeline.
    Poisoned,
    /// A local bound or rule refused the call before anything was queued.
    Limit(&'static str),
    /// A [`Pipeline::wait`] deadline passed before its tag completed. The
    /// pipeline is still usable.
    Timeout,
}

impl std::fmt::Display for PipelineError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(kind) => write!(formatter, "9P socket: {kind}"),
            Self::Protocol(what) => write!(formatter, "9P protocol violation: {what}"),
            Self::Remote(errno) => write!(formatter, "9P server error {}", errno.0),
            Self::Poisoned => formatter.write_str("9P pipeline poisoned by an earlier failure"),
            Self::Limit(what) => write!(formatter, "9P pipeline limit: {what}"),
            Self::Timeout => formatter.write_str("9P wait deadline passed"),
        }
    }
}

impl std::error::Error for PipelineError {}

/// A snapshot of external event-loop interests, not observed readiness.
/// The generic descriptor borrow permits readiness monitoring only, including
/// hangup and error wakes. A role client may expressly document additional
/// metadata queries on its own borrow. The SDK remains the sole reader and
/// writer. Never duplicate, close or transfer the descriptor or change its flags.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct IoInterest {
    /// Monitor read readiness.
    pub readable: bool,
    /// Monitor write readiness only while outgoing bytes remain queued.
    pub writable: bool,
    /// Service or drain local work before sleeping, even on a quiet socket.
    pub immediate: bool,
}

/// Remaining transport work for one external-loop dispatch. Reuse the same
/// value across internal rounds so a round cannot replenish its caller's budget.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct IoBudget {
    read_bytes: usize,
    write_bytes: usize,
    read_calls: usize,
    write_calls: usize,
}

impl IoBudget {
    /// At most `bytes` and 32 syscall attempts per direction. Zero bytes
    /// allows buffered reply decoding but no socket reads or writes.
    pub fn new(bytes: usize) -> Self {
        Self {
            read_bytes: bytes,
            write_bytes: bytes,
            read_calls: 32,
            write_calls: 32,
        }
    }

    /// Either direction has spent its byte or syscall allowance.
    pub fn exhausted(&self) -> bool {
        self.read_bytes == 0
            || self.write_bytes == 0
            || self.read_calls == 0
            || self.write_calls == 0
    }
}

/// One completed reply. `Error` is the server's `Rlerror`: a normal outcome,
/// not a pipeline failure.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Reply {
    Auth(Qid),
    Attach(Qid),
    Walk(Vec<Qid>),
    Lopen { qid: Qid, iounit: u32 },
    Read(Vec<u8>),
    Write(u32),
    Clunk,
    Flush,
    Error(Errno),
}

/// What a still-unanswered tag is waiting for, and enough of its request
/// (the fid it reserved, the names it walked, the count it read or sent) to
/// validate the reply's shape, settle fid bookkeeping, and true up the
/// worst-case byte reservation [`reply_bound`] made for it at admission.
/// `Settled` is not a request: `old`'s own answer already arrived and was
/// delivered through the ordinary path, its fid and byte bookkeeping already
/// settled there; the tag stays reserved -- unusable by
/// [`Pipeline::candidate_tag`] -- until the `Rflush` that settles it frees it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Outstanding {
    Auth(u32),
    Attach(u32),
    Walk(u32, u16),
    Lopen,
    Read(u32),
    Write(u32),
    Clunk,
    Flush(u16),
    Settled,
}

/// The worst-case footprint of `outstanding`'s eventual reply, reserved
/// against `max_buffered_input` the instant the request is admitted (see
/// [`Pipeline::submit`]) and released once the real reply is known, so
/// admission alone can never oversubscribe the budget.
fn reply_bound(outstanding: &Outstanding) -> usize {
    REPLY_BASE_COST
        + match outstanding {
            Outstanding::Read(count) => *count as usize,
            Outstanding::Walk(_, names) => usize::from(*names) * QID_SIZE,
            Outstanding::Auth(_)
            | Outstanding::Attach(_)
            | Outstanding::Lopen
            | Outstanding::Write(_)
            | Outstanding::Clunk
            | Outstanding::Flush(_)
            | Outstanding::Settled => 0,
        }
}

/// The actual footprint a completed `reply` charges against
/// `max_buffered_input` while it sits, undrained, in `completed`.
fn reply_footprint(reply: &Reply) -> usize {
    REPLY_BASE_COST
        + match reply {
            Reply::Read(data) => data.len(),
            Reply::Walk(qids) => qids.len() * QID_SIZE,
            Reply::Auth(_)
            | Reply::Attach(_)
            | Reply::Lopen { .. }
            | Reply::Write(_)
            | Reply::Clunk
            | Reply::Flush
            | Reply::Error(_) => 0,
        }
}

#[cfg(all(
    target_os = "linux",
    target_pointer_width = "64",
    target_has_atomic = "64"
))]
mod control;

pub struct Pipeline {
    #[cfg(all(
        target_os = "linux",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    upgrade: Option<control::Upgrade>,
    #[cfg(all(
        target_os = "linux",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    discovery: control::Discovery,
    #[cfg(all(
        target_os = "linux",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    control_prefix: Option<usize>,
    #[cfg(all(
        target_os = "linux",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    ring: Option<sophia_ring_transport::RingStream>,
    stream: UnixStream,
    limits: PipelineLimits,
    msize: u32,
    next_tag: u16,
    next_fid: u32,
    fids: BTreeSet<u32>,
    in_flight: BTreeMap<u16, Outstanding>,
    /// Old tags a `Tflush` has been sent for and not yet settled.
    flushed: BTreeSet<u16>,
    completed: VecDeque<(Tag, Reply)>,
    /// Tags with an undrained reply sitting in `completed`; disjoint from
    /// `in_flight` except a `Settled` tag, present in both until its
    /// `Rflush` and its drain have each happened.
    completed_tags: BTreeSet<u16>,
    /// `|in_flight.keys() ∪ completed_tags|`: every tag currently
    /// unavailable to [`Self::candidate_tag`], kept as a running count so
    /// admission never has to recompute the union.
    reserved_tags: usize,
    /// The worst-case footprint reserved for every outstanding reply, trued
    /// up to its real footprint once matched, released once drained.
    reserved_reply_bytes: usize,
    out_buf: Vec<u8>,
    /// Ordinary sends advance this cursor; appending compacts only when needed.
    out_start: usize,
    /// Set while `out_buf` may hold a secret write's bytes; see
    /// [`Pipeline::write_secret`].
    scrub_output: bool,
    in_buf: Vec<u8>,
    poisoned: bool,
}

impl Pipeline {
    /// Connects, then negotiates the version as [`Self::over`] does, both
    /// within `handshake_deadline`.
    pub fn connect(
        path: &Path,
        limits: PipelineLimits,
        handshake_deadline: Duration,
    ) -> Result<Self, PipelineError> {
        limits.validate()?;
        let deadline = deadline_after(handshake_deadline)?;
        let stream = client_codec::connect_by(path, deadline).map_err(connect_error)?;
        Self::over(stream, limits, handshake_deadline)
    }

    /// Negotiates the version over an already connected stream, blocking
    /// within `handshake_deadline`, then switches it to nonblocking for
    /// every later call.
    pub fn over(
        mut stream: UnixStream,
        limits: PipelineLimits,
        handshake_deadline: Duration,
    ) -> Result<Self, PipelineError> {
        limits.validate()?;
        stream.set_nonblocking(false).map_err(io_err)?;
        let deadline = deadline_after(handshake_deadline)?;
        let msize = negotiate(&mut stream, limits.msize, deadline)?;
        #[cfg(target_os = "macos")]
        crate::darwin_timeout::clear(&stream).map_err(io_err)?;
        #[cfg(not(target_os = "macos"))]
        stream.set_read_timeout(None).map_err(io_err)?;
        #[cfg(not(target_os = "macos"))]
        stream.set_write_timeout(None).map_err(io_err)?;
        stream.set_nonblocking(true).map_err(io_err)?;
        Ok(Self::negotiated(stream, limits, msize))
    }

    fn negotiated(stream: UnixStream, limits: PipelineLimits, msize: u32) -> Self {
        Self {
            #[cfg(all(
                target_os = "linux",
                target_pointer_width = "64",
                target_has_atomic = "64"
            ))]
            ring: None,
            #[cfg(all(
                target_os = "linux",
                target_pointer_width = "64",
                target_has_atomic = "64"
            ))]
            upgrade: None,
            #[cfg(all(
                target_os = "linux",
                target_pointer_width = "64",
                target_has_atomic = "64"
            ))]
            discovery: control::Discovery::New,
            #[cfg(all(
                target_os = "linux",
                target_pointer_width = "64",
                target_has_atomic = "64"
            ))]
            control_prefix: None,
            stream,
            limits,
            msize,
            next_tag: 0,
            next_fid: 0,
            fids: BTreeSet::new(),
            in_flight: BTreeMap::new(),
            flushed: BTreeSet::new(),
            completed: VecDeque::new(),
            completed_tags: BTreeSet::new(),
            reserved_tags: 0,
            reserved_reply_bytes: 0,
            out_buf: Vec::new(),
            out_start: 0,
            scrub_output: false,
            in_buf: Vec::new(),
            poisoned: false,
        }
    }

    /// Configured bounds, before role-specific minimum checks.
    pub const fn limits(&self) -> PipelineLimits {
        self.limits
    }
    /// No pending requests, replies, buffered output or partial input.
    pub fn is_quiescent(&self) -> bool {
        !self.poisoned
            && self.reserved_tags == 0
            && self.in_buf.is_empty()
            && self.output_pending() == 0
    }
    pub fn owns_fid(&self, fid: Fid) -> bool {
        self.fids.contains(&fid.0)
    }

    pub const fn msize(&self) -> u32 {
        self.msize
    }

    pub const fn is_poisoned(&self) -> bool {
        self.poisoned
    }

    /// Tags currently unavailable for reuse: queued, sent, or matched to a
    /// reply [`Pipeline::take_reply`]/[`Pipeline::wait`] has not drained yet.
    pub fn outstanding(&self) -> usize {
        self.reserved_tags
    }

    /// Fids currently reserved (attached or walked to, not yet clunked or
    /// freed by a partial walk or an error).
    pub fn fid_count(&self) -> usize {
        self.fids.len()
    }

    /// Queues an unauthenticated attach. Protected exports may refuse it.
    pub fn attach(&mut self, uname: &[u8], aname: &[u8]) -> Result<(Tag, Fid), PipelineError> {
        self.attach_with_afid(Fid::NOFID, uname, aname)
    }

    /// Queues Tauth and reserves its fid until refusal, flush or clunk.
    /// Rauth identifies a conversation, not successful authentication.
    pub fn auth(&mut self, uname: &[u8], aname: &[u8]) -> Result<(Tag, Fid), PipelineError> {
        let fid = self.candidate_fid();
        let outstanding = Outstanding::Auth(fid);
        let bound = reply_bound(&outstanding);
        self.check_capacity(true, bound, false)?;
        let tag = self.candidate_tag();
        let body = client_codec::auth_body(fid, uname, aname).map_err(PipelineError::Limit)?;
        self.submit(
            client_codec::TAUTH,
            tag,
            (&body, &[]),
            outstanding,
            bound,
            0,
        )?;
        self.fids.insert(fid);
        self.commit_fid(fid);
        self.commit_tag(tag);
        Ok((Tag(tag), Fid(fid)))
    }

    /// The caller completes the export's conversation first. Names remain
    /// claims; the server verifies the afid and selects the admitted view.
    pub fn attach_with_afid(
        &mut self,
        afid: Fid,
        uname: &[u8],
        aname: &[u8],
    ) -> Result<(Tag, Fid), PipelineError> {
        let fid = self.candidate_fid();
        let outstanding = Outstanding::Attach(fid);
        let bound = reply_bound(&outstanding);
        self.check_capacity(true, bound, false)?;
        let tag = self.candidate_tag();
        let body =
            client_codec::attach_body(fid, afid.0, uname, aname).map_err(PipelineError::Limit)?;
        self.submit(
            client_codec::TATTACH,
            tag,
            (&body, &[]),
            outstanding,
            bound,
            0,
        )?;
        self.fids.insert(fid);
        self.commit_fid(fid);
        self.commit_tag(tag);
        Ok((Tag(tag), Fid(fid)))
    }

    /// Queues a walk from `from` to a newly allocated fid. At most sixteen
    /// names. The reply's qid count decides the new fid's fate: see the
    /// module doc and [`Reply::Walk`].
    pub fn walk(&mut self, from: Fid, names: &[&[u8]]) -> Result<(Tag, Fid), PipelineError> {
        if names.len() > client_codec::MAX_WALK {
            return Err(PipelineError::Limit("more than sixteen names"));
        }
        let newfid = self.candidate_fid();
        let outstanding = Outstanding::Walk(newfid, names.len() as u16);
        let bound = reply_bound(&outstanding);
        self.check_capacity(true, bound, false)?;
        let tag = self.candidate_tag();
        let body = client_codec::walk_body(from.0, newfid, names).map_err(PipelineError::Limit)?;
        self.submit(
            client_codec::TWALK,
            tag,
            (&body, &[]),
            outstanding,
            bound,
            0,
        )?;
        self.fids.insert(newfid);
        self.commit_fid(newfid);
        self.commit_tag(tag);
        Ok((Tag(tag), Fid(newfid)))
    }

    /// Queues an open of `fid`.
    pub fn lopen(&mut self, fid: Fid, flags: u32) -> Result<Tag, PipelineError> {
        let outstanding = Outstanding::Lopen;
        let bound = reply_bound(&outstanding);
        self.check_capacity(false, bound, false)?;
        let tag = self.candidate_tag();
        let body = client_codec::lopen_body(fid.0, flags);
        self.submit(
            client_codec::TLOPEN,
            tag,
            (&body, &[]),
            outstanding,
            bound,
            0,
        )?;
        self.commit_tag(tag);
        Ok(Tag(tag))
    }

    /// Queues a read, clamped to what one reply can carry (`msize -
    /// READ_OVERHEAD`), like [`crate::client::Client::read`]'s own clamp.
    pub fn read(&mut self, fid: Fid, offset: u64, count: u32) -> Result<Tag, PipelineError> {
        let count = count.min(self.msize - client_codec::READ_OVERHEAD);
        let outstanding = Outstanding::Read(count);
        let bound = reply_bound(&outstanding);
        self.check_capacity(false, bound, false)?;
        let tag = self.candidate_tag();
        let body = client_codec::io_body(fid.0, offset, count);
        self.submit(
            client_codec::TREAD,
            tag,
            (&body, &[]),
            outstanding,
            bound,
            0,
        )?;
        self.commit_tag(tag);
        Ok(Tag(tag))
    }

    /// Queues a write. Preflighted against `msize` and the output budget
    /// before `data` is ever copied into a request body, so an oversized
    /// `data` is refused cheaply.
    pub fn write(&mut self, fid: Fid, offset: u64, data: &[u8]) -> Result<Tag, PipelineError> {
        self.queue_write(fid, offset, data, false)
    }

    /// Queues a write whose bytes are secret, such as a password. The
    /// pipeline copies it directly into its output buffer and zeroes the
    /// output buffer's spare capacity after each send until the
    /// buffer has emptied, and the whole buffer on terminal failure or drop.
    /// Before the secret enters, the output buffer is given the whole
    /// capacity its bound allows, so no later request can reallocate it and
    /// leave a copy in freed memory. The caller zeroes its own `data`.
    pub fn write_secret(
        &mut self,
        fid: Fid,
        offset: u64,
        data: &[u8],
    ) -> Result<Tag, PipelineError> {
        self.queue_write(fid, offset, data, true)
    }

    /// Whether the output buffer may still hold a secret write's bytes.
    pub const fn scrubbing_output(&self) -> bool {
        self.scrub_output
    }

    /// The output buffer's allocated capacity, in bytes.
    pub fn output_capacity(&self) -> usize {
        self.out_buf.capacity()
    }

    /// The most the output buffer can ever hold: its bound plus the
    /// headroom reserved for flushes.
    fn output_bound(&self) -> usize {
        self.limits.max_buffered_output
            + usize::from(self.limits.max_outstanding) * FLUSH_FRAME_SIZE
    }

    fn queue_write(
        &mut self,
        fid: Fid,
        offset: u64,
        data: &[u8],
        secret: bool,
    ) -> Result<Tag, PipelineError> {
        let frame_len = WRITE_OVERHEAD
            .checked_add(data.len())
            .filter(|len| *len <= self.msize as usize)
            .ok_or(PipelineError::Limit("request larger than msize"))?;
        if self.output_pending() + frame_len > self.limits.max_buffered_output {
            return Err(PipelineError::Limit("output buffer full"));
        }
        let sent = u32::try_from(data.len())
            .map_err(|_| PipelineError::Limit("request larger than msize"))?;
        let outstanding = Outstanding::Write(sent);
        let bound = reply_bound(&outstanding);
        self.check_capacity(false, bound, false)?;
        let tag = self.candidate_tag();
        if secret {
            self.compact_output();
            // Every later frame fits this allocation, since submit refuses
            // anything past the bound; reserving now moves only bytes that
            // are not secret, or none when a secret is already queued.
            let bound = self.output_bound();
            self.out_buf
                .reserve_exact(bound.saturating_sub(self.out_buf.len()));
        }
        let header = client_codec::io_body(fid.0, offset, sent);
        if secret {
            self.scrub_output = true;
        }
        self.submit(
            client_codec::TWRITE,
            tag,
            (&header, data),
            outstanding,
            bound,
            0,
        )?;
        self.commit_tag(tag);
        Ok(Tag(tag))
    }

    /// Queues a clunk, freeing the fid the moment it is queued (clunk(5)),
    /// not when the reply arrives, matching
    /// [`crate::client::Client::clunk`]'s own choice.
    pub fn clunk(&mut self, fid: Fid) -> Result<Tag, PipelineError> {
        let outstanding = Outstanding::Clunk;
        let bound = reply_bound(&outstanding);
        self.check_capacity(false, bound, false)?;
        let tag = self.candidate_tag();
        let body = client_codec::clunk_body(fid.0);
        self.submit(
            client_codec::TCLUNK,
            tag,
            (&body, &[]),
            outstanding,
            bound,
            0,
        )?;
        self.fids.remove(&fid.0);
        self.commit_tag(tag);
        Ok(Tag(tag))
    }

    /// Queues a flush of `old`, which must currently be outstanding: sent,
    /// not itself a flush or a clunk (see the module doc), not settled, and
    /// not already being flushed. Always has room to be queued.
    pub fn flush(&mut self, old: Tag) -> Result<Tag, PipelineError> {
        match self.in_flight.get(&old.0) {
            None | Some(Outstanding::Flush(_)) | Some(Outstanding::Settled) => {
                return Err(PipelineError::Limit("tag not outstanding"));
            }
            Some(Outstanding::Clunk) => {
                return Err(PipelineError::Limit("cannot flush a clunk"));
            }
            Some(_) => {}
        }
        if self.flushed.contains(&old.0) {
            return Err(PipelineError::Limit("tag already being flushed"));
        }
        let outstanding = Outstanding::Flush(old.0);
        let bound = reply_bound(&outstanding);
        self.check_capacity(false, bound, true)?;
        let tag = self.candidate_tag();
        let body = client_codec::flush_body(old.0);
        let headroom = usize::from(self.limits.max_outstanding) * FLUSH_FRAME_SIZE;
        self.submit(
            client_codec::TFLUSH,
            tag,
            (&body, &[]),
            outstanding,
            bound,
            headroom,
        )?;
        self.flushed.insert(old.0);
        self.commit_tag(tag);
        Ok(Tag(tag))
    }

    /// Bounded nonblocking progress: writes queued request bytes and reads
    /// replies, at most `IO_BYTE_BUDGET` bytes in at most
    /// `IO_SYSCALL_BUDGET` syscalls per direction.
    pub fn poll(&mut self) -> Result<(), PipelineError> {
        let mut budget = IoBudget {
            read_bytes: IO_BYTE_BUDGET,
            write_bytes: IO_BYTE_BUDGET,
            read_calls: IO_SYSCALL_BUDGET,
            write_calls: IO_SYSCALL_BUDGET,
        };
        self.poll_with_budget(&mut budget)
    }

    /// Progress within a shared dispatch budget. Each syscall attempt spends
    /// credit, including interruption and WouldBlock. Actual bytes spend the
    /// byte allowance. Buffered replies may be decoded even when it is exhausted.
    pub fn poll_with_budget(&mut self, budget: &mut IoBudget) -> Result<(), PipelineError> {
        self.poll_with_clock(budget, None)
    }

    /// Use the owner's monotonic time throughout this bounded pass.
    pub fn poll_with_clock(
        &mut self,
        budget: &mut IoBudget,
        _now: Option<Instant>,
    ) -> Result<(), PipelineError> {
        if self.poisoned {
            return Err(PipelineError::Poisoned);
        }
        #[cfg(all(
            target_os = "linux",
            target_pointer_width = "64",
            target_has_atomic = "64"
        ))]
        if let Some(end) = self.control_deadline()
            && _now.unwrap_or_else(Instant::now) >= end
        {
            return Err(self.poison(PipelineError::Timeout));
        }
        #[cfg(all(
            target_os = "linux",
            target_pointer_width = "64",
            target_has_atomic = "64"
        ))]
        if let Some(ring) = &self.ring {
            let writing = self.control_writable();
            // A local reply can arrive between arming and sleeping. Drain
            // the bell on receive even if the queue is already readable.
            let receiving = self.discovery == control::Discovery::Role && !writing;
            if budget.read_calls > 0
                && budget.read_bytes > 0
                && match ring.prepare_wait(true, writing) {
                    Ok(ready) => receiving || !ready,
                    Err(error) => return Err(self.poison(io_err(error))),
                }
            {
                budget.read_calls -= 1;
                match ring.consume_hints(budget.read_bytes) {
                    Ok(count) => budget.read_bytes -= count,
                    Err(error) => return Err(self.poison(io_err(error))),
                }
            }
            ring.begin_service();
        }
        self.write_output(&mut budget.write_bytes, &mut budget.write_calls)?;
        self.read_input(&mut budget.read_bytes, &mut budget.read_calls)?;
        #[cfg(all(
            target_os = "linux",
            target_pointer_width = "64",
            target_has_atomic = "64"
        ))]
        if self.upgrade.is_some()
            && let Err(e) = self.advance_control(budget, _now.unwrap_or_else(Instant::now))
        {
            return Err(self.poison(e));
        }
        Ok(())
    }

    /// Interest for a level-triggered external event loop. Recompute after
    /// queueing requests, polling or draining replies. A buffered reply needs
    /// service without waiting for another socket edge.
    fn control_writable(&self) -> bool {
        #[cfg(all(
            target_os = "linux",
            target_pointer_width = "64",
            target_has_atomic = "64"
        ))]
        if self.control_prefix == Some(0) {
            return false;
        }
        !self.out_buf.is_empty()
    }
    pub fn io_interest(&self) -> Result<IoInterest, PipelineError> {
        if self.poisoned {
            return Err(PipelineError::Poisoned);
        }
        #[cfg(all(
            target_os = "linux",
            target_pointer_width = "64",
            target_has_atomic = "64"
        ))]
        if let Some(ring) = &self.ring {
            return Ok(IoInterest {
                readable: true,
                writable: false,
                immediate: !self.completed.is_empty()
                    || ring
                        .prepare_wait(true, self.control_writable())
                        .map_err(io_err)?,
            });
        }
        Ok(IoInterest {
            readable: true,
            writable: self.control_writable(),
            immediate: !self.completed.is_empty(),
        })
    }

    /// Waits at most `maximum` for socket readiness, without consuming replies.
    /// Buffered replies return immediately. Write readiness is requested only
    /// while request bytes remain queued. Signals may end the wait early.
    pub fn wait_for_io(&self, maximum: Duration) -> Result<(), PipelineError> {
        let interest = self.io_interest()?;
        if interest.immediate {
            return Ok(());
        }
        let timeout =
            Timespec::try_from(maximum).map_err(|_| PipelineError::Limit("deadline overflow"))?;
        let mut flags = PollFlags::IN;
        if interest.writable {
            flags |= PollFlags::OUT;
        }
        match poll(&mut [PollFd::new(self, flags)], Some(&timeout)) {
            Ok(_) | Err(rustix::io::Errno::INTR) => Ok(()),
            Err(errno) => Err(io_err(io::Error::from(errno))),
        }
    }

    /// The next completed reply, in the order its frame arrived.
    pub fn take_reply(&mut self) -> Option<(Tag, Reply)> {
        let entry = self.completed.pop_front()?;
        self.drained(entry.0.0, &entry.1);
        Some(entry)
    }

    /// Polls until `tag` completes or `deadline` passes, blocking on the
    /// socket via `poll(2)` in between; replies for other tags are buffered
    /// for [`Self::take_reply`], in arrival order, exactly as `poll` would
    /// leave them.
    pub fn wait(&mut self, tag: Tag, deadline: Instant) -> Result<Reply, PipelineError> {
        loop {
            if let Some(index) = self.completed.iter().position(|(found, _)| *found == tag) {
                let (_, reply) = self.completed.remove(index).unwrap();
                self.drained(tag.0, &reply);
                return Ok(reply);
            }
            if self.poisoned {
                return Err(PipelineError::Poisoned);
            }
            let left = remaining(deadline)?;
            #[cfg(all(
                target_os = "linux",
                target_pointer_width = "64",
                target_has_atomic = "64"
            ))]
            let left = self.control_deadline().map_or(left, |end| {
                left.min(end.saturating_duration_since(Instant::now()))
            });
            let timeout =
                Timespec::try_from(left).map_err(|_| PipelineError::Limit("deadline overflow"))?;
            let mut flags = PollFlags::IN;
            if self.control_writable() {
                flags |= PollFlags::OUT;
            }
            // A role offer or ready datagram can be the only progress
            // possible while an ordinary tag is outstanding.
            let source = PollFd::new(self, flags);
            #[cfg(all(
                target_os = "linux",
                target_pointer_width = "64",
                target_has_atomic = "64"
            ))]
            let result = if self.discovery == control::Discovery::Role
                && self.upgrade.is_none()
                && let Some(ring) = &self.ring
            {
                // The local eventfd is permanently readable. Ring credit
                // arrives on the bell, never through socket writability.
                use std::os::fd::AsRawFd;
                if source.as_fd().as_raw_fd() != ring.as_fd().as_raw_fd() {
                    Ok(0)
                } else {
                    poll(&mut [PollFd::new(ring, PollFlags::IN)], Some(&timeout))
                }
            } else if let Some(side) = self.local_transport_source()
                && !self.control_interest().is_empty()
            {
                poll(
                    &mut [
                        source,
                        PollFd::from_borrowed_fd(side, self.control_interest()),
                    ],
                    Some(&timeout),
                )
            } else {
                poll(&mut [source], Some(&timeout))
            };
            #[cfg(not(all(
                target_os = "linux",
                target_pointer_width = "64",
                target_has_atomic = "64"
            )))]
            let result = poll(&mut [source], Some(&timeout));
            match result {
                Ok(_) => {}
                Err(rustix::io::Errno::INTR) => continue,
                Err(errno) => return Err(self.poison(io_err(io::Error::from(errno)))),
            }
            // A peer may answer and then close; the answer still counts.
            if let Err(error) = self.poll() {
                if let Some(index) = self.completed.iter().position(|(found, _)| *found == tag) {
                    let (_, reply) = self.completed.remove(index).unwrap();
                    self.drained(tag.0, &reply);
                    return Ok(reply);
                }
                return Err(error);
            }
        }
    }

    /// `is_flush` uses the flush's own reserved tag space and byte headroom
    /// instead of the ordinary budget (see the module doc).
    fn check_capacity(
        &self,
        needs_fid: bool,
        reply_bound: usize,
        is_flush: bool,
    ) -> Result<(), PipelineError> {
        if self.poisoned {
            return Err(PipelineError::Poisoned);
        }
        let max_outstanding = usize::from(self.limits.max_outstanding);
        let scale = if is_flush { 2 } else { 1 };
        if self.reserved_tags >= scale * max_outstanding {
            return Err(PipelineError::Limit("max outstanding requests reached"));
        }
        if needs_fid && self.fids.len() >= self.limits.max_fids as usize {
            return Err(PipelineError::Limit("max fids reached"));
        }
        let headroom = if is_flush {
            max_outstanding * REPLY_BASE_COST
        } else {
            0
        };
        let budget = self.limits.max_buffered_input + headroom;
        if self.reserved_reply_bytes + reply_bound > budget {
            return Err(PipelineError::Limit(
                "reply would not fit max_buffered_input",
            ));
        }
        Ok(())
    }

    /// The tag [`Self::commit_tag`] would make live, without reserving it:
    /// nothing changes until the request that uses it is actually queued.
    /// Skips a tag with an undrained reply as well as one in flight, so a
    /// reused number can never be handed a stale, already-delivered reply.
    fn candidate_tag(&self) -> u16 {
        let mut tag = self.next_tag;
        loop {
            if tag != client_codec::NOTAG
                && !self.in_flight.contains_key(&tag)
                && !self.completed_tags.contains(&tag)
            {
                return tag;
            }
            tag = if tag >= client_codec::NOTAG - 1 {
                0
            } else {
                tag + 1
            };
        }
    }

    fn commit_tag(&mut self, tag: u16) {
        self.next_tag = if tag >= client_codec::NOTAG - 1 {
            0
        } else {
            tag + 1
        };
    }

    /// The fid [`Self::commit_fid`] would make live, without reserving it.
    fn candidate_fid(&self) -> u32 {
        let mut fid = self.next_fid;
        while fid == client_codec::NOFID || self.fids.contains(&fid) {
            fid = fid.wrapping_add(1);
        }
        fid
    }

    fn commit_fid(&mut self, fid: u32) {
        self.next_fid = fid.wrapping_add(1);
    }

    /// Checks the frame fits `msize` and the output budget (plus
    /// `output_headroom`, nonzero only for a flush), then queues it and
    /// reserves `outstanding`'s tag and `reply_bound` bytes. Nothing mutates
    /// on failure: a fid slot is reserved only by the caller, after this
    /// succeeds.
    fn submit(
        &mut self,
        kind: u8,
        tag: u16,
        body: (&[u8], &[u8]),
        outstanding: Outstanding,
        reply_bound: usize,
        output_headroom: usize,
    ) -> Result<(), PipelineError> {
        // Header and payload share one bounded output allocation. No temporary
        // body is needed, including for secret writes.
        let frame_len = HEADER
            .checked_add(body.0.len())
            .and_then(|n| n.checked_add(body.1.len()))
            .ok_or(PipelineError::Limit("request larger than msize"))?;
        if frame_len > self.msize as usize {
            return Err(PipelineError::Limit("request larger than msize"));
        }
        if self.output_pending() + frame_len > self.limits.max_buffered_output + output_headroom {
            return Err(PipelineError::Limit("output buffer full"));
        }
        if self.out_buf.capacity() - self.out_buf.len() < frame_len
            || self.out_buf.len() + frame_len > self.output_bound()
        {
            self.compact_output();
        }
        self.out_buf.reserve(frame_len);
        self.out_buf
            .extend_from_slice(&(frame_len as u32).to_le_bytes());
        self.out_buf.push(kind);
        self.out_buf.extend_from_slice(&tag.to_le_bytes());
        self.out_buf.extend_from_slice(body.0);
        self.out_buf.extend_from_slice(body.1);
        self.in_flight.insert(tag, outstanding);
        self.reserved_tags += 1;
        self.reserved_reply_bytes += reply_bound;
        Ok(())
    }

    fn write_output(&mut self, budget: &mut usize, calls: &mut usize) -> Result<(), PipelineError> {
        while *calls > 0 {
            if self.out_buf.is_empty() || *budget == 0 {
                break;
            }
            let take = self.output_pending().min(*budget);
            #[cfg(all(
                target_os = "linux",
                target_pointer_width = "64",
                target_has_atomic = "64"
            ))]
            let take = take.min(self.control_prefix.unwrap_or(usize::MAX));
            if take == 0 {
                break;
            }
            *calls -= 1;
            #[cfg(all(
                target_os = "linux",
                target_pointer_width = "64",
                target_has_atomic = "64"
            ))]
            let writer: &mut dyn Write = if let Some(ring) = &mut self.ring {
                ring
            } else {
                &mut self.stream
            };
            #[cfg(not(all(
                target_os = "linux",
                target_pointer_width = "64",
                target_has_atomic = "64"
            )))]
            let writer = &mut self.stream;
            match writer.write(&self.out_buf[self.out_start..self.out_start + take]) {
                Ok(0) => return Err(self.poison(PipelineError::Io(io::ErrorKind::WriteZero))),
                Ok(count) => {
                    #[cfg(all(
                        target_os = "linux",
                        target_pointer_width = "64",
                        target_has_atomic = "64"
                    ))]
                    if let Some(prefix) = &mut self.control_prefix {
                        *prefix -= count;
                    }
                    self.record_output_write(count);
                    *budget -= count;
                }
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => break,
                Err(error) => return Err(self.poison(PipelineError::Io(error.kind()))),
            }
        }
        Ok(())
    }

    fn output_pending(&self) -> usize {
        self.out_buf.len() - self.out_start
    }

    fn record_output_write(&mut self, count: usize) {
        if self.scrub_output {
            self.out_buf.drain(..count);
            // Secret sends retain the scrubbing path, including vacated bytes.
            scrub_spare(&mut self.out_buf);
            self.scrub_output = !self.out_buf.is_empty();
        } else {
            self.out_start += count;
            if self.out_start == self.out_buf.len() {
                self.out_buf.clear();
                self.out_start = 0;
            }
        }
    }

    fn compact_output(&mut self) {
        if self.out_start != 0 {
            self.out_buf.copy_within(self.out_start.., 0);
            self.out_buf.truncate(self.output_pending());
            self.out_start = 0;
        }
    }

    fn read_input(&mut self, budget: &mut usize, calls: &mut usize) -> Result<(), PipelineError> {
        while *calls > 0 {
            self.drain_frames()?;
            if *budget == 0 || self.reserved_reply_bytes >= self.limits.max_buffered_input {
                break;
            }
            let mut chunk = [0u8; READ_CHUNK];
            let want = chunk.len().min(*budget);
            *calls -= 1;
            #[cfg(all(
                target_os = "linux",
                target_pointer_width = "64",
                target_has_atomic = "64"
            ))]
            let reader: &mut dyn Read = if let Some(ring) = &mut self.ring {
                ring
            } else {
                &mut self.stream
            };
            #[cfg(not(all(
                target_os = "linux",
                target_pointer_width = "64",
                target_has_atomic = "64"
            )))]
            let reader = &mut self.stream;
            match reader.read(&mut chunk[..want]) {
                Ok(0) => return Err(self.poison(PipelineError::Io(io::ErrorKind::UnexpectedEof))),
                Ok(count) => {
                    self.in_buf.extend_from_slice(&chunk[..count]);
                    *budget -= count;
                }
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => break,
                Err(error) => return Err(self.poison(PipelineError::Io(error.kind()))),
            }
        }
        self.drain_frames()
    }

    /// Parses as many complete frames as `in_buf` holds; an incomplete tail
    /// is kept for the next read.
    fn drain_frames(&mut self) -> Result<(), PipelineError> {
        loop {
            if self.in_buf.len() < 4 {
                return Ok(());
            }
            let size = u32::from_le_bytes(self.in_buf[..4].try_into().unwrap()) as usize;
            if size < HEADER || size > self.msize as usize {
                return Err(self.poison(PipelineError::Protocol("reply frame size")));
            }
            if self.in_buf.len() < size {
                return Ok(());
            }
            // Borrow the complete body without copying the frame and body into
            // temporary vectors. Restore the bounded receive storage, including
            // any partial next frame, even when validation poisons the socket.
            let mut input = std::mem::take(&mut self.in_buf);
            let kind = input[4];
            let tag = u16::from_le_bytes([input[5], input[6]]);
            let result = self.on_frame(kind, tag, &input[HEADER..size]);
            input.drain(..size);
            self.in_buf = input;
            result?;
        }
    }

    /// Matches one decoded frame to its outstanding request, validates its
    /// shape and type exactly, and either delivers it or poisons the
    /// pipeline.
    fn on_frame(&mut self, kind: u8, tag: u16, body: &[u8]) -> Result<(), PipelineError> {
        let Some(outstanding) = self.in_flight.get(&tag).copied() else {
            return Err(self.poison(PipelineError::Protocol("reply to a tag not outstanding")));
        };
        if kind == client_codec::RLERROR {
            let Some(errno) = client_codec::decode_rlerror(body) else {
                return Err(self.poison(PipelineError::Protocol("Rlerror shape")));
            };
            match outstanding {
                Outstanding::Settled => {
                    return Err(
                        self.poison(PipelineError::Protocol("reply to an already-settled tag"))
                    );
                }
                // flush(5): a Tflush can never fail, so an Rlerror answering
                // one is itself a protocol violation.
                Outstanding::Flush(_) => {
                    return Err(self.poison(PipelineError::Protocol("Rlerror answering Tflush")));
                }
                Outstanding::Auth(fid) | Outstanding::Attach(fid) => {
                    self.fids.remove(&fid);
                }
                Outstanding::Walk(newfid, _) => {
                    self.fids.remove(&newfid);
                }
                Outstanding::Lopen
                | Outstanding::Read(_)
                | Outstanding::Write(_)
                | Outstanding::Clunk => {}
            }
            self.resolve(tag, outstanding, Reply::Error(errno));
            return Ok(());
        }
        match outstanding {
            Outstanding::Settled => {
                Err(self.poison(PipelineError::Protocol("reply to an already-settled tag")))
            }
            Outstanding::Auth(_) => {
                if kind != client_codec::RAUTH {
                    return Err(self.poison(PipelineError::Protocol("unexpected reply type")));
                }
                let Some(qid) = client_codec::decode_rauth(body) else {
                    return Err(self.poison(PipelineError::Protocol("Rauth shape")));
                };
                self.resolve(tag, outstanding, Reply::Auth(qid));
                Ok(())
            }
            Outstanding::Attach(_) => {
                if kind != client_codec::RATTACH {
                    return Err(self.poison(PipelineError::Protocol("unexpected reply type")));
                }
                let Some(qid) = client_codec::decode_rattach(body) else {
                    return Err(self.poison(PipelineError::Protocol("Rattach shape")));
                };
                self.resolve(tag, outstanding, Reply::Attach(qid));
                Ok(())
            }
            Outstanding::Walk(newfid, names) => {
                if kind != client_codec::RWALK {
                    return Err(self.poison(PipelineError::Protocol("unexpected reply type")));
                }
                let Some(qids) = client_codec::decode_rwalk(body) else {
                    return Err(self.poison(PipelineError::Protocol("Rwalk shape")));
                };
                if qids.len() > names as usize {
                    return Err(self.poison(PipelineError::Protocol("Rwalk count")));
                }
                // walk(5) <https://9p.io/magic/man2html/5/walk>: nwqid == 0
                // is valid only for nwname == 0 (a clone). A failure at the
                // first name must instead be Rlerror, so an empty Rwalk
                // answering a nonempty walk cannot be a genuine partial walk
                // and is a protocol violation, not a walk that stopped short.
                if qids.is_empty() && names > 0 {
                    return Err(
                        self.poison(PipelineError::Protocol("empty Rwalk for a nonempty walk"))
                    );
                }
                if qids.len() < names as usize {
                    self.fids.remove(&newfid);
                }
                self.resolve(tag, outstanding, Reply::Walk(qids));
                Ok(())
            }
            Outstanding::Lopen => {
                if kind != client_codec::RLOPEN {
                    return Err(self.poison(PipelineError::Protocol("unexpected reply type")));
                }
                let Some((qid, iounit)) = client_codec::decode_rlopen(body) else {
                    return Err(self.poison(PipelineError::Protocol("Rlopen shape")));
                };
                self.resolve(tag, outstanding, Reply::Lopen { qid, iounit });
                Ok(())
            }
            Outstanding::Read(count) => {
                if kind != client_codec::RREAD {
                    return Err(self.poison(PipelineError::Protocol("unexpected reply type")));
                }
                let Some(data) = client_codec::decode_rread(body) else {
                    return Err(self.poison(PipelineError::Protocol("Rread shape")));
                };
                if data.len() > count as usize {
                    return Err(self.poison(PipelineError::Protocol("Rread count")));
                }
                self.resolve(tag, outstanding, Reply::Read(data));
                Ok(())
            }
            Outstanding::Write(sent) => {
                if kind != client_codec::RWRITE {
                    return Err(self.poison(PipelineError::Protocol("unexpected reply type")));
                }
                let Some(count) = client_codec::decode_rwrite(body) else {
                    return Err(self.poison(PipelineError::Protocol("Rwrite shape")));
                };
                if count > sent {
                    return Err(self.poison(PipelineError::Protocol("Rwrite count")));
                }
                self.resolve(tag, outstanding, Reply::Write(count));
                Ok(())
            }
            Outstanding::Clunk => {
                if kind != client_codec::RCLUNK {
                    return Err(self.poison(PipelineError::Protocol("unexpected reply type")));
                }
                let Some(()) = client_codec::decode_rclunk(body) else {
                    return Err(self.poison(PipelineError::Protocol("Rclunk shape")));
                };
                self.resolve(tag, outstanding, Reply::Clunk);
                Ok(())
            }
            Outstanding::Flush(old) => {
                if kind != client_codec::RFLUSH {
                    return Err(self.poison(PipelineError::Protocol("unexpected reply type")));
                }
                let Some(()) = client_codec::decode_rflush(body) else {
                    return Err(self.poison(PipelineError::Protocol("Rflush shape")));
                };
                self.settle_flushed(old);
                self.resolve(tag, outstanding, Reply::Flush);
                Ok(())
            }
        }
    }

    /// What `old`'s `Rflush` undoes: nothing, if `old`'s own reply already
    /// arrived and settled its fid and byte bookkeeping (`Settled`);
    /// otherwise `old` never took hold, so its fid reservation and its
    /// worst-case byte reservation are both released here, since no actual
    /// reply will ever true them up.
    fn settle_flushed(&mut self, old: u16) {
        self.flushed.remove(&old);
        if let Some(unanswered) = self.in_flight.remove(&old) {
            match unanswered {
                Outstanding::Settled => {}
                Outstanding::Auth(fid) | Outstanding::Attach(fid) => {
                    self.fids.remove(&fid);
                }
                Outstanding::Walk(newfid, _) => {
                    self.fids.remove(&newfid);
                }
                Outstanding::Lopen
                | Outstanding::Read(_)
                | Outstanding::Write(_)
                | Outstanding::Clunk
                | Outstanding::Flush(_) => {}
            }
            if !matches!(unanswered, Outstanding::Settled) {
                self.reserved_reply_bytes = self
                    .reserved_reply_bytes
                    .saturating_sub(reply_bound(&unanswered));
            }
        }
        self.release_if_free(old);
    }

    /// Delivers `reply` for `tag`, in arrival order, truing up its byte
    /// reservation from `outstanding`'s worst case to `reply`'s actual
    /// footprint. A tag under an outstanding flush is not freed here: it is
    /// marked [`Outstanding::Settled`] instead, so it stays unusable until
    /// that flush's `Rflush` frees it.
    fn resolve(&mut self, tag: u16, outstanding: Outstanding, reply: Reply) {
        self.reserved_reply_bytes = self
            .reserved_reply_bytes
            .saturating_sub(reply_bound(&outstanding))
            .saturating_add(reply_footprint(&reply));
        if self.flushed.contains(&tag) {
            self.in_flight.insert(tag, Outstanding::Settled);
        } else {
            self.in_flight.remove(&tag);
        }
        self.completed_tags.insert(tag);
        self.completed.push_back((Tag(tag), reply));
    }

    /// Common tail of [`Self::take_reply`] and [`Self::wait`]: releases
    /// `reply`'s byte reservation and its tag once nothing else references it.
    fn drained(&mut self, tag: u16, reply: &Reply) {
        self.reserved_reply_bytes = self
            .reserved_reply_bytes
            .saturating_sub(reply_footprint(reply));
        self.completed_tags.remove(&tag);
        self.release_if_free(tag);
    }

    /// Frees `tag`'s reservation once it is referenced by neither
    /// `in_flight` nor `completed_tags`.
    fn release_if_free(&mut self, tag: u16) {
        if !self.in_flight.contains_key(&tag) && !self.completed_tags.contains(&tag) {
            self.reserved_tags = self.reserved_tags.saturating_sub(1);
        }
    }

    /// Marks the pipeline unusable and closes its socket.
    fn poison(&mut self, error: PipelineError) -> PipelineError {
        self.scrub_pending_output();
        if !self.poisoned {
            self.poisoned = true;
            let _ = self.stream.shutdown(std::net::Shutdown::Both);
            #[cfg(all(
                target_os = "linux",
                target_pointer_width = "64",
                target_has_atomic = "64"
            ))]
            {
                self.upgrade = None;
                self.ring = None;
            }
        }
        error
    }

    fn scrub_pending_output(&mut self) {
        if self.scrub_output {
            self.out_buf.fill(0);
            std::hint::black_box(&mut self.out_buf);
            scrub_spare(&mut self.out_buf);
            self.out_start = self.out_buf.len();
            self.scrub_output = false;
        }
    }
}

impl AsFd for Pipeline {
    fn as_fd(&self) -> BorrowedFd<'_> {
        #[cfg(all(
            target_os = "linux",
            target_pointer_width = "64",
            target_has_atomic = "64"
        ))]
        if let Some(ring) = &self.ring {
            return ring.poll_source(true, self.control_writable());
        }
        self.stream.as_fd()
    }
}

fn connect_error(error: client_codec::ConnectError) -> PipelineError {
    match error {
        client_codec::ConnectError::Io(kind) => PipelineError::Io(kind),
        client_codec::ConnectError::Timeout => PipelineError::Timeout,
        client_codec::ConnectError::Limit(what) => PipelineError::Limit(what),
        client_codec::ConnectError::Protocol(what) => PipelineError::Protocol(what),
    }
}

fn io_err(error: io::Error) -> PipelineError {
    PipelineError::Io(error.kind())
}

fn deadline_after(duration: Duration) -> Result<Instant, PipelineError> {
    Instant::now()
        .checked_add(duration)
        .ok_or(PipelineError::Limit("deadline overflow"))
}

/// The time left before `deadline`, or `Timeout` when none is.
fn remaining(deadline: Instant) -> Result<Duration, PipelineError> {
    deadline
        .checked_duration_since(Instant::now())
        .filter(|left| !left.is_zero())
        .ok_or(PipelineError::Timeout)
}

/// The blocking version negotiation `connect`/`over` do before switching the
/// stream to nonblocking, applying [`client_codec::accept_rversion`]'s rules
/// -- the same ones [`crate::client::Client::over`] applies. The blocking
/// send/receive themselves live in `client_codec`, alongside `connect_by`.
fn negotiate(
    stream: &mut UnixStream,
    offered_msize: u32,
    deadline: Instant,
) -> Result<u32, PipelineError> {
    let body = client_codec::version_body(offered_msize);
    client_codec::send_blocking(
        stream,
        client_codec::TVERSION,
        client_codec::NOTAG,
        &body,
        deadline,
        offered_msize,
    )
    .map_err(connect_error)?;
    let (kind, tag, body) =
        client_codec::receive_blocking(stream, deadline, offered_msize).map_err(connect_error)?;
    if tag == client_codec::NOTAG && kind == client_codec::RLERROR {
        // The server's refusal, its wire errno kept exactly as
        // `Client::over` keeps it.
        return Err(match client_codec::decode_rlerror(&body) {
            Some(errno) => PipelineError::Remote(errno),
            None => PipelineError::Protocol("Rlerror shape"),
        });
    }
    if tag != client_codec::NOTAG || kind != client_codec::RVERSION {
        return Err(PipelineError::Protocol("Rversion shape"));
    }
    let Some((msize, version)) = client_codec::decode_rversion(&body) else {
        return Err(PipelineError::Protocol("Rversion shape"));
    };
    client_codec::accept_rversion(offered_msize, msize, version).map_err(PipelineError::Protocol)
}

impl Drop for Pipeline {
    fn drop(&mut self) {
        self.scrub_pending_output();
    }
}

/// Zeroes the bytes past `buffer`'s length that its allocation still holds.
fn scrub_spare(buffer: &mut Vec<u8>) {
    let spare = buffer.spare_capacity_mut();
    spare.fill(std::mem::MaybeUninit::new(0));
    std::hint::black_box(spare);
}

// Deterministic partial-send boundaries without depending on socket buffering.
#[cfg(test)]
#[path = "../tests/support/output_progress.rs"]
mod output_progress_tests;
