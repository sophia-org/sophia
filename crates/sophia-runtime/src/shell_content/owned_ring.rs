//! Owned-ring source custody. The export owns wire identity and authorization.
use super::{IsbValidationFailure, OwnedRingSourceReservation};
use sophia_shared_memory::{MAX_READ_BYTES, SourceLayout, SourceReader, SourceRole};
use std::fs::File;
use std::io;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

const HEADER: u64 = sophia_protocol::shell_files::OWNED_RING_HEADER_BYTES;
const MAX_SLOTS: usize = 4;
const MAX_PIXELS: usize = sophia_protocol::shell_files::OWNED_RING_MAX_CAPACITY_BYTES as usize;

/// Fixed slot layout: a little-endian u64 generation at each slot's
/// start, 4096 header bytes, then pixel capacity padded to 4096 bytes.
/// Each offer copies only its declared tightly packed resource extent.
/// Layout is specified by protocol/sophia-owned-ring-v1.kdl; the SDK computes it.
#[derive(Clone, Copy, Debug)]
pub struct OwnedRingGeometry {
    slots: usize,
    pixels: usize,
    layout: SourceLayout,
}
impl OwnedRingGeometry {
    pub fn new(slots: usize, pixels: usize) -> io::Result<Self> {
        let layout = SourceLayout::new(SourceRole::ShellR10, slots, pixels, MAX_PIXELS)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "owned ring geometry"))?;
        Ok(Self {
            slots,
            pixels,
            layout,
        })
    }
    pub fn source_bytes(self) -> usize {
        self.layout.source_bytes()
    }
    pub fn pixel_bytes(self) -> usize {
        self.pixels
    }
    pub const fn slot_count(self) -> usize {
        self.slots
    }
    pub fn slot_extent(self) -> usize {
        self.layout.slot_extent()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct OwnedSlotIdentity {
    pub offer: u64,
    pub slot: usize,
    pub generation: u64,
}

struct PendingSlot {
    identity: OwnedSlotIdentity,
    finished: Arc<AtomicBool>,
}
#[derive(Default)]
struct Slot {
    generation: u64,
    pending: Option<PendingSlot>,
}

struct RingSource {
    // Close the fd before returning its charge (struct fields drop in order).
    reader: SourceReader,
    reservation: OwnedRingSourceReservation,
    identity: Arc<()>,
}

/// In-process identity only. Retaining this token does not keep a source FD or
/// its byte charge alive, and cannot grant transport authority.
#[derive(Clone, Debug)]
pub(crate) struct OwnedRingBinding(Arc<()>);

/// One bounded source owner. Admission consumes a Session reservation for the
/// complete source extent, separate from every accepted destination.
/// All offers belong to this object; the export binds connection/ring identity
/// and qualifies shmem with seals before admission. This reader alone provides
/// neither backing qualification nor a syscall-duration bound.
pub struct OwnedRing {
    source: Arc<RingSource>,
    geometry: OwnedRingGeometry,
    slots: [Slot; MAX_SLOTS],
    greatest_offer: u64,
}

impl OwnedRing {
    pub fn admit(source: File, reservation: OwnedRingSourceReservation) -> io::Result<Self> {
        let geometry = reservation.geometry();
        // A refused source is closed by the import, before the charge returns.
        let reader = SourceReader::import_r10(source.into(), geometry.layout).map_err(|_| {
            io::Error::new(io::ErrorKind::InvalidInput, "owned ring source or extent")
        })?;
        let source = RingSource {
            reader,
            reservation,
            identity: Arc::new(()),
        };
        Ok(Self {
            source: Arc::new(source),
            geometry,
            slots: std::array::from_fn(|_| Slot::default()),
            greatest_offer: 0,
        })
    }

    pub fn grant(&self) -> sophia_protocol::ContentGrant {
        self.source.reservation.grant()
    }

    pub(crate) fn binding(&self) -> OwnedRingBinding {
        OwnedRingBinding(self.source.identity.clone())
    }

    pub(crate) fn geometry(&self) -> OwnedRingGeometry {
        self.geometry
    }

    pub(crate) fn is_charged_to(&self, used: &Arc<std::sync::atomic::AtomicU64>) -> bool {
        self.source.reservation.is_charged_to(used)
    }

    /// The caller must already hold destination, worker and terminal journal
    /// credits. A slot remains busy until both its read ended and its release
    /// was committed to the live journal. Failed offers do not consume identity.
    pub fn offer(
        &mut self,
        identity: OwnedSlotIdentity,
        pixels: usize,
    ) -> io::Result<OwnedRingRead> {
        if pixels == 0 || !pixels.is_multiple_of(4) || pixels > self.geometry.pixels {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "slot payload extent",
            ));
        }
        self.check_offer(identity)?;
        let slot = &mut self.slots[identity.slot];
        let finished = Arc::new(AtomicBool::new(false));
        slot.generation = identity.generation;
        slot.pending = Some(PendingSlot {
            identity,
            finished: finished.clone(),
        });
        self.greatest_offer = identity.offer;
        Ok(OwnedRingRead {
            source: self.source.clone(),
            geometry: self.geometry,
            pixels,
            identity,
            finished,
        })
    }

    pub(crate) fn check_offer(&self, identity: OwnedSlotIdentity) -> io::Result<()> {
        if identity.slot >= self.geometry.slots
            || identity.offer <= self.greatest_offer
            || identity.generation == 0
            || !identity.generation.is_multiple_of(2)
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "owned ring offer",
            ));
        }
        let slot = &self.slots[identity.slot];
        if slot.pending.is_some() || identity.generation <= slot.generation {
            return Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                "slot busy or stale generation",
            ));
        }
        Ok(())
    }

    /// Repeated polling retains the same obligation under journal backpressure.
    /// Read completion is not pixel acceptance, presentation or ResourceReleased.
    pub fn pending_release(&self, slot: usize) -> Option<OwnedSlotIdentity> {
        let pending = self.slots.get(slot)?.pending.as_ref()?;
        pending
            .finished
            .load(Ordering::Acquire)
            .then_some(pending.identity)
    }

    /// Call only after recording this exact slot release. Never clear a pending
    /// source read because the resource was cancelled, expired or disconnected.
    pub fn confirm_release(&mut self, identity: OwnedSlotIdentity) -> bool {
        if self.pending_release(identity.slot) != Some(identity) {
            return false;
        }
        self.slots[identity.slot].pending = None;
        true
    }

    pub fn outstanding(&self) -> usize {
        self.slots
            .iter()
            .filter(|slot| slot.pending.is_some())
            .count()
    }
}

