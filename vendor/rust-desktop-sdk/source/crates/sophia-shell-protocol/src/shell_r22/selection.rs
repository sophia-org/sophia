//! Selection and Limits with the choices of the first Linux host: the base
//! alone or with `TARGET_POINTER`. The draft's other three extensions cannot be
//! offered or accepted here, and their fields in Limits must be zero. The
//! number of sources keeps the range of the wire.
use crate::shell_files::{
    SHELL_FILE_HEADER_BYTES, ShellFileCodecError, ShellFileHeader, ShellFileNegotiated,
    ShellFilePayloadError,
};
use crate::{ShellV1ClientHello, shell_r20};

pub use crate::shell_r20::TARGET_POINTER;

pub const REVISION: u16 = 22;
pub const MULTI_OUTPUT_BAR: u64 = 1 << 34;
/// What every offer requires.
pub const BASE: u64 = shell_r20::BASE | MULTI_OUTPUT_BAR;
pub const LIMITS_BYTES: usize = SHELL_FILE_HEADER_BYTES + 328;
pub const BAR_SOURCE_BYTES: u32 = 4 << 20;

/// Of `NAMED_OPENINGS` and `POPOUT_KEYS`, which are never selected here.
const OPENINGS_AND_KEYS: [u8; 16] = [0; 16];

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Limits {
    /// The first 296 bytes. Its overlay fields are 0.
    pub base: shell_r20::Limits,
    /// The most bars this launch can show, 1 to 3.
    pub max_bar_sources: u16,
}

/// The offer with or without `TARGET_POINTER`, or none for any other bit.
pub fn offer(extensions: u64) -> Option<ShellV1ClientHello> {
    (extensions & !TARGET_POINTER == 0).then_some(ShellV1ClientHello {
        minimum_revision: REVISION,
        maximum_revision: REVISION,
        required_capabilities: BASE | extensions,
    })
}

/// The welcome mask of a host that implements `implemented` in full, or none
/// when it must end the attach. Only for a launch with several outputs.
pub fn select(offer: ShellV1ClientHello, implemented: u64) -> Option<u64> {
    (implemented & !TARGET_POINTER == 0
        && offer.minimum_revision == REVISION
        && offer.maximum_revision == REVISION
        && offer.required_capabilities & !implemented == BASE)
        .then_some(offer.required_capabilities | 2)
}

/// The client's check of the answer to its own offer.
pub fn accepts(offer: ShellV1ClientHello, reply: &ShellFileNegotiated) -> bool {
    reply.welcome.selected_revision == REVISION
        && reply.limits_published
        && select(offer, TARGET_POINTER) == Some(reply.welcome.capabilities)
}

/// What revision 22 adds to the rules for the first 296 bytes: the envelope and
/// the grant name one connection, and an output has exactly one bar.
fn check_base(envelope: u64, limits: &shell_r20::Limits) -> Result<(), ShellFilePayloadError> {
    if envelope != limits.base.grant.connection_epoch {
        return Err(ShellFilePayloadError::Identity);
    }
    (limits.base.max_panels_per_output == 1)
        .then_some(())
        .ok_or(ShellFilePayloadError::Value)
}

fn known(extensions: u64, max_bar_sources: u16) -> Result<(), ShellFilePayloadError> {
    (extensions & !TARGET_POINTER == 0 && (1..=3).contains(&max_bar_sources))
        .then_some(())
        .ok_or(ShellFilePayloadError::Value)
}

impl Limits {
    pub fn encode(
        &self,
        header: ShellFileHeader,
        extensions: u64,
    ) -> Result<Vec<u8>, ShellFilePayloadError> {
        known(extensions, self.max_bar_sources)?;
        check_base(header.connection_epoch, &self.base)?;
        let mut bytes = self.base.encode(header, extensions)?;
        bytes[..4].copy_from_slice(&(LIMITS_BYTES as u32).to_le_bytes());
        bytes.extend(OPENINGS_AND_KEYS);
        bytes.extend(self.max_bar_sources.to_le_bytes());
        bytes.extend([0; 2]);
        bytes.extend(BAR_SOURCE_BYTES.to_le_bytes());
        bytes.extend([0; 8]);
        Ok(bytes)
    }

    pub fn decode(bytes: &[u8], extensions: u64) -> Result<Self, ShellFilePayloadError> {
        if bytes.len() != LIMITS_BYTES || bytes[..4] != (LIMITS_BYTES as u32).to_le_bytes() {
            return Err(ShellFileCodecError::Length.into());
        }
        let (old, added) = bytes.split_at(shell_r20::LIMITS_BYTES);
        let max_bar_sources = u16::from_le_bytes([added[16], added[17]]);
        known(extensions, max_bar_sources)?;
        if added[18..20] != [0; 2] || added[24..] != [0; 8] {
            return Err(ShellFileCodecError::Reserved.into());
        }
        if added[..16] != OPENINGS_AND_KEYS || added[20..24] != BAR_SOURCE_BYTES.to_le_bytes() {
            return Err(ShellFilePayloadError::Value);
        }
        let mut old = old.to_vec();
        old[..4].copy_from_slice(&(shell_r20::LIMITS_BYTES as u32).to_le_bytes());
        let base = shell_r20::Limits::decode(&old, extensions)?;
        let epoch: [u8; 8] = std::array::from_fn(|i| bytes[8 + i]);
        check_base(u64::from_le_bytes(epoch), &base)?;
        Ok(Self {
            base,
            max_bar_sources,
        })
    }
}
