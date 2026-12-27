pub use channel::{Channel, ChannelClosed, ChannelClosedReason, ChannelReady};

use super::layout::require_slot_generation;
use super::wire::Body;
use super::{Damage, PixelRingError, Result, RingGeometry, Role, require};
use crate::byte_cursor::Cursor;

fn put32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn put64(out: &mut Vec<u8>, value: u64) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn put_zeros(out: &mut Vec<u8>, bytes: usize) {
    out.resize(out.len() + bytes, 0);
}

fn zeros(cursor: &mut Cursor<'_>, bytes: usize) -> Result<()> {
    require(
        cursor.slice(bytes)?.iter().all(|byte| *byte == 0),
        "reserved",
    )
}

/// Reads a `u64` word whose value must fit a narrower type.
fn narrow<T: TryFrom<u64>>(cursor: &mut Cursor<'_>, field: &'static str) -> Result<T> {
    T::try_from(cursor.u64()?).map_err(|_| PixelRingError { field })
}

fn flag(cursor: &mut Cursor<'_>, field: &'static str) -> Result<bool> {
    let value = cursor.u64()?;
    require(value <= 1, field)?;
    Ok(value == 1)
}

fn nonzero(value: impl Into<u64>, field: &'static str) -> Result<()> {
    require(value.into() != 0, field)
}

fn slot(value: u32) -> Result<()> {
    require(value <= 3, "slot")
}

macro_rules! codes {
    ($(#[$doc:meta])* $name:ident, $field:literal {
        $($(#[$variant_doc:meta])* $variant:ident = $value:literal),+ $(,)?
    }) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, Eq, PartialEq)]
        pub enum $name {
            $($(#[$variant_doc])* $variant = $value),+
        }

        impl $name {
            fn from_wire(value: u64) -> Result<Self> {
                match value {
                    $($value => Ok(Self::$variant),)+
                    _ => Err(PixelRingError { field: $field }),
                }
            }
        }
    };
}

mod channel;

codes! {
    /// The pixel format, fixed for the life of a ring identity.
    PixelFormat, "format" {
        /// Premultiplied BGRA, 8 bits each.
        Bgra = 1,
        /// Opaque BGRX: the fourth byte is ignored.
        Bgrx = 2,
    }
}

codes! {
    /// Why a ring request was refused.
    RingRefusedReason, "reason" {
        /// A memory limit is reached now. A later request may succeed.
        LimitReached = 1,
        /// A memory limit cannot admit this request before Session ends.
        LimitPermanent = 2,
        /// The deadline passed.
        Deadline = 3,
        /// The host could not create, protect or fully back the source.
        Storage = 4,
        /// The request was cancelled.
        Cancelled = 5,
    }
}

codes! {
    /// Why a ring closed. Every reason except `Returned` means revoked.
    RingClosedReason, "reason" {
        /// The memory may be named again. Applications only.
        Returned = 1,
        /// The image grant or channel ended.
        GrantEnded = 2,
        /// The host broke a storage guarantee.
        GuaranteeBroken = 3,
        /// The client discarded the memory.
        Discarded = 4,
        /// Session closed the ring for another reason.
        Session = 5,
    }
}

codes! {
    /// Why an admitted frame was refused.
    OutcomeCause, "cause" {
        GenerationChanged = 1,
        PixelFormat = 2,
        Deadline = 3,
        /// Cancelled, or its configuration or grant is no longer current.
        Cancelled = 4,
        /// The host broke a storage guarantee.
        GuaranteeBroken = 5,
    }
}

codes! {
    /// Why an accepted frame was never shown.
    NeverShownCause, "cause" {
        /// Withdrawn to make room for newer work, which may still fail.
        Withdrawn = 1,
        /// Engine ended while it had the image.
        EngineEnded = 2,
        /// The window may no longer be shown.
        NotShowable = 3,
    }
}

codes! {
    /// Why Session refused to create a window.
    CreateRefusedCause, "cause" {
        WindowLimit = 1,
        /// A budget that may clear.
        Budget = 2,
        NotPermitted = 3,
        /// This host has no pixel path.
        NoPixelPath = 4,
        /// A memory limit cannot admit the window before Session ends.
        BudgetPermanent = 5,
    }
}

/// The number that [`RingRequest::target`] carries for a window name: its 16
/// lowercase hexadecimal digits, first digit most significant.
pub fn window_target(name: &[u8; 16]) -> Result<u64> {
    let mut value = 0;
    for byte in name {
        let digit = match byte {
            b'0'..=b'9' => byte - b'0',
            b'a'..=b'f' => byte - b'a' + 10,
            _ => return Err(PixelRingError { field: "target" }),
        };
        value = value << 4 | u64::from(digit);
    }
    nonzero(value, "target")?;
    Ok(value)
}

/// The connection, image grant and channel a ring record belongs to.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Epochs {
    pub connection_epoch: u64,
    pub content_grant_epoch: u64,
    pub channel_generation: u64,
}