/// Non-cloneable worker source. Dropping it proves no future reads through this
/// ticket, including refused submissions and cancellation before the first read.
/// An in-flight ticket independently retains the fd if its connection dies.
pub struct OwnedRingRead {
    source: Arc<RingSource>,
    geometry: OwnedRingGeometry,
    pixels: usize,
    identity: OwnedSlotIdentity,
    finished: Arc<AtomicBool>,
}
impl Drop for OwnedRingRead {
    fn drop(&mut self) {
        self.finished.store(true, Ordering::Release);
    }
}
impl OwnedRingRead {
    pub(crate) fn matches(&self, binding: &OwnedRingBinding, identity: OwnedSlotIdentity) -> bool {
        Arc::ptr_eq(&self.source.identity, &binding.0) && self.identity == identity
    }

    pub(crate) fn pixel_bytes(&self) -> usize {
        self.pixels
    }

    pub(crate) fn copy(
        self,
        check: impl Fn() -> Result<(), IsbValidationFailure>,
    ) -> Result<Box<[u8]>, IsbValidationFailure> {
        check()?;
        let read = |offset, bytes: &mut [u8]| {
            let read = self.source.reader.read_at(offset, bytes);
            read.map_err(|_| IsbValidationFailure::SizeMismatch)
        };
        let offset = (self.identity.slot * self.geometry.slot_extent()) as u64;
        let generation = || {
            let mut bytes = [0; 8];
            read(offset, &mut bytes)?;
            if u64::from_le_bytes(bytes) != self.identity.generation {
                return Err(IsbValidationFailure::GenerationChanged);
            }
            Ok(())
        };
        generation()?;
        check()?;
        let mut bytes = Vec::new();
        bytes
            .try_reserve_exact(self.pixels)
            .map_err(|_| IsbValidationFailure::Malformed)?;
        bytes.resize(self.pixels, 0);
        // Ascending units, each read once: a short read, EINTR or an error
        // rejects the offer. The second generation check covers all of them.
        let mut at = offset + HEADER;
        for unit in bytes.chunks_mut(MAX_READ_BYTES) {
            check()?;
            read(at, unit)?;
            at += unit.len() as u64;
        }
        check()?;
        generation()?;
        check()?;
        // Equal producer-controlled words do not authenticate hostile pixels.
        // Only this owned result is subsequently scanned and given to consumers.
        Ok(bytes.into_boxed_slice())
    }
}
