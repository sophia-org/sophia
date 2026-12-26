use super::{PixelRingError, Result, Role, require};

/// Header bytes at the start of every slot. A wire constant, not a page size.
/// The generation is the first eight bytes and pixels follow the header.
pub const PIXEL_RING_HEADER_BYTES: u64 = 4096;

fn checked(value: Option<u64>, field: &'static str) -> Result<u64> {
    value.ok_or(PixelRingError { field })
}

/// Slot count and pixel capacity per slot, as records carry them.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RingGeometry {
    pub slots: u32,
    pub capacity: u64,
}

impl RingGeometry {
    pub(super) fn check(self, role: Role) -> Result<()> {
        require((2..=4).contains(&self.slots), "slots")?;
        require(
            (4..=role.max_capacity()).contains(&self.capacity) && self.capacity.is_multiple_of(4),
            "capacity",
        )
    }

    /// Where the slots of this ring lie in its source.
    pub fn layout(self, role: Role) -> Result<RingLayout> {
        self.check(role)?;
        let slot_extent = checked(
            self.capacity
                .checked_next_multiple_of(PIXEL_RING_HEADER_BYTES)
                .and_then(|pixels| pixels.checked_add(PIXEL_RING_HEADER_BYTES)),
            "slot_extent",
        )?;
        let source_bytes = checked(
            slot_extent.checked_mul(u64::from(self.slots)),
            "source_bytes",
        )?;
        Ok(RingLayout {
            slots: self.slots,
            slot_extent,
            source_bytes,
        })
    }
}

/// The byte layout of a valid geometry. A host that rounds the whole source
/// up to its own allocation unit leaves these values unchanged.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RingLayout {
    slots: u32,
    slot_extent: u64,
    source_bytes: u64,
}

impl RingLayout {
    /// Bytes from the start of one slot to the start of the next.
    pub const fn slot_extent(self) -> u64 {
        self.slot_extent
    }

    /// Bytes in the whole source.
    pub const fn source_bytes(self) -> u64 {
        self.source_bytes
    }

    /// Offset of a slot's header, whose first eight bytes are the generation.
    pub fn slot_offset(self, slot: u32) -> Result<u64> {
        require(slot < self.slots, "slot")?;
        checked(self.slot_extent.checked_mul(u64::from(slot)), "slot")
    }

    /// Offset of a slot's first pixel.
    pub fn pixel_offset(self, slot: u32) -> Result<u64> {
        checked(
            self.slot_offset(slot)?.checked_add(PIXEL_RING_HEADER_BYTES),
            "slot",
        )
    }
}

/// A damage rectangle in buffer pixels. An empty one means no change.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Damage {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// The numeric admission checks on an offered frame, apart from decoding.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FrameAdmission {
    /// The granted capacity per slot, already validated.
    pub capacity: u64,
    pub width: u32,
    pub height: u32,
    pub damage: Damage,
    /// Whether this is the first frame after a Configure, whose damage must
    /// cover the whole image.
    pub first_after_configure: bool,
    /// The last generation offered in this slot, zero if there was none.
    pub previous_generation: u64,
    pub offered_generation: u64,
}

impl FrameAdmission {
    /// The exact image size in bytes, or the check that refused the frame.
    pub fn image_bytes(self) -> Result<u64> {
        require(self.width != 0, "width")?;
        require(self.height != 0, "height")?;
        let bytes = checked(
            u64::from(self.width)
                .checked_mul(u64::from(self.height))
                .and_then(|pixels| pixels.checked_mul(4)),
            "image_bytes",
        )?;
        require(bytes <= self.capacity, "image_bytes")?;

        let Damage {
            x,
            y,
            width,
            height,
        } = self.damage;
        // Two u32 values cannot wrap a u64 sum.
        require(
            u64::from(x) + u64::from(width) <= u64::from(self.width)
                && u64::from(y) + u64::from(height) <= u64::from(self.height),
            "damage",
        )?;
        let whole = width == self.width && height == self.height;
        require(whole || !self.first_after_configure, "damage")?;

        require_slot_generation(self.offered_generation)?;
        require(
            self.offered_generation > self.previous_generation,
            "slot_generation",
        )?;
        Ok(bytes)
    }
}

pub(super) fn require_slot_generation(generation: u64) -> Result<()> {
    require(
        generation != 0 && generation.is_multiple_of(2),
        "slot_generation",
    )
}