impl Epochs {
    fn read(cursor: &mut Cursor<'_>) -> Result<Self> {
        Ok(Self {
            connection_epoch: cursor.u64()?,
            content_grant_epoch: cursor.u64()?,
            channel_generation: cursor.u64()?,
        })
    }

    fn write(self, out: &mut Vec<u8>) {
        put64(out, self.connection_epoch);
        put64(out, self.content_grant_epoch);
        put64(out, self.channel_generation);
    }

    fn check(self) -> Result<()> {
        nonzero(self.connection_epoch, "connection_epoch")?;
        nonzero(self.content_grant_epoch, "content_grant_epoch")?;
        nonzero(self.channel_generation, "channel_generation")
    }
}

/// One ring within its connection. An application's ring id fits 32 bits.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RingRef {
    pub id: u64,
    pub generation: u64,
}

impl RingRef {
    fn read(cursor: &mut Cursor<'_>) -> Result<Self> {
        Ok(Self {
            id: cursor.u64()?,
            generation: cursor.u64()?,
        })
    }

    /// Two zero words mean no ring. One zero word is refused by `check`.
    fn read_pair(cursor: &mut Cursor<'_>) -> Result<Option<Self>> {
        let ring = Self::read(cursor)?;
        Ok((ring.id != 0 || ring.generation != 0).then_some(ring))
    }

    fn write(self, out: &mut Vec<u8>) {
        put64(out, self.id);
        put64(out, self.generation);
    }

    fn write_pair(ring: Option<Self>, out: &mut Vec<u8>) {
        match ring {
            Some(ring) => ring.write(out),
            None => put_zeros(out, 16),
        }
    }

    fn check(self, role: Role) -> Result<()> {
        nonzero(self.id, "ring_id")?;
        require(
            role == Role::Shell || self.id <= u64::from(u32::MAX),
            "ring_id",
        )?;
        nonzero(self.generation, "ring_generation")
    }
}

impl RingGeometry {
    fn read(cursor: &mut Cursor<'_>) -> Result<Self> {
        Ok(Self {
            slots: narrow(cursor, "slots")?,
            capacity: cursor.u64()?,
        })
    }

    fn write(self, out: &mut Vec<u8>) {
        put64(out, u64::from(self.slots));
        put64(out, self.capacity);
    }
}

/// Asks for a ring, 96 bytes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RingRequest {
    pub epochs: Epochs,
    pub request: u64,
    /// The application's window, from [`window_target`]. Zero for the shell.
    pub target: u64,
    pub geometry: RingGeometry,
    pub format: PixelFormat,
    /// Returned memory to use again, or `None` for fresh memory. Always
    /// `None` for the shell.
    pub returned: Option<RingRef>,
}

