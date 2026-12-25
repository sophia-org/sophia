use super::{AccessError, DescriptorMapping, MAX_SEGMENT_BYTES};
use std::os::fd::OwnedFd;

impl DescriptorMapping {
    /// Darwin has no memfd size seals. Refuse the MIT-SHM CreateSegment
    /// request until the server has a qualified descriptor backing.
    pub fn create_sealed(len: usize) -> Result<(Self, OwnedFd), AccessError> {
        if len == 0 || len > MAX_SEGMENT_BYTES {
            return Err(AccessError::TooLarge);
        }
        Err(AccessError::MapFailed)
    }
}
