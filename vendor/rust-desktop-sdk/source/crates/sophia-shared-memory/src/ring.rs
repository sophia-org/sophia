use crate::{Error, MAX_BYTES, MAX_SLOTS, Result, platform};
use std::sync::Arc;

const HEADER: usize = 4096;

#[derive(Debug, Copy, Clone, Eq, PartialEq)]
pub struct Layout {
    slots: usize,
    capacity: usize,
    stride: usize,
}

impl Layout {
    pub fn new(slots: usize, capacity: usize) -> Result<Self> {
        Self::bounded(slots, capacity, MAX_BYTES)
    }
    // Only SourceLayout may use a higher ceiling. Never pass such a layout
    // to the old producers or snapshot pools.
    pub(super) fn bounded(slots: usize, capacity: usize, ceiling: usize) -> Result<Self> {
        if !(1..=MAX_SLOTS).contains(&slots)
            || !(1..=ceiling).contains(&capacity)
            || !capacity.is_multiple_of(4)
        {
            return Err(Error::Invalid);
        }
        // Wire alignment stays 4096 even when VM pages are larger.
        Ok(Self {
            slots,
            capacity,
            stride: HEADER + capacity.next_multiple_of(HEADER),
        })
    }
    pub fn slots(self) -> usize {
        self.slots
    }
    pub fn capacity(self) -> usize {
        self.capacity
    }
    pub fn source_bytes(self) -> usize {
        self.slots * self.stride
    }
    fn offset(self, offer: Offer) -> Result<usize> {
        if offer.slot >= self.slots
            || offer.bytes == 0
            || offer.bytes > self.capacity
            || !offer.bytes.is_multiple_of(4)
            || offer.generation == 0
            || !offer.generation.is_multiple_of(2)
        {
            return Err(Error::Invalid);
        }
        Ok(self.stride * offer.slot)
    }
}

/// A passive value. Bind each ring to a distinct nonzero epoch in the caller.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Offer {
    pub epoch: u64,
    pub slot: usize,
    pub generation: u64,
    pub bytes: usize,
}

pub struct ProducerRing {
    source: platform::Writer,
    layout: Layout,
    epoch: u64,
    registered: bool,
    next: usize,
    generation: [u64; MAX_SLOTS],
    busy: [Option<Offer>; MAX_SLOTS],
}

impl ProducerRing {
    pub fn new(layout: Layout, epoch: u64) -> Result<Self> {
        if epoch == 0 {
            return Err(Error::Invalid);
        }
        Ok(Self {
            source: platform::Writer::ring(layout.source_bytes())?,
            layout,
            epoch,
            registered: false,
            next: 0,
            generation: [0; MAX_SLOTS],
            busy: [None; MAX_SLOTS],
        })
    }
    fn register(&mut self) -> Result<()> {
        if self.registered {
            return Err(Error::Busy);
        }
        self.registered = true;
        Ok(())
    }
    /// Register once for handoff to a supervised, independently spawned reader.
    /// Do not also create a local reader. Discard this ring on handoff failure.
    #[cfg(target_os = "macos")]
    pub fn mach_entry(&mut self) -> Result<crate::MachRingEntry> {
        self.register()?;
        self.source.ring_entry()
    }
    /// Create once at registration. The reader owns an independent reference.
    pub fn reader(&mut self) -> Result<RingReader> {
        self.register()?;
        self.source
            .reader()
            .map(|source| RingReader::new(self.layout, self.epoch, source))
    }
    pub fn acquire(&mut self, bytes: usize) -> Result<SlotGuard<'_>> {
        if bytes == 0 || bytes > self.layout.capacity || !bytes.is_multiple_of(4) {
            return Err(Error::Invalid);
        }
        let slot = (0..self.layout.slots)
            .map(|i| (i + self.next) % self.layout.slots)
            .find(|&slot| self.busy[slot].is_none())
            .ok_or(Error::Busy)?;
        self.next = (slot + 1) % self.layout.slots;
        let generation = self.generation[slot]
            .checked_add(2)
            .ok_or(Error::Exhausted)?;
        let offer = Offer {
            epoch: self.epoch,
            slot,
            generation,
            bytes,
        };
        Ok(SlotGuard { ring: self, offer })
    }
    /// Only the owner may call this after authenticating the exact release.
    pub fn release(&mut self, offer: Offer) -> Result<()> {
        self.layout.offset(offer)?;
        if self.busy[offer.slot] != Some(offer) {
            return Err(Error::Stale);
        }
        self.busy[offer.slot] = None;
        Ok(())
    }
}

/// A dropped, unpublished guard abandons its fill. Fill every byte before publishing.
pub struct SlotGuard<'a> {
    ring: &'a mut ProducerRing,
    offer: Offer,
}