impl Body for RingRequest {
    fn read(cursor: &mut Cursor<'_>) -> Result<Self> {
        Ok(Self {
            epochs: Epochs::read(cursor)?,
            request: cursor.u64()?,
            target: cursor.u64()?,
            geometry: RingGeometry::read(cursor)?,
            format: PixelFormat::from_wire(cursor.u64()?)?,
            returned: RingRef::read_pair(cursor)?,
        })
    }

    fn write(&self, out: &mut Vec<u8>) {
        self.epochs.write(out);
        put64(out, self.request);
        put64(out, self.target);
        self.geometry.write(out);
        put64(out, self.format as u64);
        RingRef::write_pair(self.returned, out);
    }

    fn check(&self, role: Role) -> Result<()> {
        self.epochs.check()?;
        nonzero(self.request, "request")?;
        require((self.target == 0) == (role == Role::Shell), "target")?;
        self.geometry.check(role)?;
        let Some(returned) = self.returned else {
            return Ok(());
        };
        require(role == Role::Application, "returned_ring")?;
        returned.check(role)
    }
}

/// The shell's offer of one complete image in a slot, 152 bytes. An
/// application sends [`FrameOffer`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ShellOffer {
    pub epochs: Epochs,
    pub ring: RingRef,
    pub offer: u64,
    pub slot: u32,
    /// Nonzero and even.
    pub slot_generation: u64,
    pub resource: u64,
    pub resource_generation: u64,
    pub allocation: u64,
    pub allocation_generation: u64,
    pub output: u64,
    pub output_generation: u64,
    pub topology_generation: u64,
    pub width: u32,
    pub height: u32,
}

impl Body for ShellOffer {
    fn read(cursor: &mut Cursor<'_>) -> Result<Self> {
        Ok(Self {
            epochs: Epochs::read(cursor)?,
            ring: RingRef::read(cursor)?,
            offer: cursor.u64()?,
            slot: narrow(cursor, "slot")?,
            slot_generation: cursor.u64()?,
            resource: cursor.u64()?,
            resource_generation: cursor.u64()?,
            allocation: cursor.u64()?,
            allocation_generation: cursor.u64()?,
            output: cursor.u64()?,
            output_generation: cursor.u64()?,
            topology_generation: cursor.u64()?,
            width: narrow(cursor, "width")?,
            height: narrow(cursor, "height")?,
        })
    }

    fn write(&self, out: &mut Vec<u8>) {
        self.epochs.write(out);
        self.ring.write(out);
        put64(out, self.offer);
        put64(out, u64::from(self.slot));
        put64(out, self.slot_generation);
        put64(out, self.resource);
        put64(out, self.resource_generation);
        put64(out, self.allocation);
        put64(out, self.allocation_generation);
        put64(out, self.output);
        put64(out, self.output_generation);
        put64(out, self.topology_generation);
        put64(out, u64::from(self.width));
        put64(out, u64::from(self.height));
    }

    fn check(&self, role: Role) -> Result<()> {
        require(role == Role::Shell, "role")?;
        self.epochs.check()?;
        self.ring.check(role)?;
        nonzero(self.offer, "offer")?;
        slot(self.slot)?;
        require_slot_generation(self.slot_generation)?;
        nonzero(self.resource, "resource")?;
        nonzero(self.resource_generation, "resource_generation")?;
        nonzero(self.allocation, "allocation")?;
        nonzero(self.allocation_generation, "allocation_generation")?;
        nonzero(self.output, "output")?;
        nonzero(self.output_generation, "output_generation")?;
        nonzero(self.topology_generation, "topology_generation")?;
        nonzero(self.width, "width")?;
        nonzero(self.height, "height")
    }
}

