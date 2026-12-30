//! Keep the host mapping paired with exactly one producer. The caller
//! supplies the authenticated handle and both records, in either arrival order.
use super::{Error, Mapped, Producer, Receipt, Request, SlotView};
use sophia_shared_memory::{ApplicationWriter, SourceLayout, SourceRole};
pub use sophia_shared_memory::{SessionSource, SourceError};
use sophia_shell_protocol::pixel_ring::{Checked, Damage, FrameOffer};

#[derive(Debug)]
pub enum BindError {
    Protocol(Error),
    Storage(SourceError),
}

/// The received descriptor is already closed. Do not draw until RingReady.
pub struct PendingWriter {
    pub(super) mapped: Mapped,
    memory: ApplicationWriter,
}

impl Request {
    /// Consume the early source even on refusal. A failed bind is terminal.
    pub fn bind_source(
        self,
        granted: &[u8],
        source: &[u8],
        handle: SessionSource,
    ) -> Result<(PendingWriter, Vec<u8>), BindError> {
        let bound = self.bind(granted, source).map_err(BindError::Protocol)?;
        let geometry = bound.grant.geometry;
        let layout = SourceLayout::new(
            SourceRole::Application,
            geometry.slots as usize,
            geometry.capacity as usize,
            bound.request.expected.capacity as usize,
        )
        .map_err(BindError::Storage)?;
        if layout.source_bytes() as u64 != bound.layout().source_bytes()
            || layout.slot_extent() as u64 != bound.layout().slot_extent()
        {
            return Err(BindError::Protocol(Error::Invalid));
        }
        let memory = handle.map(layout).map_err(BindError::Storage)?;
        let (mapped, record) = bound
            .mapped(layout.source_bytes() as u64)
            .map_err(BindError::Protocol)?;
        Ok((PendingWriter { mapped, memory }, record))
    }
}

impl PendingWriter {
    pub fn ready(self, record: &[u8]) -> Result<Writer, Error> {
        Ok(Writer {
            producer: self.mapped.ready(record)?,
            memory: self.memory,
        })
    }
}

/// One exclusive source for one window. Drop on channel loss or revocation.
pub struct Writer {
    pub(super) producer: Producer,
    pub(super) memory: ApplicationWriter,
}

impl Writer {
    /// Change the active image size without remapping or freeing any slot.
    pub fn reconfigure(&mut self, config: super::Configure) -> Result<(), Error> {
        self.producer.reconfigure(config)
    }
    /// See [Producer::resume_answered]. Read dimensions again afterwards.
    pub fn resume_answered(&mut self) -> Result<(), Error> {
        self.producer.resume_answered()
    }
    /// Only for a definitive rejection. See [Producer::not_admitted].
    pub fn not_admitted(&mut self, slot: u32, frame: u64) -> Result<(), Error> {
        self.producer.not_admitted(slot, frame)
    }
    pub fn free(&self, slot: u32) -> bool {
        self.producer.free(slot)
    }
    /// See [Producer::patch_base]. Only the returned frame may be patched.
    pub fn patch_base(&self, slot: u32) -> Option<u64> {
        self.producer.patch_base(slot)
    }
    pub fn dimensions(&self) -> (u32, u32) {
        self.producer.dimensions()
    }
    pub fn receipt(&mut self, bytes: &[u8]) -> Result<Receipt, Error> {
        self.producer.receipt(bytes)
    }

    pub fn draw(
        &mut self,
        slot: u32,
        frame: u64,
        fill: impl FnOnce(&mut [u8]) -> bool,
    ) -> Result<Checked<FrameOffer>, Error> {
        let (width, height) = self.dimensions();
        self.draw_with_damage(
            slot,
            frame,
            Damage {
                x: 0,
                y: 0,
                width,
                height,
            },
            fill,
        )
    }

    /// Leave a complete image and report its change in buffer pixels.
    /// See [Producer::draw_with_damage] for the baseline rules.
    pub fn draw_with_damage(
        &mut self,
        slot: u32,
        frame: u64,
        damage: Damage,
        fill: impl FnOnce(&mut [u8]) -> bool,
    ) -> Result<Checked<FrameOffer>, Error> {
        let offset = self
            .producer
            .layout()
            .slot_offset(slot)
            .map_err(|_| Error::Invalid)?;
        if !self.free(slot) {
            return Err(Error::Busy);
        }
        let (word, pixels) = self
            .memory
            .slot(slot as usize)
            .map_err(|_| Error::Invalid)?;
        self.producer.draw_with_damage(
            slot,
            frame,
            SlotView {
                offset,
                word,
                pixels,
            },
            damage,
            fill,
        )
    }
}