impl SlotGuard<'_> {
    pub fn bytes_mut(&mut self) -> &mut [u8] {
        let start = self.offer.slot * self.ring.layout.stride + HEADER;
        &mut self.ring.source.bytes_mut()[start..start + self.offer.bytes]
    }
    /// Send the returned offer over the existing ordered control channel.
    pub fn publish(self) -> Offer {
        let slot = self.offer.slot;
        let offset = slot * self.ring.layout.stride;
        self.ring.source.bytes_mut()[offset..offset + 8]
            .copy_from_slice(&self.offer.generation.to_le_bytes());
        self.ring.generation[slot] = self.offer.generation;
        self.ring.busy[slot] = Some(self.offer);
        self.offer
    }
}

pub struct RingReader {
    source: platform::Reader,
    layout: Layout,
    epoch: u64,
    seen: [u64; MAX_SLOTS],
}

impl RingReader {
    fn new(layout: Layout, epoch: u64, source: platform::Reader) -> Self {
        Self {
            source,
            layout,
            epoch,
            seen: [0; MAX_SLOTS],
        }
    }
    /// Borrow a Mach send right only for the duration of this call. The caller
    /// owns and releases the right on every outcome. Choose layout and epoch
    /// locally. Mapping does not validate the source's logical length, prove
    /// immutability or admit a client. Access uses bounded kernel copies only.
    ///
    /// # Safety
    /// Hold a live memory-entry send right issued by the intended supervised
    /// producer throughout this call. Never pass a name supplied as data.
    #[cfg(target_os = "macos")]
    #[allow(unsafe_code)]
    pub unsafe fn import_mach(name: libc::mach_port_t, layout: Layout, epoch: u64) -> Result<Self> {
        if epoch == 0 {
            return Err(Error::Invalid);
        }
        Ok(Self::new(
            layout,
            epoch,
            platform::Reader::import(name, layout.source_bytes())?,
        ))
    }

    /// Explicit opt-in for a supervised, single-threaded fork fixture.
    /// Future children inherit this read-only alias until the reader is dropped.
    /// Never use or drop an inherited writer in the child.
    #[cfg(target_os = "macos")]
    pub fn inherit_read_only(&mut self) -> Result<()> {
        self.source.inherit_read_only()
    }
    #[cfg(target_os = "linux")]
    pub fn descriptor(&self) -> std::os::fd::BorrowedFd<'_> {
        self.source.descriptor()
    }
    #[cfg(target_os = "linux")]
    pub fn import(file: std::os::fd::OwnedFd, layout: Layout, epoch: u64) -> Result<Self> {
        if epoch == 0 {
            return Err(Error::Invalid);
        }
        Ok(Self::new(
            layout,
            epoch,
            platform::Reader::import(file, layout.source_bytes())?,
        ))
    }
    /// Copy once into a free private destination. A changed generation consumes
    /// the offer. Matching generation words never authenticate untrusted bytes.
    pub fn capture(&mut self, offer: Offer, pool: &mut SnapshotPool) -> Result<FrameLease> {
        let offset = self.layout.offset(offer)?;
        if offer.epoch != self.epoch || offer.generation <= self.seen[offer.slot] {
            return Err(Error::Stale);
        }
        let frame = pool.reserve(offer.bytes)?;
        self.seen[offer.slot] = offer.generation;
        let check = || {
            let mut bytes = [0; 8];
            self.source.read(offset, &mut bytes)?;
            if u64::from_le_bytes(bytes) != offer.generation {
                return Err(Error::Changed);
            }
            Ok(())
        };
        check()?;
        let dst = Arc::get_mut(frame).ok_or(Error::Busy)?;
        self.source.read(offset + HEADER, &mut dst[..offer.bytes])?;
        check()?;
        Ok(FrameLease {
            bytes: Arc::clone(frame),
            len: offer.bytes,
        })
    }
}

/// Private, bounded allocation. Leases outlive the pool and ring.
pub struct SnapshotPool {
    storage: Vec<Arc<[u8]>>,
    capacity: usize,
}
impl SnapshotPool {
    pub fn new(count: usize, capacity: usize) -> Result<Self> {
        Layout::new(count, capacity)?;
        // An exact iterator lets Arc initialize its allocation directly.
        // Arc::from(Vec) first builds a separate payload and copies it.
        let storage = (0..count)
            .map(|_| std::iter::repeat_n(0u8, capacity).collect::<Arc<[u8]>>())
            .collect();
        Ok(Self { storage, capacity })
    }
    pub fn reserved_bytes(&self) -> usize {
        self.storage.len() * self.capacity
    }
    fn reserve(&mut self, len: usize) -> Result<&mut Arc<[u8]>> {
        if len > self.capacity {
            return Err(Error::Invalid);
        }
        self.storage
            .iter_mut()
            .find(|entry| Arc::strong_count(entry) == 1)
            .ok_or(Error::Busy)
    }
}

#[derive(Clone)]
pub struct FrameLease {
    bytes: Arc<[u8]>,
    len: usize,
}
impl FrameLease {
    pub fn bytes(&self) -> &[u8] {
        &self.bytes[..self.len]
    }
}