macro_rules! ring_control {
    ($(#[$doc:meta])* $name:ident, $roles:pat) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, Eq, PartialEq)]
        pub struct $name {
            pub epochs: Epochs,
            pub ring: RingRef,
        }

        impl Body for $name {
            fn read(cursor: &mut Cursor<'_>) -> Result<Self> {
                Ok(Self {
                    epochs: Epochs::read(cursor)?,
                    ring: RingRef::read(cursor)?,
                })
            }

            fn write(&self, out: &mut Vec<u8>) {
                self.epochs.write(out);
                self.ring.write(out);
            }

            fn check(&self, role: Role) -> Result<()> {
                require(matches!(role, $roles), "role")?;
                self.epochs.check()?;
                self.ring.check(role)
            }
        }
    };
}

ring_control! {
    /// The client made its one mapping and closed the handle, 56 bytes.
    RingMapped, _
}

ring_control! {
    /// An application gives a ready ring back for later reuse, 56 bytes. The
    /// shell closes a ring with [`RingDiscard`].
    RingReturn, Role::Application
}

ring_control! {
    /// The client will not use the memory again, 56 bytes.
    RingDiscard, _
}

/// The image-channel packet that carries the source's one handle, 72 bytes.
/// The handle count is not in the bytes; the carrier checks it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RingSource {
    pub epochs: Epochs,
    pub ring: RingRef,
    pub geometry: RingGeometry,
}

impl Body for RingSource {
    fn read(cursor: &mut Cursor<'_>) -> Result<Self> {
        Ok(Self {
            epochs: Epochs::read(cursor)?,
            ring: RingRef::read(cursor)?,
            geometry: RingGeometry::read(cursor)?,
        })
    }

    fn write(&self, out: &mut Vec<u8>) {
        self.epochs.write(out);
        self.ring.write(out);
        self.geometry.write(out);
    }

    fn check(&self, role: Role) -> Result<()> {
        self.epochs.check()?;
        self.ring.check(role)?;
        self.geometry.check(role)
    }
}

/// The guarantee bits every host must hold.
const REQUIRED_GUARANTEES: u64 = 0b0_1111;
/// The optional guarantee that Session's view cannot be made writable.
const READER_CANNOT_WRITE: u64 = 0b1_0000;

/// Session granted a ring with this exact geometry, 120 bytes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RingGranted {
    pub epochs: Epochs,
    pub ring: RingRef,
    pub sequence: u64,
    pub request: u64,
    pub geometry: RingGeometry,
    pub format: PixelFormat,
    /// Guarantee bit 4. The record always states bits 0 to 3, which are
    /// required of every host.
    pub reader_cannot_write: bool,
    /// The ring uses the returned memory that the request named. Never set
    /// for the shell.
    pub reused: bool,
}

/// The v2 application grant carries all five bits independently.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RingGrantedV2 {
    pub epochs: Epochs,
    pub ring: RingRef,
    pub sequence: u64,
    pub request: u64,
    pub geometry: RingGeometry,
    pub format: PixelFormat,
    /// Assigned bits exactly as sent. Admission is a separate check.
    pub guarantees: u64,
    /// The ring uses the returned memory that the request named. Never set
    /// for the shell.
    pub reused: bool,
}

impl From<RingGranted> for RingGrantedV2 {
    fn from(g: RingGranted) -> Self {
        Self {
            epochs: g.epochs,
            ring: g.ring,
            sequence: g.sequence,
            request: g.request,
            geometry: g.geometry,
            format: g.format,
            guarantees: REQUIRED_GUARANTEES
                | if g.reader_cannot_write {
                    READER_CANNOT_WRITE
                } else {
                    0
                },
            reused: g.reused,
        }
    }
}

impl Body for RingGranted {
    const V2_ONLY: Option<bool> = Some(false);

    fn read(cursor: &mut Cursor<'_>) -> Result<Self> {
        let g = RingGrantedV2::read(cursor)?;
        require(
            g.guarantees & !READER_CANNOT_WRITE == REQUIRED_GUARANTEES,
            "guarantees",
        )?;
        Ok(Self {
            epochs: g.epochs,
            ring: g.ring,
            sequence: g.sequence,
            request: g.request,
            geometry: g.geometry,
            format: g.format,
            reader_cannot_write: g.guarantees & READER_CANNOT_WRITE != 0,
            reused: g.reused,
        })
    }

