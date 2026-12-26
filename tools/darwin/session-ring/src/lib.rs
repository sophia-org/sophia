//! Storage adapter for a fixed supervised peer, never a public image channel.
//! One ring per authenticated attach. Exactly one status read may be in flight.
//! Its offset selects the exact offer, and only that tag's reply releases it.
use sophia_linux_peer::{FRAME_BYTES, publish_ring_entry};
use sophia_runtime::ProcessSupervisor;
pub use sophia_shared_memory::FrameLease as Frame;
use sophia_shared_memory::{
    Error, Layout, MachRingEntry, Offer, ProducerRing, RingReader, SnapshotPool,
};
use std::io;

pub const CASE: &str = "ring";
pub const BATCH: usize = 8;
const SLOTS: usize = 2;

fn err(e: Error) -> io::Error {
    io::Error::other(format!("{e:?}"))
}

fn layout() -> io::Result<Layout> {
    Layout::new(SLOTS, FRAME_BYTES).map_err(err)
}

// Coordinates are fixed by the script, never chosen by a peer. Epoch is
// local to a fresh private inbox and changes on each authenticated attach.
fn offer(phase: usize, step: usize) -> Offer {
    Offer {
        epoch: phase as u64 + 1,
        slot: step % SLOTS,
        generation: (step / SLOTS + 1) as u64 * 2,
        bytes: FRAME_BYTES,
    }
}

pub fn offset(phase: usize, step: usize) -> u64 {
    let id = offer(phase, step);
    (id.epoch << 32) | (id.generation << 8) | id.slot as u64
}

fn send(entry: &MachRingEntry, sequence: i32) -> io::Result<()> {
    // SAFETY: the SDK registration owns this read-only send right for the
    // entire COPY_SEND. The diagnostic does not accept client port numbers.
    #[allow(unsafe_code)]
    unsafe {
        publish_ring_entry(sequence, entry.as_raw_port())
    }
}

pub struct Writer {
    ring: ProducerRing,
    registration: MachRingEntry,
    phase: usize,
    pending: Option<Offer>,
}

impl Writer {
    pub fn new(phase: usize) -> io::Result<Self> {
        let mut ring = ProducerRing::new(layout()?, offer(phase, 0).epoch).map_err(err)?;
        let registration = ring.mach_entry().map_err(err)?;
        send(&registration, 2 * phase as i32 + 1)?;
        Ok(Self {
            ring,
            registration,
            phase,
            pending: None,
        })
    }

    pub fn publish(&mut self, step: usize, pixels: &[u8]) -> io::Result<()> {
        if pixels.len() != FRAME_BYTES {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        self.publish_into(step, |dst| {
            dst.copy_from_slice(pixels);
            Ok(())
        })
    }

    /// Only the producer can borrow this slot. An error drops the guard
    /// without publishing any partial bytes or granting a release.
    pub fn publish_into(
        &mut self,
        step: usize,
        draw: impl FnOnce(&mut [u8]) -> io::Result<()>,
    ) -> io::Result<()> {
        if self.pending.is_some() {
            return Err(io::ErrorKind::WouldBlock.into());
        }
        let mut fill = self.ring.acquire(FRAME_BYTES).map_err(err)?;
        draw(fill.bytes_mut())?;
        let published = fill.publish();
        if published != offer(self.phase, step) {
            return Err(io::Error::other("unexpected SDK offer"));
        }
        self.pending = Some(published);
        Ok(())
    }

    pub fn release(&mut self, step: usize) -> io::Result<()> {
        let id = offer(self.phase, step);
        if self.pending.take() != Some(id) {
            return Err(io::Error::other("unexpected release"));
        }
        self.ring.release(id).map_err(err)
    }

    pub fn queue(mut self, step: usize, pixels: &[u8]) -> io::Result<()> {
        self.publish(step, pixels)?;
        // No release after withdrawal. Queue a marker bearing this same
        // right for the negative control. Neither side reuses the ring.
        send(&self.registration, 2 * self.phase as i32 + 2)
    }
}

#[derive(Default)]
pub struct Reader {
    active: Option<RingReader>,
    pool: Option<SnapshotPool>,
}

impl Reader {
    pub fn capture(
        &mut self,
        child: &ProcessSupervisor,
        phase: usize,
        step: usize,
    ) -> io::Result<Frame> {
        if step == 0 {
            if self.active.is_some() {
                return Err(io::Error::other("previous ring still active"));
            }
            let entry = child.receive_frame(2 * phase as i32 + 1)?;
            let shape = layout()?;
            // SAFETY: receive_frame verified the live directly launched sender,
            // the single kernel-delivered send right and registration sequence.
            // Its owner stays live until import ends. The caller checked the
            // authenticated side channel and checks again after every capture.
            #[allow(unsafe_code)]
            let reader = unsafe {
                RingReader::import_mach(entry.as_raw_port(), shape, offer(phase, 0).epoch)
            }
            .map_err(err)?;
            self.active = Some(reader);
            if self.pool.is_none() {
                self.pool = Some(SnapshotPool::new(2, FRAME_BYTES).map_err(err)?);
            }
        }
        let reader = self.active.as_mut().ok_or(io::ErrorKind::InvalidData)?;
        let pool = self.pool.as_mut().ok_or(io::ErrorKind::InvalidData)?;
        // The old offer has valid geometry and the same slot and generation
        // as the fresh one. Only the attachment epoch distinguishes them.
        if phase == 1
            && step == 0
            && !matches!(reader.capture(offer(0, 0), pool), Err(Error::Stale))
        {
            return Err(io::Error::other("old attachment offer accepted"));
        }
        reader.capture(offer(phase, step), pool).map_err(err)
    }

    pub fn retire(&mut self) {
        self.active = None;
    }
}
