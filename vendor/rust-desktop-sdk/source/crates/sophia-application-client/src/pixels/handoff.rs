//! Two rings share a window's frame numbers and receipt stream. The owner
//! serializes each file, keeps at most two ring records per window, and drops
//! every object on revocation, channel loss or an ambiguous write.
use super::*;
use sophia_shared_memory::ApplicationWriter;
use sophia_shell_protocol::pixel_ring::{
    Epochs, RingClosedReason, RingRef, RingRefusedReason, RingReturn,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Phase {
    Ready,
    Stopped,
    Returning,
    Receipts,
}

impl Request {
    fn version(&self) -> Version {
        match self.record {
            RequestRecord::V1(_) => Version::V1,
            RequestRecord::V2(_) => Version::AcceptStallAndSessionLossV2,
        }
    }
}

impl Producer {
    fn precedes(&self, next: &Self) -> bool {
        let a = self.ring.grant;
        let b = next.ring.grant;
        self.ring.request.window == next.ring.request.window
            && self.ring.request.version() == next.ring.request.version()
            && a.epochs == b.epochs
            && a.request < b.request
            && a.ring.id != b.ring.id
            && a.ring.generation != b.ring.generation
    }

    /// Switch only on the successor's Ready, before drawing. A refused
    /// replacement never gets here and leaves the original usable.
    pub fn replace_by(&mut self, next: &mut Self) -> Result<()> {
        if !self.precedes(next)
            || self.phase != Phase::Ready
            || next.phase != Phase::Ready
            // A returned mapping can carry an older floor from this window.
            // Only an unused incarnation can take the current stream over.
            || next.started
            || next.last_frame > self.last_frame
            || next.last_serial > self.last_serial
            || next.sequence <= self.sequence
        {
            return Err(Error::Stale);
        }
        self.phase = Phase::Stopped;
        self.sequence = next.sequence;
        next.started = true;
        next.last_frame = self.last_frame;
        next.last_serial = self.last_serial;
        Ok(())
    }

    /// While an old ring owes receipts, deliver the window's frames here
    /// in order. Each receipt can belong to only one ring. Both retain
    /// the high-water mark even if a later read belongs to the other ring.
    pub fn receipt_pair(&mut self, next: &mut Self, bytes: &[u8]) -> Result<Receipt> {
        if self.phase == Phase::Ready
            || !self.precedes(next)
            || self.last_serial != next.last_serial
        {
            return Err(Error::Stale);
        }
        match next.receipt(bytes) {
            Err(Error::Stale) => {
                let result = self.receipt(bytes)?;
                next.last_serial = self.last_serial;
                Ok(result)
            }
            Ok(result) => {
                self.last_serial = next.last_serial;
                Ok(result)
            }
            Err(e) => Err(e),
        }
    }

    /// Stop all writes before sending this record. Retry the identical
    /// bytes on a temporary refusal. Keep reading the old frame stream.
    pub fn begin_return(&mut self) -> Result<Vec<u8>> {
        if !matches!(self.phase, Phase::Ready | Phase::Stopped) {
            return Err(Error::Stale);
        }
        let g = self.ring.grant;
        let control = RingReturn {
            epochs: g.epochs,
            ring: g.ring,
        };
        let bytes = match self.ring.request.version() {
            #[cfg(feature = "experimental-pixel-pull")]
            Version::Pull => return Err(Error::Invalid),
            Version::V1 => Checked::new(APP, control).map(|r| r.encode()),
            Version::AcceptStallAndSessionLossV2 => {
                v2::Checked::new(APP, control).map(|r| r.encode())
            }
        }
        .map_err(|_| Error::Invalid)?;
        self.phase = Phase::Returning;
        Ok(bytes)
    }

    /// For external storage, keep the same exclusive mapping. Supply
    /// RingClosed reason 1 only. Drop the mapping on any revocation.
    pub fn finish_return(&mut self, bytes: &[u8]) -> Result<Returned> {
        self.finish(bytes, ())
    }

    fn finish<M>(&mut self, bytes: &[u8], memory: M) -> Result<Returned<M>> {
        let version = self.ring.request.version();
        let close = match version {
            #[cfg(feature = "experimental-pixel-pull")]
            Version::Pull => return Err(Error::Invalid),
            Version::V1 => {
                let Record::RingClosed(r) = decode(Family::Event, bytes)? else {
                    return Err(Error::Invalid);
                };
                *r
            }
            Version::AcceptStallAndSessionLossV2 => {
                let v2::Record::RingClosed(r) =
                    v2::Record::decode(APP, Family::Event, bytes).map_err(|_| Error::Invalid)?
                else {
                    return Err(Error::Invalid);
                };
                *r
            }
        };
        let g = self.ring.grant;
        if self.phase != Phase::Returning
            || close.epochs != g.epochs
            || close.ring != g.ring
            || close.sequence <= self.sequence
            || close.reason != RingClosedReason::Returned
        {
            return Err(Error::Stale);
        }
        self.phase = Phase::Receipts;
        self.sequence = close.sequence;
        Ok(Returned {
            memory: Some(memory),
            version,
            epochs: g.epochs,
            ring: g.ring,
            geometry: g.geometry,
            generations: self.slots.map(|slot| slot.generation),
            window: self.ring.request.window,
            request: g.request,
            sequence: close.sequence,
            last_frame: self.last_frame,
            last_serial: self.last_serial,
        })
    }
}

/// One returned source on one live connection. No writer is exposed
/// between RingReturn and the new RingReady. Drop if the old disclosure
/// domain is inappropriate for the new pixels.
pub struct Returned<M = ()> {
    memory: Option<M>,
    version: Version,
    epochs: Epochs,
    ring: RingRef,
    geometry: RingGeometry,
    generations: [u64; 4],
    window: u64,
    request: u64,
    sequence: u64,
    last_frame: u64,
    last_serial: u64,
}

/// Exclusive claim. No handle, second mapping or RingMapped on this path.
pub struct Claim<M = ()> {
    kept: Returned<M>,
    request: Request,
    grant: Option<v2::RingGranted>,
}

fn discard(version: Version, epochs: Epochs, ring: RingRef) -> Result<Vec<u8>> {
    let record = sophia_shell_protocol::pixel_ring::RingDiscard { epochs, ring };
    match version {
        #[cfg(feature = "experimental-pixel-pull")]
        Version::Pull => return Err(Error::Invalid),
        Version::V1 => Checked::new(APP, record).map(|r| r.encode()),
        Version::AcceptStallAndSessionLossV2 => v2::Checked::new(APP, record).map(|r| r.encode()),
    }
    .map_err(|_| Error::Invalid)
}

impl<M> Returned<M> {
    /// Give up this mapping. Retain the bytes for an exact retry.
    pub fn discard(self) -> Result<Vec<u8>> {
        self.memory.ok_or(Error::Busy)?;
        discard(self.version, self.epochs, self.ring)
    }
    /// Supply the live grant again. The new window's event and frame
    /// order belongs to its owner. Never transfer this token on reconnect.
    /// A local validation error preserves the mapping. On success the
    /// claim alone holds it, until activation or explicit rollback.
    pub fn claim(
        &mut self,
        live: &Grant,
        config: Configure,
        number: u64,
        wanted: u64,
    ) -> Result<Claim<M>> {
        if self.memory.is_none() {
            return Err(Error::Busy);
        }
        if live.1 != self.version
            || live.0.epochs != self.epochs
            || (config.window == self.window && number <= self.request)
        {
            return Err(Error::Stale);
        }
        if wanted > self.geometry.capacity
            || self.geometry.capacity > live.0.max_slot_bytes
            || self.geometry.slots > live.0.max_slots
        {
            return Err(Error::Invalid);
        }
        if self.generations.iter().any(|&n| n.checked_add(2).is_none()) {
            return Err(Error::Exhausted);
        }
        let mut request = live.request(config, number, self.geometry.slots)?;
        if wanted < request.expected.capacity {
            return Err(Error::Invalid);
        }
        let wire = RingRequest {
            epochs: self.epochs,
            request: number,
            target: config.window,
            geometry: RingGeometry {
                slots: self.geometry.slots,
                capacity: wanted,
            },
            format: PixelFormat::Bgra,
            returned: Some(self.ring),
        };
        request.record = match self.version {
            #[cfg(feature = "experimental-pixel-pull")]
            Version::Pull => return Err(Error::Invalid),
            Version::V1 => Checked::new(APP, wire).map(RequestRecord::V1),
            Version::AcceptStallAndSessionLossV2 => {
                v2::Checked::new(APP, wire).map(RequestRecord::V2)
            }
        }
        .map_err(|_| Error::Invalid)?;
        request.expected = self.geometry;
        if self.window == config.window {
            request.sequence = self.sequence;
        }
        Ok(Claim {
            kept: Returned {
                memory: self.memory.take(),
                ..*self
            },
            request,
            grant: None,
        })
    }
}

impl<M> Claim<M> {
    /// Send only before Ready. Keep reading until the terminal reply.
    pub fn discard_request(&self) -> Result<Vec<u8>> {
        discard(
            self.kept.version,
            self.kept.epochs,
            self.grant.ok_or(Error::Stale)?.ring,
        )
    }
    pub fn encode(&self) -> Vec<u8> {
        self.request.encode()
    }

    fn number(&self) -> u64 {
        match &self.request.record {
            RequestRecord::V1(r) => r.request,
            RequestRecord::V2(r) => r.request,
        }
    }

    pub fn granted(&mut self, bytes: &[u8]) -> Result<()> {
        let g = match self.kept.version {
            #[cfg(feature = "experimental-pixel-pull")]
            Version::Pull => return Err(Error::Invalid),
            Version::V1 => {
                let Record::RingGranted(r) = decode(Family::Event, bytes)? else {
                    return Err(Error::Invalid);
                };
                v2::RingGranted::from(*r)
            }
            Version::AcceptStallAndSessionLossV2 => {
                let v2::Record::RingGranted(r) =
                    v2::Record::decode(APP, Family::Event, bytes).map_err(|_| Error::Invalid)?
                else {
                    return Err(Error::Invalid);
                };
                if !meets_minimum(r.guarantees, COOPERATIVE_MINIMUM) {
                    return Err(Error::Invalid);
                }
                *r
            }
        };
        if self.grant.is_some()
            || !g.reused
            || g.epochs != self.kept.epochs
            || g.geometry != self.kept.geometry
            || g.format != PixelFormat::Bgra
            || g.request != self.number()
            || g.sequence <= self.request.sequence
            || g.ring.id == self.kept.ring.id
            || g.ring.generation == self.kept.ring.generation
        {
            return Err(Error::Stale);
        }
        self.grant = Some(g);
        Ok(())
    }

    /// A deadline returns the original memory. A failed Secure or
    /// cancellation destroys the token. No identity is minted on failure.
    pub fn refused(self, bytes: &[u8]) -> Result<Option<Returned<M>>> {
        let r = match self.kept.version {
            #[cfg(feature = "experimental-pixel-pull")]
            Version::Pull => return Err(Error::Invalid),
            Version::V1 => {
                let Record::RingRefused(r) = decode(Family::Event, bytes)? else {
                    return Err(Error::Invalid);
                };
                *r
            }
            Version::AcceptStallAndSessionLossV2 => {
                let v2::Record::RingRefused(r) =
                    v2::Record::decode(APP, Family::Event, bytes).map_err(|_| Error::Invalid)?
                else {
                    return Err(Error::Invalid);
                };
                *r
            }
        };
        if r.epochs != self.kept.epochs
            || r.request != self.number()
            || r.ring != self.grant.map(|g| g.ring)
            || r.sequence <= self.grant.map_or(self.request.sequence, |g| g.sequence)
        {
            return Err(Error::Stale);
        }
        use RingRefusedReason::{Deadline, LimitPermanent, LimitReached};
        Ok(match r.reason {
            Deadline => Some(self.kept),
            LimitReached | LimitPermanent if self.grant.is_none() => Some(self.kept),
            _ => None,
        })
    }

    fn activate(self, bytes: &[u8]) -> Result<(Producer, M)> {
        let grant = self.grant.ok_or(Error::Stale)?;
        let layout = self.kept.geometry.layout(APP).map_err(|_| Error::Invalid)?;
        let same = self.request.window == self.kept.window;
        let mut next = Mapped(Granted {
            grant,
            layout,
            request: self.request,
        })
        .ready(bytes)?;
        if same {
            next.last_frame = self.kept.last_frame;
            next.last_serial = self.kept.last_serial;
        }
        for (slot, generation) in next.slots.iter_mut().zip(self.kept.generations) {
            slot.generation = generation;
        }
        Ok((next, self.kept.memory.ok_or(Error::Busy)?))
    }
}

impl Claim {
    pub fn ready(self, bytes: &[u8]) -> Result<Producer> {
        self.activate(bytes).map(|(producer, ())| producer)
    }
}

impl Claim<ApplicationWriter> {
    pub fn ready(self, bytes: &[u8]) -> Result<Writer> {
        let (producer, memory) = self.activate(bytes)?;
        Ok(Writer { producer, memory })
    }
}

impl Writer {
    pub fn replace_by(&mut self, next: &mut Self) -> Result<()> {
        self.producer.replace_by(&mut next.producer)
    }
    pub fn begin_return(&mut self) -> Result<Vec<u8>> {
        self.producer.begin_return()
    }
    /// The first value retains only accounting for late frame records.
    pub fn finish_return(
        mut self,
        bytes: &[u8],
    ) -> Result<(Producer, Returned<ApplicationWriter>)> {
        let source = self.producer.finish(bytes, self.memory)?;
        Ok((self.producer, source))
    }
    pub fn receipt_with_previous(
        &mut self,
        previous: &mut Producer,
        bytes: &[u8],
    ) -> Result<Receipt> {
        previous.receipt_pair(&mut self.producer, bytes)
    }
    pub fn receipt_pair(&mut self, next: &mut Self, bytes: &[u8]) -> Result<Receipt> {
        self.producer.receipt_pair(&mut next.producer, bytes)
    }
}