    fn write(&self, out: &mut Vec<u8>) {
        RingGrantedV2::from(*self).write(out);
    }

    fn check(&self, role: Role) -> Result<()> {
        RingGrantedV2::from(*self).check(role)
    }
}

impl Body for RingGrantedV2 {
    const V2_ONLY: Option<bool> = Some(true);

    fn read(cursor: &mut Cursor<'_>) -> Result<Self> {
        let epochs = Epochs::read(cursor)?;
        let ring = RingRef::read(cursor)?;
        let sequence = cursor.u64()?;
        let request = cursor.u64()?;
        let geometry = RingGeometry::read(cursor)?;
        let format = PixelFormat::from_wire(cursor.u64()?)?;
        let guarantees = cursor.u64()?;
        zeros(cursor, 8)?;
        Ok(Self {
            epochs,
            ring,
            sequence,
            request,
            geometry,
            format,
            guarantees,
            reused: flag(cursor, "reused")?,
        })
    }

    fn write(&self, out: &mut Vec<u8>) {
        self.epochs.write(out);
        self.ring.write(out);
        put64(out, self.sequence);
        put64(out, self.request);
        self.geometry.write(out);
        put64(out, self.format as u64);
        put64(out, self.guarantees);
        put_zeros(out, 8);
        put64(out, u64::from(self.reused));
    }

    fn check(&self, role: Role) -> Result<()> {
        require(
            self.guarantees & !(REQUIRED_GUARANTEES | READER_CANNOT_WRITE) == 0,
            "guarantees",
        )?;
        self.epochs.check()?;
        self.ring.check(role)?;
        nonzero(self.sequence, "sequence")?;
        nonzero(self.request, "request")?;
        self.geometry.check(role)?;
        require(role == Role::Application || !self.reused, "reused")
    }
}

/// Offers may begin, 120 bytes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RingReady {
    pub epochs: Epochs,
    pub ring: RingRef,
    pub sequence: u64,
    pub request: u64,
}

impl Body for RingReady {
    fn read(cursor: &mut Cursor<'_>) -> Result<Self> {
        let record = Self {
            epochs: Epochs::read(cursor)?,
            ring: RingRef::read(cursor)?,
            sequence: cursor.u64()?,
            request: cursor.u64()?,
        };
        zeros(cursor, 48)?;
        Ok(record)
    }

    fn write(&self, out: &mut Vec<u8>) {
        self.epochs.write(out);
        self.ring.write(out);
        put64(out, self.sequence);
        put64(out, self.request);
        put_zeros(out, 48);
    }

    fn check(&self, role: Role) -> Result<()> {
        self.epochs.check()?;
        self.ring.check(role)?;
        nonzero(self.sequence, "sequence")?;
        nonzero(self.request, "request")
    }
}

/// A ring request failed, 120 bytes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RingRefused {
    pub epochs: Epochs,
    /// The granted ring, or `None` if the request failed before a grant.
    pub ring: Option<RingRef>,
    pub sequence: u64,
    pub request: u64,
    pub reason: RingRefusedReason,
}

impl Body for RingRefused {
    fn read(cursor: &mut Cursor<'_>) -> Result<Self> {
        let epochs = Epochs::read(cursor)?;
        let ring = RingRef::read_pair(cursor)?;
        let sequence = cursor.u64()?;
        let request = cursor.u64()?;
        zeros(cursor, 32)?;
        let reason = RingRefusedReason::from_wire(cursor.u64()?)?;
        zeros(cursor, 8)?;
        Ok(Self {
            epochs,
            ring,
            sequence,
            request,
            reason,
        })
    }

