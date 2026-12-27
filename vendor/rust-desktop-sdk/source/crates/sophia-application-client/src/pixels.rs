//! Fresh application rings. One producer per window. The owner
//! supplies the admitted channel records, authenticated handle or checked
//! mapping, and deadlines.
//! No grant, authentication or host qualification is established here.
//! On channel loss or revocation drop the producer and stop touching its mapping.
use sophia_shell_protocol::pixel_ring::{
    Channel, Checked, Damage, Family, FrameOffer, OutcomeResult, PixelFormat, PresentedResult,
    Record, RingGeometry, RingLayout, RingMapped, RingRequest, Role, SlotUse, v2,
};
use std::sync::atomic::{AtomicU64, Ordering, fence};

const APP: Role = Role::Application;

/// Requires an approved launch and explicit consent to both risks.
/// This minimum says nothing about authority or host qualification.
pub const COOPERATIVE_MINIMUM: u64 = 0;

/// Apply the caller's minimum to a decoded guarantee word.
pub fn meets_minimum(reported: u64, required: u64) -> bool {
    reported & required == required
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Version {
    V1 = 1,
    AcceptStallAndSessionLossV2 = 2,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum Error {
    Invalid,
    Stale,
    Busy,
    Exhausted,
    Abandoned,
}
type Result<T> = std::result::Result<T, Error>;

fn decode(family: Family, bytes: &[u8]) -> Result<Record> {
    Record::decode(APP, family, bytes).map_err(|_| Error::Invalid)
}

/// Limits are ceilings, never a promise that a reservation will succeed.
pub struct Settings(Checked<Channel>, Version);

impl Settings {
    pub fn read(bytes: &[u8]) -> Result<Self> {
        match decode(Family::Channel, bytes)? {
            Record::Channel(c) => Ok(Self(c, Version::V1)),
            _ => Err(Error::Invalid),
        }
    }

    /// Use only on a connection explicitly opened for v2. The caller
    /// accepts that this producer can stall the desktop or end the desktop
    /// session. This grants no authority and is never a fallback.
    pub fn accept_stall_and_session_loss_v2(bytes: &[u8]) -> Result<Self> {
        let Self(channel, _) = Self::read(bytes)?;
        Ok(Self(channel, Version::AcceptStallAndSessionLossV2))
    }

    pub fn channel(&self) -> &Channel {
        &self.0
    }

    /// Send once on the checked channel, without a handle. No shell or lock role.
    pub fn hello(&self) -> [u8; 40] {
        let mut b = [0; 40];
        b[0] = 40;
        b[4] = self.1 as u8;
        b[6] = 1;
        b[8] = 3;
        b[16..24].copy_from_slice(&self.0.epochs.connection_epoch.to_le_bytes());
        b[24..32].copy_from_slice(&self.0.epochs.channel_generation.to_le_bytes());
        b
    }

    pub fn ready(self, bytes: &[u8]) -> Result<Grant> {
        let Record::ChannelReady(r) = decode(Family::Channel, bytes)? else {
            return Err(Error::Invalid);
        };
        if r.serial <= self.0.serial || r.channel_generation != self.0.epochs.channel_generation {
            return Err(Error::Stale);
        }
        Ok(Grant(self.0, self.1))
    }
}

pub struct Grant(Checked<Channel>, Version);

/// The event serial and size must come from the same live Configure.
#[derive(Clone, Copy, Debug)]
pub struct Configure {
    pub window: u64,
    pub serial: u64,
    pub width: u32,
    pub height: u32,
    pub scale: u32,
}

fn side(n: u32, scale: u32, max: u32) -> Result<u32> {
    if n == 0 || scale == 0 {
        return Err(Error::Invalid);
    }
    let size = ((u64::from(n) * u64::from(scale) + 60) / 120).max(1);
    if size > u64::from(max) {
        return Err(Error::Invalid);
    }
    Ok(size as u32)
}

pub struct Request {
    record: RequestRecord,
    expected: RingGeometry,
    window: u64,
    bounds: (u32, u32),
    configure: u64,
    width: u32,
    height: u32,
}

enum RequestRecord {
    V1(Checked<RingRequest>),
    V2(v2::Checked<RingRequest>),
}

impl Configure {
    fn checked_size(self, bounds: (u32, u32), capacity: u64) -> Result<(u32, u32, u64)> {
        if self.serial == 0 {
            return Err(Error::Invalid);
        }
        let width = side(self.width, self.scale, bounds.0)?;
        let height = side(self.height, self.scale, bounds.1)?;
        let bytes = (u64::from(width) * u64::from(height))
            .checked_mul(4)
            .filter(|&n| n <= capacity)
            .ok_or(Error::Invalid)?;
        Ok((width, height, bytes))
    }
}

impl Grant {
    /// Prefer two to four slots. Only the grant can reduce the preference.
    pub fn request(&self, config: Configure, request: u64, slots: u32) -> Result<Request> {
        self.build(config, request, slots, false)
    }

    /// Reserve the slot ceiling once to accommodate later Configures.
    /// The owner can still refuse the allocation.
    pub fn request_max(&self, config: Configure, request: u64, slots: u32) -> Result<Request> {
        self.build(config, request, slots, true)
    }

    fn build(&self, config: Configure, request: u64, slots: u32, maximum: bool) -> Result<Request> {
        let bounds = (self.0.max_width, self.0.max_height);
        let (width, height, bytes) = config.checked_size(bounds, self.0.max_slot_bytes)?;
        let capacity = if maximum {
            self.0.max_slot_bytes
        } else {
            bytes
        };
        let geometry = RingGeometry { slots, capacity };
        let request = RingRequest {
            epochs: self.0.epochs,
            request,
            target: config.window,
            geometry,
            format: PixelFormat::Bgra,
            returned: None,
        };
        let record = match self.1 {
            Version::V1 => Checked::new(APP, request).map(RequestRecord::V1),
            Version::AcceptStallAndSessionLossV2 => {
                v2::Checked::new(APP, request).map(RequestRecord::V2)
            }
        }
        .map_err(|_| Error::Invalid)?;
        let expected = RingGeometry {
            slots: slots.min(self.0.max_slots),
            capacity,
        };
        Ok(Request {
            record,
            expected,
            bounds,
            window: config.window,
            configure: config.serial,
            width,
            height,
        })
    }
}

impl Request {
    pub fn encode(&self) -> Vec<u8> {
        match &self.record {
            RequestRecord::V1(r) => r.encode(),
            RequestRecord::V2(r) => r.encode(),
        }
    }

    /// Hold an early source unopened. Match both records before mapping.
    pub fn bind(self, granted: &[u8], source: &[u8]) -> Result<Granted> {
        let (request, g, s) = match &self.record {
            RequestRecord::V1(request) => {
                let Record::RingGranted(g) = decode(Family::Event, granted)? else {
                    return Err(Error::Invalid);
                };
                let Record::RingSource(s) = decode(Family::Source, source)? else {
                    return Err(Error::Invalid);
                };
                (**request, v2::RingGranted::from(*g), *s)
            }
            RequestRecord::V2(request) => {
                let v2::Record::RingGranted(g) =
                    v2::Record::decode(APP, Family::Event, granted).map_err(|_| Error::Invalid)?
                else {
                    return Err(Error::Invalid);
                };
                let v2::Record::RingSource(s) =
                    v2::Record::decode(APP, Family::Source, source).map_err(|_| Error::Invalid)?
                else {
                    return Err(Error::Invalid);
                };
                if !meets_minimum(g.guarantees, COOPERATIVE_MINIMUM) {
                    return Err(Error::Invalid);
                }
                (**request, *g, *s)
            }
        };
        if g.epochs != request.epochs
            || g.request != request.request
            || g.geometry != self.expected
            || g.format != request.format
            || g.reused
            || s.epochs != g.epochs
            || s.ring != g.ring
            || s.geometry != g.geometry
        {
            return Err(Error::Stale);
        }
        let layout = g.geometry.layout(APP).map_err(|_| Error::Invalid)?;
        Ok(Granted {
            request: self,
            grant: g,
            layout,
        })
    }
}

pub struct Granted {
    request: Request,
    grant: v2::RingGranted,
    layout: RingLayout,
}

impl Granted {
    /// Exact guarantee word from the checked grant.
    pub fn guarantees(&self) -> u64 {
        self.grant.guarantees
    }

    pub fn layout(&self) -> RingLayout {
        self.layout
    }
    /// Call after mapping the exact wire extent and closing the received handle.
    pub fn mapped(self, source_bytes: u64) -> Result<(Mapped, Vec<u8>)> {
        if self.layout.source_bytes() != source_bytes {
            return Err(Error::Invalid);
        }
        let record = RingMapped {
            epochs: self.grant.epochs,
            ring: self.grant.ring,
        };
        let bytes = match &self.request.record {
            RequestRecord::V1(_) => Checked::new(APP, record).map(|r| r.encode()),
            RequestRecord::V2(_) => v2::Checked::new(APP, record).map(|r| r.encode()),
        }
        .map_err(|_| Error::Invalid)?;
        Ok((Mapped(self), bytes))
    }
}

pub struct Mapped(Granted);
impl Mapped {
    pub fn ready(self, bytes: &[u8]) -> Result<Producer> {
        let r = match &self.0.request.record {
            RequestRecord::V1(_) => {
                let Record::RingReady(r) = decode(Family::Event, bytes)? else {
                    return Err(Error::Invalid);
                };
                *r
            }
            RequestRecord::V2(_) => {
                let v2::Record::RingReady(r) =
                    v2::Record::decode(APP, Family::Event, bytes).map_err(|_| Error::Invalid)?
                else {
                    return Err(Error::Invalid);
                };
                *r
            }
        };
        let g = self.0.grant;
        if r.epochs != g.epochs
            || r.ring != g.ring
            || r.request != g.request
            || r.sequence <= g.sequence
        {
            return Err(Error::Stale);
        }
        Ok(Producer {
            ring: self.0,
            slots: [Slot::default(); 4],
            pending: [None; 6],
            last_frame: 0,
            last_serial: 0,
        })
    }
}

#[derive(Clone, Copy, Default)]
struct Slot {
    generation: u64,
    frame: Option<u64>,
    outcome: Option<OutcomeResult>,
}

/// The host adapter must supply the header and exact pixel extent of this
/// slot of the bound source. Never borrow the header's reserved bytes.
pub struct SlotView<'a> {
    pub offset: u64,
    pub word: &'a AtomicU64,
    pub pixels: &'a mut [u8],
}

pub struct Producer {
    ring: Granted,
    slots: [Slot; 4],
    // At most N + 2 presentation records, independent of the slot leases.
    pending: [Option<u64>; 6],
    last_frame: u64,
    last_serial: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Receipt {
    Outcome(u64, OutcomeResult),
    Released(SlotUse),
    Presented(u64, PresentedResult),
}

impl Producer {
    pub fn layout(&self) -> RingLayout {
        self.ring.layout
    }
    pub fn dimensions(&self) -> (u32, u32) {
        (self.ring.request.width, self.ring.request.height)
    }
    pub fn free(&self, slot: u32) -> bool {
        slot < self.ring.grant.geometry.slots && self.slots[slot as usize].frame.is_none()
    }

    /// Use a newer Configure of the same window for future offers. Existing
    /// leases and pending presentations keep their original identities.
    pub fn reconfigure(&mut self, config: Configure) -> Result<()> {
        let r = &mut self.ring.request;
        if config.window != r.window || config.serial <= r.configure {
            return Err(Error::Stale);
        }
        let (width, height, _) = config.checked_size(r.bounds, r.expected.capacity)?;
        r.configure = config.serial;
        r.width = width;
        r.height = height;
        Ok(())
    }

    /// Only for a definitive ESTALE reply to a new Offer write. No admission
    /// took place, so no Released can follow. Never use on EAGAIN, an Outcome,
    /// a retry of an admitted Offer or transport loss. Keep the spent generation.
    pub fn not_admitted(&mut self, slot: u32, frame: u64) -> Result<()> {
        if slot >= self.ring.grant.geometry.slots {
            return Err(Error::Invalid);
        }
        let state = &mut self.slots[slot as usize];
        if state.frame != Some(frame) || state.outcome.is_some() || frame != self.last_frame {
            return Err(Error::Stale);
        }
        state.frame = None;
        Ok(())
    }

    /// Fill only the current image, excluding unused slot capacity.
    /// Returning false abandons the generation.
    /// Keep the returned record unchanged for a retry. An admitted slot requires
    /// its exact Released. Drop the ring on ambiguous loss.
    pub fn draw(
        &mut self,
        slot: u32,
        frame: u64,
        view: SlotView<'_>,
        fill: impl FnOnce(&mut [u8]) -> bool,
    ) -> Result<Checked<FrameOffer>> {
        let g = self.ring.grant;
        let (width, height) = self.dimensions();
        if self
            .layout()
            .slot_offset(slot)
            .map_err(|_| Error::Invalid)?
            != view.offset
            || view.pixels.len() as u64 != g.geometry.capacity
            || frame <= self.last_frame
        {
            return Err(Error::Invalid);
        }
        if !self.free(slot) {
            return Err(Error::Busy);
        }
        let state = &mut self.slots[slot as usize];
        let generation = state.generation.checked_add(2).ok_or(Error::Exhausted)?;
        let offer = Checked::new(
            APP,
            FrameOffer {
                frame,
                configure: self.ring.request.configure,
                width,
                height,
                damage: Damage {
                    x: 0,
                    y: 0,
                    width,
                    height,
                },
                source: SlotUse {
                    ring: g.ring.id as u32,
                    slot,
                    generation,
                },
            },
        )
        .map_err(|_| Error::Invalid)?;
        // Reserve the generation even if drawing is abandoned or unwinds.
        state.generation = generation;
        view.word.store((generation - 1).to_le(), Ordering::Relaxed);
        fence(Ordering::SeqCst);
        let len = width as usize * height as usize * 4;
        if !fill(&mut view.pixels[..len]) {
            return Err(Error::Abandoned);
        }
        view.word.store(generation.to_le(), Ordering::Release);
        state.frame = Some(frame);
        self.last_frame = frame;
        Ok(offer)
    }

    /// Feed only this window's frames file, in order. A failed check makes
    /// no slot reusable. A later presentation can describe an earlier use.
    pub fn receipt(&mut self, bytes: &[u8]) -> Result<Receipt> {
        let (serial, result) = match decode(Family::Frames, bytes)? {
            Record::Outcome(o) if o.serial > self.last_serial => {
                let slot = self
                    .slots
                    .iter_mut()
                    .find(|s| s.frame == Some(o.frame) && s.outcome.is_none())
                    .ok_or(Error::Stale)?;
                slot.outcome = Some(o.result);
                (o.serial, Receipt::Outcome(o.frame, o.result))
            }
            Record::Released(r)
                if r.serial > self.last_serial
                    && u64::from(r.source.ring) == self.ring.grant.ring.id =>
            {
                let state = &mut self.slots[r.source.slot as usize];
                let frame = state.frame.ok_or(Error::Stale)?;
                if state.generation != r.source.generation || state.outcome.is_none() {
                    return Err(Error::Stale);
                }
                if state.outcome == Some(OutcomeResult::Accepted) {
                    *self.pending[..self.ring.grant.geometry.slots as usize + 2]
                        .iter_mut()
                        .find(|p| p.is_none())
                        .ok_or(Error::Busy)? = Some(frame);
                }
                state.frame = None;
                state.outcome = None;
                (r.serial, Receipt::Released(r.source))
            }
            Record::Presented(p) if p.serial > self.last_serial => {
                let place = self
                    .pending
                    .iter_mut()
                    .find(|f| **f == Some(p.frame))
                    .ok_or(Error::Stale)?;
                *place = None;
                (p.serial, Receipt::Presented(p.frame, p.result))
            }
            _ => return Err(Error::Stale),
        };
        self.last_serial = serial;
        Ok(result)
    }
}

mod writer;
pub use writer::{BindError, PendingWriter, SessionSource, Writer};
