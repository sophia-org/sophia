//! Sealable anonymous files, which only the Linux build uses.

use std::ffi::{CStr, c_void};
use std::os::fd::OwnedFd;

use rustix::fs::{FallocateFlags, MemfdFlags, fallocate, memfd_create};
use rustix::io::Errno;
use rustix::mm::{Advice, madvise};

pub use rustix::fs::SealFlags;
pub(crate) use rustix::fs::{fcntl_add_seals, fcntl_get_seals};

/// A private sealable file with all `bytes` allocated.
pub(crate) fn sealable(name: &CStr, bytes: u64) -> Result<OwnedFd, Errno> {
    let fd = memfd_create(name, MemfdFlags::CLOEXEC | MemfdFlags::ALLOW_SEALING)?;
    // Mode 0 sets the size and allocates every page now.
    fallocate(&fd, FallocateFlags::empty(), 0, bytes)?;
    Ok(fd)
}

/// # Safety
/// The range must be one whole mapping that the caller owns.
#[allow(unsafe_code)]
pub(crate) unsafe fn exclude_from_fork(start: *mut c_void, len: usize) -> Result<(), Errno> {
    // SAFETY: the caller owns the range.
    unsafe { madvise(start, len, Advice::LinuxDontFork) }
}