    fn write(&self, out: &mut Vec<u8>) {
        self.epochs.write(out);
        RingRef::write_pair(self.ring, out);
        put64(out, self.sequence);
        put64(out, self.request);
        put_zeros(out, 32);
        put64(out, self.reason as u64);
        put_zeros(out, 8);
    }

    fn check(&self, role: Role) -> Result<()> {
        self.epochs.check()?;
        self.ring.map_or(Ok(()), |ring| ring.check(role))?;
        nonzero(self.sequence, "sequence")?;
        nonzero(self.request, "request")
    }
}

/// Session no longer reads one use of a shell slot, 120 bytes. An application
/// reads [`Released`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SlotReleased {
    pub epochs: Epochs,
    pub ring: RingRef,
    pub sequence: u64,
    pub offer: u64,
    pub slot: u32,
    /// Nonzero and even.
    pub slot_generation: u64,
    pub resource: u64,
    pub resource_generation: u64,
    /// Zero, or a nonzero reason for a failed offer.
    pub reason: u16,
    /// The generation changed under the copy. Requires a nonzero reason.
    pub changed_generation: bool,
}

impl Body for SlotReleased {
    fn read(cursor: &mut Cursor<'_>) -> Result<Self> {
        Ok(Self {
            epochs: Epochs::read(cursor)?,
            ring: RingRef::read(cursor)?,
            sequence: cursor.u64()?,
            offer: cursor.u64()?,
            slot: narrow(cursor, "slot")?,
            slot_generation: cursor.u64()?,
            resource: cursor.u64()?,
            resource_generation: cursor.u64()?,
            reason: narrow(cursor, "reason")?,
            changed_generation: flag(cursor, "changed_generation")?,
        })
    }

    fn write(&self, out: &mut Vec<u8>) {
        self.epochs.write(out);
        self.ring.write(out);
        put64(out, self.sequence);
        put64(out, self.offer);
        put64(out, u64::from(self.slot));
        put64(out, self.slot_generation);
        put64(out, self.resource);
        put64(out, self.resource_generation);
        put64(out, u64::from(self.reason));
        put64(out, u64::from(self.changed_generation));
    }

    fn check(&self, role: Role) -> Result<()> {
        require(role == Role::Shell, "role")?;
        self.epochs.check()?;
        self.ring.check(role)?;
        nonzero(self.sequence, "sequence")?;
        nonzero(self.offer, "offer")?;
        slot(self.slot)?;
        require_slot_generation(self.slot_generation)?;
        nonzero(self.resource, "resource")?;
        nonzero(self.resource_generation, "resource_generation")?;
        require(!self.changed_generation || self.reason != 0, "reason")
    }
}

/// A ring that was ready has ended, 120 bytes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RingClosed {
    pub epochs: Epochs,
    pub ring: RingRef,
    pub sequence: u64,
    pub reason: RingClosedReason,
}

impl Body for RingClosed {
    fn read(cursor: &mut Cursor<'_>) -> Result<Self> {
        let epochs = Epochs::read(cursor)?;
        let ring = RingRef::read(cursor)?;
        let sequence = cursor.u64()?;
        zeros(cursor, 40)?;
        let reason = RingClosedReason::from_wire(cursor.u64()?)?;
        zeros(cursor, 8)?;
        Ok(Self {
            epochs,
            ring,
            sequence,
            reason,
        })
    }

    fn write(&self, out: &mut Vec<u8>) {
        self.epochs.write(out);
        self.ring.write(out);
        put64(out, self.sequence);
        put_zeros(out, 40);
        put64(out, self.reason as u64);
        put_zeros(out, 8);
    }

    fn check(&self, role: Role) -> Result<()> {
        self.epochs.check()?;
        self.ring.check(role)?;
        nonzero(self.sequence, "sequence")?;
        require(
            role == Role::Application || self.reason != RingClosedReason::Returned,
            "reason",
        )
    }
}

