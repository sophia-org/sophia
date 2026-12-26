//! Without a tested host adapter there is no MIT-SHM attachment. Never
//! substitute an ordinary file for a size-sealed mapping.
use super::{AccessError, ClientFile, DescriptorMapping, MAX_SEGMENT_BYTES, ReadOnlyMapping};
use std::os::fd::{BorrowedFd, OwnedFd};

impl DescriptorMapping {
    pub fn create_sealed(len: usize) -> Result<(Self, OwnedFd), AccessError> {
        if len == 0 || len > MAX_SEGMENT_BYTES {
            return Err(AccessError::TooLarge);
        }
        Err(AccessError::MapFailed)
    }

    pub fn map(_descriptor: BorrowedFd<'_>, _read_only: bool) -> Result<Self, AccessError> {
        Err(AccessError::MapFailed)
    }
}

impl ClientFile {
    pub fn attach(_descriptor: OwnedFd, _read_only: bool) -> Result<Self, AccessError> {
        Err(AccessError::FileRefused)
    }

    pub fn sealable(&self) -> bool {
        false
    }
}

impl ReadOnlyMapping {
    pub fn attach(_shmid: u32) -> Result<Self, AccessError> {
        Err(AccessError::AttachFailed)
    }
}

pub fn write_bytes(_shmid: u32, _offset: usize, _bytes: &[u8]) -> Result<(), AccessError> {
    Err(AccessError::AttachFailed)
}
