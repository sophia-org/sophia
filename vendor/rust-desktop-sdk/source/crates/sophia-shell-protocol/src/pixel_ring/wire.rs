use std::ops::Deref;

use super::records::{
    Channel, ChannelClosed, ChannelReady, CreateRefused, FrameOffer, Outcome, Presented, Released,
    RingClosed, RingDiscard, RingGranted, RingMapped, RingReady, RingRefused, RingRequest,
    RingReturn, RingSource, ShellOffer, SlotReleased,
};
use super::{Family, PixelRingError, Result, Role, require};
use crate::byte_cursor::Cursor;

/// Family, kind and size of one record, from the table below.
pub trait Facts {
    const FAMILY: Family;
    const KIND: u16;
    const BYTES: usize;
}

/// The body and rules of one record kind. This module is private, so no
/// other crate can name or implement these traits.
pub trait Body: Facts + Copy {
    /// Only RingGranted has different bodies in the two versions.
    const V2_ONLY: Option<bool> = None;
    /// Reads every byte after the kind (`PX*`) or the flags (`SAW1`) and
    /// refuses values that do not fit their field.
    fn read(cursor: &mut Cursor<'_>) -> Result<Self>;
    /// Writes the bytes that `read` reads.
    fn write(&self, out: &mut Vec<u8>);
    /// Every rule that `read` leaves to the values themselves.
    fn check(&self, role: Role) -> Result<()>;
}

/// A record that passed every shape rule for its role. The fields are
/// readable through dereferencing and cannot be changed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CheckedVersion<T, const V2: bool>(T);

/// A checked version 1 record.
pub type Checked<T> = CheckedVersion<T, false>;

impl<T, const V2: bool> Deref for CheckedVersion<T, V2> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.0
    }
}

impl<T: Body, const V2: bool> CheckedVersion<T, V2> {
    /// Checks a record against the rules that decoding applies for `role`.
    pub fn new(role: Role, record: T) -> Result<Self> {
        require(
            role == Role::Application
                || !matches!(T::FAMILY, Family::Frames | Family::App | Family::Channel),
            "role",
        )?;
        require(!V2 || role == Role::Application, "role")?;
        require(T::V2_ONLY.is_none_or(|only| only == V2), "version")?;
        record.check(role)?;
        Ok(Self(record))
    }

    /// The exact bytes of the record.
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(T::BYTES);
        match px_magic(T::FAMILY, V2) {
            Some(magic) => {
                out.extend_from_slice(&(T::BYTES as u32).to_le_bytes());
                out.extend_from_slice(magic);
                out.extend_from_slice(&u64::from(T::KIND).to_le_bytes());
            }
            None => {
                out.extend_from_slice(SAW_MAGIC);
                out.extend_from_slice(&T::KIND.to_le_bytes());
                out.extend_from_slice(&0u16.to_le_bytes());
            }
        }
        self.0.write(&mut out);
        debug_assert_eq!(out.len(), T::BYTES);
        out
    }

    fn decode(role: Role, bytes: &[u8], mut body: Cursor<'_>) -> Result<Self> {
        require(bytes.len() == T::BYTES, "length")?;
        let record = T::read(&mut body)?;
        body.finish()?;
        Self::new(role, record)
    }
}

const SAW_MAGIC: &[u8; 4] = b"SAW1";

fn px_magic(family: Family, v2: bool) -> Option<&'static [u8; 4]> {
    match family {
        Family::Control => Some(if v2 { b"PXC2" } else { b"PXC1" }),
        Family::Source => Some(if v2 { b"PXF2" } else { b"PXF1" }),
        Family::Event => Some(if v2 { b"PXE2" } else { b"PXE1" }),
        Family::Frames | Family::App | Family::Channel => None,
    }
}

/// Checks the framing and returns the kind, with the cursor after it.
fn header(family: Family, v2: bool, bytes: &[u8]) -> Result<(u64, Cursor<'_>)> {
    let mut cursor = Cursor::new(bytes);
    let kind = if let Some(magic) = px_magic(family, v2) {
        let total = cursor.u32()?;
        require(usize::try_from(total) == Ok(bytes.len()), "total_bytes")?;
        require(cursor.slice(4)? == magic, "magic")?;
        cursor.u64()?
    } else {
        require(cursor.slice(4)? == SAW_MAGIC, "magic")?;
        let kind = cursor.u16()?;
        require(cursor.u16()? == 0, "flags")?;
        u64::from(kind)
    };
    Ok((kind, cursor))
}

macro_rules! record_enum {
    ($v2:literal, $($family:ident $kind:literal $name:ident),+ $(,)?) => {
        /// One whole record of any kind in the contract.
        #[derive(Clone, Copy, Debug, Eq, PartialEq)]
        pub enum Record {
            $($name(Checked<$name>)),+
        }

        impl Record {
            /// Decodes exactly one whole record of `family` for `role`.
            pub fn decode(role: Role, family: Family, bytes: &[u8]) -> Result<Self> {
                let (kind, body) = header(family, $v2, bytes)?;
                match (family, kind) {
                    $((Family::$family, $kind) => {
                        Checked::decode(role, bytes, body).map(Self::$name)
                    })+
                    _ => Err(PixelRingError { field: "kind" }),
                }
            }

            /// The exact bytes of the record.
            pub fn encode(&self) -> Vec<u8> {
                match self {
                    $(Self::$name(record) => record.encode()),+
                }
            }
        }

        $(impl From<Checked<$name>> for Record {
            fn from(record: Checked<$name>) -> Self {
                Self::$name(record)
            }
        }

        )+
    };
}

macro_rules! records {
    ($($family:ident $kind:literal $bytes:literal $name:ident),+ $(,)?) => {
        record_enum!(false, $($family $kind $name),+);

        /// Draft application-only pixel records. The caller selects the
        /// version from the connection. SAW1 retains its existing framing.
        pub mod v2 {
            use super::*;
            pub use super::super::records::RingGrantedV2 as RingGranted;
            /// An application record checked for version 2.
            pub type Checked<T> = CheckedVersion<T, true>;
            record_enum!(true, $($family $kind $name),+);
        }

        // The kind and size of each body come from one table.
        $(
        impl Facts for $name {
            const FAMILY: Family = Family::$family;
            const KIND: u16 = $kind;
            const BYTES: usize = $bytes;
        })+
    };
}

impl Facts for super::records::RingGrantedV2 {
    const FAMILY: Family = RingGranted::FAMILY;
    const KIND: u16 = RingGranted::KIND;
    const BYTES: usize = RingGranted::BYTES;
}

records! {
    Control 1 96 RingRequest,
    Control 2 152 ShellOffer,
    Control 3 56 RingMapped,
    Control 4 56 RingReturn,
    Control 5 56 RingDiscard,
    Source 1 72 RingSource,
    Event 1 120 RingGranted,
    Event 2 120 RingReady,
    Event 3 120 RingRefused,
    Event 4 120 SlotReleased,
    Event 5 120 RingClosed,
    Frames 1 80 FrameOffer,
    Frames 2 80 Outcome,
    Frames 3 80 Released,
    Frames 4 80 Presented,
    App 3 48 CreateRefused,
    Channel 1 160 Channel,
    Channel 2 160 ChannelReady,
    Channel 3 160 ChannelClosed,
}