/// One exact use of an application's slot.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SlotUse {
    pub ring: u32,
    pub slot: u32,
    /// Nonzero and even.
    pub generation: u64,
}

impl SlotUse {
    fn read(cursor: &mut Cursor<'_>) -> Result<Self> {
        Ok(Self {
            ring: cursor.u32()?,
            slot: cursor.u32()?,
            generation: cursor.u64()?,
        })
    }

    fn write(self, out: &mut Vec<u8>) {
        put32(out, self.ring);
        put32(out, self.slot);
        put64(out, self.generation);
    }

    fn check(self) -> Result<()> {
        nonzero(self.ring, "ring_id")?;
        slot(self.slot)?;
        require_slot_generation(self.generation)
    }
}

/// An application's offer of one complete image, 80 bytes.
///
/// Decoding does not relate the damage to the size, or either to the ring's
/// capacity: see [`FrameAdmission`](super::FrameAdmission).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FrameOffer {
    /// The frame number, in the header's serial field.
    pub frame: u64,
    /// Serial of the Configure this frame satisfies.
    pub configure: u64,
    pub width: u32,
    pub height: u32,
    pub damage: Damage,
    pub source: SlotUse,
}

impl Body for FrameOffer {
    fn read(cursor: &mut Cursor<'_>) -> Result<Self> {
        let record = Self {
            frame: cursor.u64()?,
            configure: cursor.u64()?,
            width: cursor.u32()?,
            height: cursor.u32()?,
            damage: Damage {
                x: cursor.u32()?,
                y: cursor.u32()?,
                width: cursor.u32()?,
                height: cursor.u32()?,
            },
            source: SlotUse::read(cursor)?,
        };
        zeros(cursor, 16)?;
        Ok(record)
    }

    fn write(&self, out: &mut Vec<u8>) {
        put64(out, self.frame);
        put64(out, self.configure);
        put32(out, self.width);
        put32(out, self.height);
        put32(out, self.damage.x);
        put32(out, self.damage.y);
        put32(out, self.damage.width);
        put32(out, self.damage.height);
        self.source.write(out);
        put_zeros(out, 16);
    }

    fn check(&self, _role: Role) -> Result<()> {
        nonzero(self.frame, "frame")?;
        nonzero(self.configure, "configure")?;
        nonzero(self.width, "width")?;
        nonzero(self.height, "height")?;
        self.source.check()
    }
}

/// What happened to an admitted frame.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OutcomeResult {
    /// Wire result 2: a newer offer replaced it unread.
    Superseded,
    /// Wire result 3.
    Refused(OutcomeCause),
    /// Wire result 4: Session holds its private copy.
    Accepted,
}

/// The one final outcome of an admitted frame, 80 bytes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Outcome {
    pub serial: u64,
    pub frame: u64,
    pub result: OutcomeResult,
}

impl Body for Outcome {
    fn read(cursor: &mut Cursor<'_>) -> Result<Self> {
        let serial = cursor.u64()?;
        let frame = cursor.u64()?;
        let (result, cause) = (cursor.u32()?, cursor.u32()?);
        let result = match (result, cause) {
            (2, 0) => OutcomeResult::Superseded,
            (3, cause) => OutcomeResult::Refused(OutcomeCause::from_wire(cause.into())?),
            (4, 0) => OutcomeResult::Accepted,
            (2 | 4, _) => return Err(PixelRingError { field: "cause" }),
            _ => return Err(PixelRingError { field: "result" }),
        };
        // The time, the refresh count and the unused bytes.
        zeros(cursor, 48)?;
        Ok(Self {
            serial,
            frame,
            result,
        })
    }

    fn write(&self, out: &mut Vec<u8>) {
        put64(out, self.serial);
        put64(out, self.frame);
        let (result, cause) = match self.result {
            OutcomeResult::Superseded => (2, 0),
            OutcomeResult::Refused(cause) => (3, cause as u32),
            OutcomeResult::Accepted => (4, 0),
        };
        put32(out, result);
        put32(out, cause);
        put_zeros(out, 48);
    }

