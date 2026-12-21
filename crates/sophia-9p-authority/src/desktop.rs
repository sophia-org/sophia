//! Disposable desktop trial. The owner holds its authorization lock during
//! each turn. Input and pixel reads travel on separately admitted streams.
use std::io;
use std::os::unix::net::UnixStream;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::driver::Outcome;
use sophia_9p::{ConnectionId, Errno, Limits, ReadOutcome, unix::Server};
use sophia_protocol::InputEventKind;

mod files;

pub const MAX_BYTES: usize = 32 * 1024 * 1024;

#[derive(Clone, Copy, Eq, PartialEq)]
enum Role {
    Input,
    Frames,
}

impl Role {
    fn name(self) -> &'static [u8] {
        match self {
            Self::Input => b"input-v1",
            Self::Frames => b"frames-v1",
        }
    }
}

#[derive(Default)]
struct Peer {
    connection: Option<ConnectionId>,
    attached: bool,
    opened: bool,
}

/// Only the owner names a completed, ordinary, unprotected output.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct View {
    pub topology: u64,
    pub scene: u64,
    pub output: u64,
}

impl View {
    fn valid(self) -> bool {
        self.topology != 0 && self.scene != 0 && self.output != 0
    }
}

/// Suppress formatting because requests can contain typed input.
#[derive(Clone, Copy)]
pub struct Request {
    pub view: View,
    pub kind: InputEventKind,
    pub x: i32,
    pub y: i32,
}

impl Request {
    fn parse(bytes: &[u8]) -> Result<Self, Errno> {
        let (
            [
                [kind, pressed, 0, 0],
                code,
                t0,
                t1,
                s0,
                s1,
                o0,
                o1,
                x,
                y,
                h,
                v,
            ],
            [],
        ) = bytes.as_chunks::<4>()
        else {
            return Err(Errno::EINVAL);
        };
        let wide =
            |lo, hi| u64::from(u32::from_le_bytes(lo)) | u64::from(u32::from_le_bytes(hi)) << 32;
        let view = View {
            topology: wide(*t0, *t1),
            scene: wide(*s0, *s1),
            output: wide(*o0, *o1),
        };
        let [x, y, h, v] = [*x, *y, *h, *v].map(i32::from_le_bytes);
        if !view.valid() || *pressed > 1 || (*kind != 4 && (h != 0 || v != 0)) {
            return Err(Errno::EINVAL);
        }
        let pressed = *pressed == 1;
        let code = u32::from_le_bytes(*code);
        let kind = match (*kind, code, pressed) {
            (1, 119, _) => return Err(Errno::EACCES),
            (1, 1..=767, _) if x == 0 && y == 0 => InputEventKind::Key {
                keycode: code,
                pressed,
            },
            (2, 272..=276, _) => InputEventKind::PointerButton {
                button: code,
                pressed,
            },
            (3, 0, false) => InputEventKind::PointerMotion,
            (4, 0, false) if matches!((h, v), (0, -120 | 120) | (-120 | 120, 0)) => {
                InputEventKind::PointerAxis {
                    horizontal_v120: h,
                    vertical_v120: v,
                }
            }
            _ => return Err(Errno::EINVAL),
        };
        Ok(Self { view, kind, x, y })
    }
}

/// Tightly packed XR24. Never share a producer's mutable buffer or padding.
pub struct Frame {
    pub view: View,
    pub width: u32,
    pub height: u32,
    pub pixels: Arc<Vec<u8>>,
}

struct Image {
    serial: u32,
    frame: Frame,
}

impl Image {
    fn header(&self) -> Vec<u8> {
        let mut b = Vec::with_capacity(48);
        let f = &self.frame;
        for n in [f.view.topology, f.view.scene, f.view.output] {
            b.extend(n.to_le_bytes());
        }
        for n in [self.serial, f.width, f.height, f.width * 4] {
            b.extend(n.to_le_bytes());
        }
        b.extend(b"XR24");
        b.extend([0; 4]);
        b
    }
}

enum Cell {
    Idle,
    Submitted(Request, Instant),
    Done(Outcome),
}

struct Files {
    lease: u64,
    expires: Instant,
    ended: bool,
    input: Peer,
    frames: Peer,
    sequence: u64,
    cell: Cell,
    topology: u64,
    serial: u32,
    latest: Option<Arc<Image>>,
    pinned: Option<Arc<Image>>,
}

impl Files {
    fn live(&self) -> bool {
        !self.ended && Instant::now() < self.expires
    }

    fn submit(&mut self, bytes: &[u8]) -> Result<(), Errno> {
        let request = Request::parse(bytes)?;
        if !matches!(self.cell, Cell::Idle) {
            return Err(Errno::EAGAIN);
        }
        self.sequence = self.sequence.checked_add(1).ok_or(Errno::EIO)?;
        self.cell = Cell::Submitted(request, Instant::now() + Duration::from_secs(2));
        Ok(())
    }

