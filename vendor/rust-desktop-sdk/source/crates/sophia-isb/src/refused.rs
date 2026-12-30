//! Stand-ins where Sophia defines no sealed shared memory for this crate.
//! Creation is refused before any buffer exists, so nothing here is reached
//! with a live descriptor.

use std::ffi::{CStr, c_void};
use std::ops::BitOr;
use std::os::fd::OwnedFd;

use rustix::io::Errno;

/// The seal names of the Linux build. This system applies none of them.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SealFlags(u32);

impl SealFlags {
    pub const SEAL: Self = Self(1);
    pub const SHRINK: Self = Self(2);
    pub const GROW: Self = Self(4);
    pub const WRITE: Self = Self(8);
    pub const FUTURE_WRITE: Self = Self(16);

    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}

impl BitOr for SealFlags {
    type Output = Self;

    fn bitor(self, other: Self) -> Self {
        self.union(other)
    }
}

pub(crate) fn sealable(_name: &CStr, _bytes: u64) -> Result<OwnedFd, Errno> {
    Err(Errno::NOTSUP)
}

pub(crate) fn fcntl_add_seals(_fd: &OwnedFd, _seals: SealFlags) -> Result<(), Errno> {
    Err(Errno::NOTSUP)
}

pub(crate) fn fcntl_get_seals(_fd: &OwnedFd) -> Result<SealFlags, Errno> {
    Err(Errno::NOTSUP)
}

#[allow(unsafe_code)]
pub(crate) unsafe fn exclude_from_fork(_start: *mut c_void, _len: usize) -> Result<(), Errno> {
    Err(Errno::NOTSUP)
}
