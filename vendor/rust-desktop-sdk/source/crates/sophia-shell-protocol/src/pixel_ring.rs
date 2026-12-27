//! Byte codec for the version 1 shared pixel memory contract. The KDL,
//! contract and golden tables in `spec/` include the application channel.
//! This module does not negotiate a channel. Shell revision 10 uses
//! the separate records in [`shell_files`](crate::shell_files).
//!
//! [`Record::decode`] takes the expected [`Role`] and [`Family`] and exactly
//! one whole record. The caller knows both from the file or socket the bytes
//! came from; a kind number alone never selects a record. A record to send is
//! built with [`Checked::new`], which applies the same rules as decoding, so
//! [`Checked::encode`] cannot produce bytes that decoding refuses.
//!
//! Decoding proves shape only: never authority, custody or freshness. Matching
//! identities, grants, sequences and earlier generations against state belongs
//! to the caller. [`FrameAdmission`] holds the numeric checks among those.

mod layout;
mod records;
mod wire;

pub use layout::{Damage, FrameAdmission, PIXEL_RING_HEADER_BYTES, RingGeometry, RingLayout};
pub use records::{
    Channel, ChannelClosed, ChannelClosedReason, ChannelReady, CreateRefused, CreateRefusedCause,
    Epochs, FrameOffer, NeverShownCause, Outcome, OutcomeCause, OutcomeResult, PixelFormat,
    Presented, PresentedResult, Released, RingClosed, RingClosedReason, RingDiscard, RingGranted,
    RingMapped, RingReady, RingRef, RingRefused, RingRefusedReason, RingRequest, RingReturn,
    RingSource, ShellOffer, SlotReleased, SlotUse, window_target,
};
pub use wire::{Checked, Record, v2};

use crate::byte_cursor::CursorError;

/// The kind of client on the connection. It decides the capacity ceiling, the
/// width of ring ids and which records exist.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Role {
    Application,
    Shell,
}

impl Role {
    /// The absolute ceiling on capacity per slot. A grant may set less.
    pub const fn max_capacity(self) -> u64 {
        match self {
            // One 3840x2160 frame.
            Self::Application => 33_177_600,
            Self::Shell => 4_194_304,
        }
    }
}

/// The carrier and direction a record belongs to.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Family {
    /// `PXC1`: written by the client to `pixel-ring-v1`.
    Control,
    /// `PXF1`: the image-channel packet that carries the one handle.
    Source,
    /// `PXE1`: ring events from Session.
    Event,
    /// `SAW1` records in an application window's `frames` file.
    Frames,
    /// `SAW1` records in `app-v1`. Only the Refused record is covered here.
    App,
    /// Session records from the application's read-only pixel-channel-v1.
    Channel,
}

/// A refusal. It names the field or rule that failed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PixelRingError {
    field: &'static str,
}

impl PixelRingError {
    /// The field or rule that was refused.
    pub const fn field(self) -> &'static str {
        self.field
    }
}

impl std::fmt::Display for PixelRingError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "invalid pixel ring {}", self.field)
    }
}

impl std::error::Error for PixelRingError {}

impl From<CursorError> for PixelRingError {
    fn from(_: CursorError) -> Self {
        Self { field: "length" }
    }
}

type Result<T> = std::result::Result<T, PixelRingError>;

/// Refuses `field` unless `valid` holds.
fn require(valid: bool, field: &'static str) -> Result<()> {
    if valid {
        Ok(())
    } else {
        Err(PixelRingError { field })
    }
}