    fn result(&mut self) -> ReadOutcome {
        match self.cell {
            Cell::Idle => ReadOutcome::Ready(Vec::new()),
            Cell::Submitted(..) => ReadOutcome::Pending,
            Cell::Done(result) => {
                self.cell = Cell::Idle;
                ReadOutcome::Ready(result.encode(self.sequence))
            }
        }
    }

    fn pixels(&mut self, offset: u64, count: u32) -> Result<ReadOutcome, Errno> {
        if offset == 0 {
            if count != 48 {
                return Err(Errno::EINVAL);
            }
            let image = self.latest.as_ref().ok_or(Errno::EAGAIN)?;
            self.pinned = Some(Arc::clone(image));
            return Ok(ReadOutcome::Ready(image.header()));
        }
        if !(1..=4096).contains(&count) {
            return Err(Errno::EINVAL);
        }
        let image = self
            .pinned
            .as_ref()
            .filter(|i| u64::from(i.serial) == offset >> 32)
            .ok_or(Errno::ESTALE)?;
        let start = (offset & 0xffff_ffff) as usize;
        let bytes = image.frame.pixels.get(start..).ok_or(Errno::EINVAL)?;
        Ok(ReadOutcome::Ready(
            bytes[..bytes.len().min(count as usize)].to_vec(),
        ))
    }

    fn resync(&mut self, topology: u64) {
        self.topology = topology;
        self.pinned = None;
        self.latest = None;
        if matches!(self.cell, Cell::Submitted(..)) {
            self.cell = Cell::Done(Outcome::EpochChanged);
        }
    }
}

/// One owner, one lease. There is no reconnect or listener.
pub struct Service(Server<Files>);

impl Service {
    pub fn new(
        lease: u64,
        expires: Instant,
        topology: u64,
        input: Option<UnixStream>,
        frames: Option<UnixStream>,
    ) -> io::Result<Self> {
        if !(1..=u64::MAX >> 2).contains(&lease)
            || topology == 0
            || expires <= Instant::now()
            || (input.is_none() && frames.is_none())
        {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let files = Files {
            lease,
            expires,
            topology,
            ended: false,
            sequence: 0,
            serial: 0,
            cell: Cell::Idle,
            latest: None,
            pinned: None,
            input: Peer::default(),
            frames: Peer::default(),
        };
        let limits = Limits::new(8192, 1024, 4, 4, 32768, 2).expect("fixed desktop limits");
        let mut server = Server::new(files, limits)?;
        if let Some(stream) = input {
            let id = server.adopt(stream).map_err(|e| e.error)?;
            server.export_mut().input.connection = Some(id);
        }
        if let Some(stream) = frames {
            let id = server.adopt(stream).map_err(|e| e.error)?;
            server.export_mut().frames.connection = Some(id);
        }
        Ok(Self(server))
    }

    /// Advance before any work on the new topology. Drop the prior image
    /// even when no replacement is ready yet.
    pub fn resync(&mut self, topology: u64) -> io::Result<()> {
        let f = self.0.export_mut();
        if topology <= f.topology {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        f.resync(topology);
        Ok(())
    }

    pub fn publish(&mut self, frame: Frame) -> io::Result<()> {
        let f = self.0.export_mut();
        if !f.live() || f.frames.connection.is_none() {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        if !frame.view.valid()
            || frame.view.topology != f.topology
            || frame.width == 0
            || frame.height == 0
            || frame.pixels.len() > MAX_BYTES
            || frame
                .width
                .checked_mul(frame.height)
                .and_then(|n| n.checked_mul(4))
                != Some(frame.pixels.len() as u32)
        {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        f.serial = f
            .serial
            .checked_add(1)
            .ok_or_else(|| io::Error::other("frame serial exhausted"))?;
        f.latest = Some(Arc::new(Image {
            serial: f.serial,
            frame,
        }));
        Ok(())
    }

    pub fn pump(&mut self) -> io::Result<()> {
        self.0.turn(Some(Duration::ZERO))?;
        self.0.flush()?;
        if !self.0.export().live() {
            return Err(io::ErrorKind::ConnectionAborted.into());
        }
        Ok(())
    }

    /// Resolve the request against the owner's current scene and commit
    /// once. The owner must handle physical takeover before entering.
    pub fn commit(
        &mut self,
        apply: impl FnOnce(Request, u64) -> Outcome,
    ) -> Option<(u64, Outcome)> {
        let f = self.0.export_mut();
        let Cell::Submitted(request, deadline) = f.cell else {
            return None;
        };
        let outcome = if !f.live() {
            Outcome::GrantEnded
        } else if request.view.topology != f.topology {
            Outcome::EpochChanged
        } else if Instant::now() >= deadline {
            Outcome::Expired
        } else {
            apply(request, f.sequence)
        };
        f.cell = Cell::Done(outcome);
        Some((f.sequence, outcome))
    }
}
