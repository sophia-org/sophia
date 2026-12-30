//! Draft native application files. The caller supplies a fresh launch on
//! reconnect. No old fid, keymap, input or Create is replayed.
//! Queue work, poll with a budget, then drain [Client::take] to None.
#[cfg(target_has_atomic = "64")]
pub mod pixels;
use protocol::{Body, Event, Record, Stream};
use sophia_9p_client::pipeline::{IoBudget, IoInterest, Pipeline, PipelineError, Reply};
use sophia_9p_client::records::{Errno, Fid, QidKind, Tag};
pub use sophia_application_protocol as protocol;
use sophia_shell_protocol::pixel_ring::{Family, Record as Pixel, Role, v2};
use std::{
    collections::BTreeMap,
    os::{
        fd::{AsFd, BorrowedFd},
        unix::net::UnixStream,
    },
    time::Duration,
};

mod host_namespace;
pub use host_namespace::*;

/// Transfer the two fresh streams to the existing bounded launch conversation.
pub fn login(
    role: UnixStream,
    relay: UnixStream,
    now_ms: u64,
) -> Result<sophia_launch_client::Client, sophia_launch_client::Error> {
    sophia_launch_client::Client::new(
        role,
        relay,
        b"namespace-client",
        b"application",
        now_ms,
        now_ms.saturating_add(5000),
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum File {
    Main,
    Events(u64),
    Label(u64),
    Keymap,
    PixelChannel,
    #[cfg(feature = "experimental-pixel-pull")]
    PixelPull(u64),
    PixelRing(u64),
    Frames(u64),
}
impl File {
    fn pixel_read(self) -> Option<(Family, u32)> {
        match self {
            Self::PixelChannel => Some((Family::Channel, 160)),
            Self::PixelRing(_) => Some((Family::Event, 120)),
            Self::Frames(_) => Some((Family::Frames, 80)),
            _ => None,
        }
    }
    fn mode(self) -> u32 {
        match self {
            Self::Keymap | Self::PixelChannel => 0,
            Self::Label(_) => 1,
            _ => 2,
        }
    }
    fn names(self) -> usize {
        match self {
            Self::Main | Self::Keymap | Self::PixelChannel => 1,
            _ => 3,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    Walk,
    Open,
    Read,
    Write,
    Pin,
    Chunk,
    Clunk,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ResultData {
    Opened,
    Written,
    Closed,
    Record(Record),
    /// One complete, shape-checked settings, ring or frame record.
    /// The producer still checks its identity and state.
    Pixel(Vec<u8>),
    Pinned {
        generation: u32,
        length: u32,
    },
    Chunk {
        generation: u32,
        data: Vec<u8>,
    },
    /// Walk stopped at a directory. No new fid or wire errno exists.
    /// Only this file failed to open. A fresh walk can be submitted.
    PartialWalk {
        walked: usize,
    },
    /// A refused Open leaves the walked fid for an explicit clunk.
    Refused(Operation, Errno),
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Invalid,
    Busy,
    BadReply,
    Transport(PipelineError),
}
impl From<PipelineError> for Error {
    fn from(e: PipelineError) -> Self {
        Self::Transport(e)
    }
}

struct Open {
    fid: Fid,
    unit: u32,
    last: u64,
    ack: Option<u64>,
    #[cfg(feature = "experimental-pixel-pull")]
    configure: Option<(u64, u32, u32, u32)>,
    ended: bool,
    pin: Option<(u32, u32)>,
}

#[derive(Clone, Copy)]
struct Pending {
    file: File,
    op: Operation,
    count: u32,
    create: bool,
}
impl Pending {
    fn read(self) -> bool {
        matches!(self.op, Operation::Read | Operation::Pin | Operation::Chunk)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PixelFiles {
    Unselected,
    V1,
    V2,
    V2Opened,
    #[cfg(feature = "experimental-pixel-pull")]
    Pull,
}
impl PixelFiles {
    fn pull(self) -> bool {
        #[cfg(feature = "experimental-pixel-pull")]
        if self == Self::Pull {
            return true;
        }
        false
    }

    fn v2(self) -> bool {
        matches!(self, Self::V2 | Self::V2Opened)
    }
}

pub struct Client {
    pixels: PixelFiles,
    #[cfg(feature = "experimental-pixel-pull")]
    pull_channel: Option<sophia_shell_protocol::pixel_ring::Channel>,
    channel_generation: u64,
    channel_ready: bool,
    pipe: Pipeline,
    root: Fid,
    files: BTreeMap<File, Open>,
    pending: BTreeMap<Tag, Pending>,
    last_request: u64,
    channel_serial: u64,
    outstanding: Option<u64>,
    failed: bool,
}

impl AsFd for Client {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.pipe.as_fd()
    }
}
impl Client {
    /// Takes exclusive custody of the already authenticated role and root.
    pub fn admitted(pipe: Pipeline, root: Fid) -> Result<Self, Error> {
        if root == Fid::NOFID || pipe.msize() < 256 {
            return Err(Error::Invalid);
        }
        Ok(Self {
            pipe,
            root,
            files: BTreeMap::new(),
            pending: BTreeMap::new(),
            pixels: PixelFiles::Unselected,
            #[cfg(feature = "experimental-pixel-pull")]
            pull_channel: None,
            channel_generation: 0,
            channel_ready: false,
            last_request: 0,
            channel_serial: 0,
            outstanding: None,
            failed: false,
        })
    }
    /// Returns the relay separately for the launch owner.
    pub fn from_login(
        admitted: sophia_launch_client::Authenticated,
    ) -> Result<(Self, Pipeline), Error> {
        Ok((
            Self::admitted(admitted.role, admitted.root)?,
            admitted.relay,
        ))
    }
    pub fn poll(&mut self, budget: &mut IoBudget) -> Result<(), Error> {
        self.pipe.poll_with_budget(budget)?;
        Ok(())
    }
    pub fn io_interest(&self) -> Result<IoInterest, Error> {
        Ok(self.pipe.io_interest()?)
    }
    pub fn wait_for_io(&self, maximum: Duration) -> Result<(), Error> {
        Ok(self.pipe.wait_for_io(maximum)?)
    }
    /// Abandon all work and close the role transport. Dropping does the same.
    pub fn cancel(self) {}

    fn track(&mut self, tag: Tag, file: File, op: Operation, count: u32, create: bool) {
        self.pending.insert(
            tag,
            Pending {
                file,
                op,
                count,
                create,
            },
        );
    }
    fn ready(&self, file: File, op: Operation) -> Result<&Open, Error> {
        if self.failed {
            return Err(Error::BadReply);
        }
        let f = self.files.get(&file).ok_or(Error::Invalid)?;
        if op != Operation::Clunk && (f.ended || f.unit == 0) {
            return Err(Error::Invalid);
        }
        for p in self.pending.values().filter(|p| p.file == file) {
            // A waiting journal read may need a write on that same file.
            if !(matches!(file, File::Main | File::Frames(_) | File::PixelRing(_))
                && ((op == Operation::Read && p.op == Operation::Write)
                    || (op == Operation::Write && p.read())))
            {
                return Err(Error::Busy);
            }
        }
        Ok(f)
    }

    /// Explicitly choose application pixel v2 on this connection before any
    /// Create or pixel walk. The caller accepts both a desktop stall and
    /// loss of the desktop session. This grants no permission. A new
    /// connection requires a fresh choice, including after any failed walk.
    /// Use Settings::accept_stall_and_session_loss_v2 on the returned Channel.
    pub fn accept_stall_and_session_loss_v2(&mut self) -> Result<(), Error> {
        if self.failed || self.pixels != PixelFiles::Unselected {
            return Err(Error::Invalid);
        }
        self.pixels = PixelFiles::V2;
        Ok(())
    }

    fn can_submit(&self) -> bool {
        !(self.pixels.v2() || self.pixels.pull()) || self.channel_ready
    }

    /// Select the single-source channel before any pixel walk or Create.
    /// There is no fallback after selection, including a failed walk.
    #[cfg(feature = "experimental-pixel-pull")]
    pub fn select_pull(&mut self) -> Result<(), Error> {
        if self.failed || self.pixels != PixelFiles::Unselected {
            return Err(Error::Invalid);
        }
        self.pixels = PixelFiles::Pull;
        Ok(())
    }

    pub fn open(&mut self, file: File) -> Result<(), Error> {
        if self.failed {
            return Err(Error::BadReply);
        }
        if self.files.len() >= 3 + 4 * 32 || self.files.contains_key(&file) {
            return Err(Error::Busy);
        }
        if (file == File::PixelChannel && self.pixels == PixelFiles::V2Opened)
            || (matches!(file, File::PixelRing(_) | File::Frames(_))
                && (!self.can_submit() || self.pixels.pull()))
        {
            return Err(Error::Invalid);
        }
        let (tag, fid) = match file {
            File::Main => self.pipe.walk(self.root, &[b"app-v1"])?,
            File::Keymap => self.pipe.walk(self.root, &[b"keymap"])?,
            #[cfg(feature = "experimental-pixel-pull")]
            File::PixelPull(window) => {
                if !self.pixels.pull() || !self.channel_ready || window == 0 {
                    return Err(Error::Invalid);
                }
                let events = self.ready(File::Events(window), Operation::Read)?;
                if events.configure.is_none() || events.ack.is_some() {
                    return Err(Error::Invalid);
                }
                self.pipe.walk(
                    self.root,
                    &[
                        b"windows",
                        format!("{window:016x}").as_bytes(),
                        b"pixel-pull-v1",
                    ],
                )?
            }
            File::PixelChannel => self.pipe.walk(
                self.root,
                &[if self.pixels.pull() {
                    b"pixel-channel-pull-v1"
                } else if self.pixels.v2() {
                    b"pixel-channel-v2"
                } else {
                    b"pixel-channel-v1"
                }],
            )?,
            File::Events(window)
            | File::Label(window)
            | File::PixelRing(window)
            | File::Frames(window) => {
                if window == 0 {
                    return Err(Error::Invalid);
                }
                let leaf: &[u8] = match file {
                    File::Label(_) => b"label",
                    File::Events(_) => b"events",
                    File::PixelRing(_) if self.pixels.v2() => b"pixel-ring-v2",
                    File::PixelRing(_) => b"pixel-ring-v1",
                    _ => b"frames",
                };
                self.pipe.walk(
                    self.root,
                    &[b"windows", format!("{window:016x}").as_bytes(), leaf],
                )?
            }
        };
        if file == File::PixelChannel && self.pixels.v2() {
            self.pixels = PixelFiles::V2Opened;
        } else if file.pixel_read().is_some() && self.pixels == PixelFiles::Unselected {
            self.pixels = PixelFiles::V1;
        }
        self.files.insert(
            file,
            Open {
                fid,
                unit: 0,
                last: 0,
                ack: None,
                #[cfg(feature = "experimental-pixel-pull")]
                configure: None,
                ended: false,
                pin: None,
            },
        );
        self.track(tag, file, Operation::Walk, 0, false);
        Ok(())
    }
    pub fn clunk(&mut self, file: File) -> Result<(), Error> {
        #[cfg(feature = "experimental-pixel-pull")]
        if self.pixels.pull() && matches!(file, File::PixelChannel | File::PixelPull(_)) {
            return Err(Error::Invalid);
        }
        if file == File::Main && self.outstanding.is_some() {
            return Err(Error::Busy);
        }
        let fid = self.ready(file, Operation::Clunk)?.fid;
        let tag = self.pipe.clunk(fid)?;
        if file == File::PixelChannel {
            self.channel_ready = false;
        }
        self.track(tag, file, Operation::Clunk, 0, false);
        Ok(())
    }
    fn write(&mut self, file: File, data: &[u8], create: bool) -> Result<(), Error> {
        let f = self.ready(file, Operation::Write)?;
        if data.len() > f.unit as usize {
            return Err(Error::Invalid);
        }
        let tag = self.pipe.write(f.fid, 0, data)?;
        self.track(tag, file, Operation::Write, data.len() as u32, create);
        Ok(())
    }
    fn send(&mut self, file: File, serial: u64, body: Body) -> Result<(), Error> {
        let data = Record { serial, body }
            .encode()
            .map_err(|_| Error::Invalid)?;
        self.write(file, &data, matches!(body, Body::Create { .. }))
    }
    pub fn create(&mut self, request: u64, width: u32, height: u32) -> Result<(), Error> {
        if request <= self.last_request || !self.can_submit() {
            return Err(Error::Invalid);
        }
        if self.outstanding.is_some() {
            return Err(Error::Busy);
        }
        self.send(File::Main, request, Body::Create { width, height })?;
        if self.pixels == PixelFiles::Unselected {
            self.pixels = PixelFiles::V1;
        }
        self.outstanding = Some(request);
        self.last_request = request;
        Ok(())
    }
    pub fn retire(&mut self, window: u64) -> Result<(), Error> {
        self.send(File::Main, 0, Body::Retire { window })
    }
    pub fn ack(&mut self, window: u64, serial: u64) -> Result<(), Error> {
        let file = File::Events(window);
        if self.ready(file, Operation::Write)?.ack != Some(serial) {
            return Err(Error::Invalid);
        }
        self.send(file, serial, Body::Ack)
    }
    pub fn label(&mut self, window: u64, class: &str, title: &str) -> Result<(), Error> {
        if class.len() > 64
            || title.len() > 128
            || class.chars().chain(title.chars()).any(char::is_control)
        {
            return Err(Error::Invalid);
        }
        let text = if class.is_empty() && title.is_empty() {
            String::new()
        } else {
            format!("{class}\n{title}")
        };
        self.write(File::Label(window), text.as_bytes(), false)
    }
    /// Send one whole pixel control or frame offer. Pixel bytes and
    /// channel packets never belong on a 9P file.
    pub fn write_pixel(&mut self, file: File, record: &[u8]) -> Result<(), Error> {
        if !self.can_submit() {
            return Err(Error::Invalid);
        }
        let family = match file {
            File::PixelRing(w) if self.pixels.v2() => {
                match v2::Record::decode(Role::Application, Family::Control, record) {
                    Ok(v2::Record::RingRequest(r)) if r.target == w => {}
                    Ok(
                        v2::Record::RingMapped(_)
                        | v2::Record::RingReturn(_)
                        | v2::Record::RingDiscard(_),
                    ) => {}
                    _ => return Err(Error::Invalid),
                }
                return self.write(file, record, false);
            }
            File::PixelRing(_) => Family::Control,
            File::Frames(_) => Family::Frames,
            _ => return Err(Error::Invalid),
        };
        let packet =
            Pixel::decode(Role::Application, family, record).map_err(|_| Error::Invalid)?;
        match (file, packet) {
            (File::PixelRing(w), Pixel::RingRequest(r)) if r.target == w => {}
            (
                File::PixelRing(_),
                Pixel::RingMapped(_) | Pixel::RingReturn(_) | Pixel::RingDiscard(_),
            )
            | (File::Frames(_), Pixel::FrameOffer(_)) => {}
            _ => return Err(Error::Invalid),
        }
        self.write(file, record, false)
    }
    pub fn read(&mut self, file: File) -> Result<(), Error> {
        let count = match file {
            File::Main | File::Events(_) => 48,
            #[cfg(feature = "experimental-pixel-pull")]
            File::PixelPull(_) if self.channel_ready => 96,
            _ => file.pixel_read().ok_or(Error::Invalid)?.1,
        };
        let f = self.ready(file, Operation::Read)?;
        if f.ack.is_some() {
            return Err(Error::Busy);
        }
        let tag = self.pipe.read(f.fid, 0, count)?;
        self.track(tag, file, Operation::Read, count, false);
        Ok(())
    }
    pub fn pin(&mut self) -> Result<(), Error> {
        let fid = self.ready(File::Keymap, Operation::Pin)?.fid;
        let tag = self.pipe.read(fid, 0, 16)?;
        self.track(tag, File::Keymap, Operation::Pin, 16, false);
        Ok(())
    }
    pub fn chunk(&mut self, generation: u32, index: u32) -> Result<(), Error> {
        let f = self.ready(File::Keymap, Operation::Chunk)?;
        let (pinned, length) = f.pin.ok_or(Error::Invalid)?;
        if pinned != generation || index >= length {
            return Err(Error::Invalid);
        }
        let n = f.unit.min(length - index).min(1024);
        let tag = self
            .pipe
            .read(f.fid, (u64::from(generation) << 32) | u64::from(index), n)?;
        self.track(tag, File::Keymap, Operation::Chunk, n, false);
        Ok(())
    }

    /// Drain until None. An invalid peer reply ends use of this connection.
    pub fn take(&mut self) -> Result<Option<(File, ResultData)>, Error> {
        if self.failed {
            return Err(Error::BadReply);
        }
        while let Some((tag, reply)) = self.pipe.take_reply() {
            self.failed = true;
            let p = self.pending.remove(&tag).ok_or(Error::BadReply)?;
            let value = self.finish(p, reply)?;
            self.failed = false;
            if let Some(result) = value {
                return Ok(Some((p.file, result)));
            }
        }
        Ok(None)
    }

    fn finish(&mut self, p: Pending, reply: Reply) -> Result<Option<ResultData>, Error> {
        use Operation::*;
        let file = p.file;
        let f = self.files.get_mut(&file).ok_or(Error::BadReply)?;
        let value = match (p.op, reply) {
            (op, Reply::Error(e)) => {
                if p.create && self.outstanding.take().is_none() {
                    return Err(Error::BadReply);
                }
                if matches!(op, Pin | Chunk) {
                    f.pin = None
                }
                if matches!(op, Walk | Clunk) {
                    self.files.remove(&file);
                }
                ResultData::Refused(op, e)
            }
            (Walk, Reply::Walk(qids)) => {
                let Some((last, dirs)) = qids.split_last() else {
                    return Err(Error::BadReply);
                };
                if dirs.iter().any(|q| q.kind != QidKind::Directory) {
                    return Err(Error::BadReply);
                }
                if qids.len() < file.names() && last.kind == QidKind::Directory {
                    // A window may retire after discovery. The pipeline has
                    // already released the provisional fid.
                    self.files.remove(&file);
                    return Ok(Some(ResultData::PartialWalk { walked: qids.len() }));
                }
                if qids.len() != file.names() || last.kind != QidKind::File {
                    return Err(Error::BadReply);
                }
                let tag = self.pipe.lopen(f.fid, file.mode())?;
                self.track(tag, file, Open, 0, false);
                return Ok(None);
            }
            (Open, Reply::Lopen { qid, iounit }) if qid.kind == QidKind::File => {
                let limit = self.pipe.msize() - 24;
                f.unit = if iounit == 0 {
                    limit
                } else {
                    iounit.min(limit)
                };
                if f.unit
                    < match file {
                        #[cfg(feature = "experimental-pixel-pull")]
                        File::PixelPull(_) => 128,
                        File::Keymap => 16,
                        File::Label(_) => 1,
                        _ => file.pixel_read().map_or(48, |(_, n)| n),
                    }
                {
                    return Err(Error::BadReply);
                }
                ResultData::Opened
            }
            (Clunk, Reply::Clunk) => {
                self.files.remove(&file);
                ResultData::Closed
            }
            (Write, Reply::Write(n)) if n == p.count => {
                f.ack = None;
                ResultData::Written
            }
            #[cfg(feature = "experimental-pixel-pull")]
            (Read, Reply::Read(data)) if matches!(file, File::PixelPull(_)) => {
                if !matches!(data.len(), 88 | 96) {
                    return Err(Error::BadReply);
                }
                ResultData::Pixel(data)
            }
            (Read, Reply::Read(data)) if file.pixel_read().is_some() => {
                let (family, _) = file.pixel_read().ok_or(Error::BadReply)?;
                let serial = if self.pixels.v2() && matches!(file, File::PixelRing(_)) {
                    match v2::Record::decode(Role::Application, family, &data) {
                        Ok(v2::Record::RingGranted(g)) => g.sequence,
                        Ok(v2::Record::RingReady(g)) => g.sequence,
                        Ok(v2::Record::RingClosed(g)) => g.sequence,
                        Ok(v2::Record::RingRefused(g)) => g.sequence,
                        _ => return Err(Error::BadReply),
                    }
                } else {
                    let record = Pixel::decode(Role::Application, family, &data)
                        .map_err(|_| Error::BadReply)?;
                    match record {
                        Pixel::Channel(c) if f.last == 0 => {
                            #[cfg(feature = "experimental-pixel-pull")]
                            if self.pixels.pull() {
                                self.pull_channel = Some(*c);
                            }
                            self.channel_generation = c.epochs.channel_generation;
                            c.serial
                        }
                        Pixel::ChannelReady(c)
                            if f.last != 0
                                && !self.channel_ready
                                && c.channel_generation == self.channel_generation =>
                        {
                            self.channel_ready = true;
                            c.serial
                        }
                        Pixel::ChannelClosed(c)
                            if f.last != 0 && c.channel_generation == self.channel_generation =>
                        {
                            self.channel_ready = false;
                            f.ended = true;
                            c.serial
                        }
                        Pixel::RingGranted(g) => g.sequence,
                        Pixel::RingReady(g) => g.sequence,
                        Pixel::RingClosed(g) => g.sequence,
                        Pixel::RingRefused(g) => g.sequence,
                        Pixel::Outcome(r) => r.serial,
                        Pixel::Released(r) => r.serial,
                        Pixel::Presented(r) => r.serial,
                        _ => return Err(Error::BadReply),
                    }
                };
                if serial <= f.last {
                    return Err(Error::BadReply);
                }
                if file == File::PixelChannel {
                    if serial <= self.channel_serial {
                        return Err(Error::BadReply);
                    }
                    self.channel_serial = serial;
                }
                f.last = serial;
                ResultData::Pixel(data)
            }
            (Read, Reply::Read(data)) => {
                let stream = if file == File::Main {
                    Stream::Answer
                } else {
                    Stream::Event
                };
                let record = Record::decode(stream, &data).map_err(|_| Error::BadReply)?;
                if record.serial <= f.last {
                    return Err(Error::BadReply);
                }
                f.last = record.serial;
                match record.body {
                    Body::Created { request, .. } | Body::Refused { request, .. } => {
                        if self.outstanding.take() != Some(request) {
                            return Err(Error::BadReply);
                        }
                    }
                    Body::Event { event, .. } => {
                        #[cfg(feature = "experimental-pixel-pull")]
                        if let Event::Configure {
                            width,
                            height,
                            scale,
                        } = event
                        {
                            f.configure = Some((record.serial, width, height, scale));
                        }
                        f.ack = event.needs_ack().then_some(record.serial);
                        f.ended = matches!(event, Event::End { .. });
                    }
                    Body::Retired { .. } => {}
                    _ => return Err(Error::BadReply),
                }
                ResultData::Record(record)
            }
            (Pin, Reply::Read(b)) if b.len() == 16 => {
                let word = |i: usize| u32::from_le_bytes(b[i..i + 4].try_into().unwrap());
                let (generation, length) = (word(0), word(8));
                if generation == 0 || word(4) != 1 || word(12) != 0 {
                    return Err(Error::BadReply);
                }
                f.pin = Some((generation, length));
                ResultData::Pinned { generation, length }
            }
            (Chunk, Reply::Read(data)) if !data.is_empty() && data.len() <= p.count as usize => {
                let (generation, _) = f.pin.ok_or(Error::BadReply)?;
                ResultData::Chunk { generation, data }
            }
            _ => return Err(Error::BadReply),
        };
        Ok(Some(value))
    }
}