    fn check(&self, _role: Role) -> Result<()> {
        nonzero(self.serial, "serial")?;
        nonzero(self.frame, "frame")
    }
}

/// Session no longer reads one use of an application's slot, 80 bytes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Released {
    pub serial: u64,
    pub source: SlotUse,
}

impl Body for Released {
    fn read(cursor: &mut Cursor<'_>) -> Result<Self> {
        let record = Self {
            serial: cursor.u64()?,
            source: SlotUse::read(cursor)?,
        };
        zeros(cursor, 48)?;
        Ok(record)
    }

    fn write(&self, out: &mut Vec<u8>) {
        put64(out, self.serial);
        self.source.write(out);
        put_zeros(out, 48);
    }

    fn check(&self, _role: Role) -> Result<()> {
        nonzero(self.serial, "serial")?;
        self.source.check()
    }
}

/// Whether an accepted frame reached the screen.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PresentedResult {
    /// Wire result 1. Zero is not refused in either counter.
    Shown { time_usec: u64, refresh_count: u64 },
    /// Wire result 2.
    NeverShown(NeverShownCause),
}

/// The end of an accepted frame, 80 bytes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Presented {
    pub serial: u64,
    pub frame: u64,
    pub result: PresentedResult,
}

impl Body for Presented {
    fn read(cursor: &mut Cursor<'_>) -> Result<Self> {
        let serial = cursor.u64()?;
        let frame = cursor.u64()?;
        let (result, cause) = (cursor.u32()?, cursor.u32()?);
        let result = match (result, cause) {
            (1, 0) => PresentedResult::Shown {
                time_usec: cursor.u64()?,
                refresh_count: cursor.u64()?,
            },
            (2, cause) => {
                let cause = NeverShownCause::from_wire(cause.into())?;
                zeros(cursor, 16)?;
                PresentedResult::NeverShown(cause)
            }
            (1, _) => return Err(PixelRingError { field: "cause" }),
            _ => return Err(PixelRingError { field: "result" }),
        };
        zeros(cursor, 32)?;
        Ok(Self {
            serial,
            frame,
            result,
        })
    }

    fn write(&self, out: &mut Vec<u8>) {
        put64(out, self.serial);
        put64(out, self.frame);
        match self.result {
            PresentedResult::Shown {
                time_usec,
                refresh_count,
            } => {
                put32(out, 1);
                put32(out, 0);
                put64(out, time_usec);
                put64(out, refresh_count);
            }
            PresentedResult::NeverShown(cause) => {
                put32(out, 2);
                put32(out, cause as u32);
                put_zeros(out, 16);
            }
        }
        put_zeros(out, 32);
    }

    fn check(&self, _role: Role) -> Result<()> {
        nonzero(self.serial, "serial")?;
        nonzero(self.frame, "frame")
    }
}

/// Session refused to create a window, 48 bytes, in `app-v1`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CreateRefused {
    pub serial: u64,
    pub request: u64,
    pub cause: CreateRefusedCause,
}

impl Body for CreateRefused {
    fn read(cursor: &mut Cursor<'_>) -> Result<Self> {
        let record = Self {
            serial: cursor.u64()?,
            request: cursor.u64()?,
            cause: CreateRefusedCause::from_wire(cursor.u32()?.into())?,
        };
        zeros(cursor, 20)?;
        Ok(record)
    }

    fn write(&self, out: &mut Vec<u8>) {
        put64(out, self.serial);
        put64(out, self.request);
        put32(out, self.cause as u32);
        put_zeros(out, 20);
    }

    fn check(&self, _role: Role) -> Result<()> {
        nonzero(self.serial, "serial")?;
        nonzero(self.request, "request")
    }
}
