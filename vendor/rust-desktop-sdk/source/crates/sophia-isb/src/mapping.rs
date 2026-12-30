//! Private mappings for the exclusive ISB builder and the opt-in launch source.
//! Only the ISB builder may borrow mapped slices.
#![allow(unsafe_code)]

use std::ffi::c_void;
use std::os::fd::BorrowedFd;
use std::ptr::NonNull;

use rustix::io::Errno;
use rustix::mm::{MapFlags, ProtFlags, mmap, munmap};

pub(crate) struct Mapping {
    ptr: NonNull<u8>,
    len: usize,
}

// SAFETY: the mapping is plain memory with no thread affinity. It is owned
// exclusively, and shared access yields only `&[u8]`.
unsafe impl Send for Mapping {}
unsafe impl Sync for Mapping {}

impl Mapping {
    /// Map all `len` bytes of `fd` shared and writable, then exclude the
    /// range from `fork`. `fd` must be a size-sealed memfd of
    /// exactly `len` nonzero bytes. Only an exclusive builder may lend slices.
    /// The experimental launch source uses raw stores only.
    pub(crate) fn new(fd: BorrowedFd<'_>, len: usize) -> Result<Self, Errno> {
        // SAFETY: a new mapping at a kernel-chosen address aliases no
        // existing Rust memory.
        let raw = unsafe {
            mmap(
                std::ptr::null_mut(),
                len,
                ProtFlags::READ | ProtFlags::WRITE,
                MapFlags::SHARED,
                fd,
                0,
            )?
        };
        let Some(ptr) = NonNull::new(raw.cast::<u8>()) else {
            // SAFETY: the range is exactly the mapping just created.
            let _ = unsafe { munmap(raw, len) };
            return Err(Errno::NOMEM);
        };
        let mapping = Self { ptr, len };
        // A forked child would otherwise inherit a writable alias. On error
        // `mapping` drops and unmaps.
        // SAFETY: the range is exactly the mapping just created.
        unsafe { crate::storage::exclude_from_fork(mapping.raw(), len)? };
        Ok(mapping)
    }

    pub(crate) fn bytes(&self) -> &[u8] {
        // SAFETY: the range stays mapped and readable for `self`'s lifetime.
        // The size seals keep the backing whole, and the private descriptor
        // admits no other writer, so no write races this shared borrow.
        unsafe { std::slice::from_raw_parts(self.ptr.as_ptr(), self.len) }
    }

    pub(crate) fn bytes_mut(&mut self) -> &mut [u8] {
        // SAFETY: as `bytes`, and `&mut self` makes this the only view.
        unsafe { std::slice::from_raw_parts_mut(self.ptr.as_ptr(), self.len) }
    }

    /// Unmap now, reporting failure. Consuming `self` ends every view.
    pub(crate) fn unmap(self) -> Result<(), Errno> {
        let this = std::mem::ManuallyDrop::new(self);
        // SAFETY: the range is this mapping, and no view outlives `self`.
        unsafe { munmap(this.raw(), this.len) }
    }

    fn raw(&self) -> *mut c_void {
        self.ptr.as_ptr().cast()
    }
}

impl Drop for Mapping {
    fn drop(&mut self) {
        // SAFETY: as `unmap`.
        let _ = unsafe { munmap(self.raw(), self.len) };
    }
}

#[cfg(all(target_os = "linux", feature = "experimental-panel-pull"))]
impl Mapping {
    pub(crate) fn paint(&mut self, mut pixel: impl FnMut(usize) -> [u8; 4]) {
        for i in 0..self.len / 4 {
            let value = pixel(i);
            // SAFETY: each four-byte store is wholly inside the size-sealed
            // mapping. Alignment of [u8; 4] is one. No borrow of shared bytes
            // escapes or overlaps the supervisor's later positioned reads.
            unsafe { self.ptr.as_ptr().add(i * 4).cast::<[u8; 4]>().write(value) };
        }
    }
}

/// A single, non-cloneable protected bar source. No ring metadata.
#[cfg(all(target_os = "linux", feature = "experimental-panel-pull"))]
pub struct ExclusivePanel(Mapping);

#[cfg(all(target_os = "linux", feature = "experimental-panel-pull"))]
impl ExclusivePanel {
    pub const CAPACITY: usize = 4 << 20;

    /// # Safety
    /// The launcher transfers the sole writer before threads start. It must
    /// never access the mapping during a fill. Keep the inherited descriptor
    /// stable, never map it twice and never use the mapping after fork.
    pub unsafe fn inherit(fd: i32) -> std::io::Result<Self> {
        Ok(Self(crate::PullSource::fixed(fd, Self::CAPACITY)?.0))
    }

    pub fn pixels_mut(&mut self) -> &mut [u8] {
        self.0.bytes_mut()
    }
}
