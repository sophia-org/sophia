//! Private t533 experiment. One allocation for one destination, in the
//! receiver only. The opt-in pull variant shares a fresh destination only
//! with the trusted intake child. No address, length or file from a peer.
//! This tests the backing of the private image. It says nothing about the
//! transfer channel or eligibility for a production grant.
use std::io;

/// A refused setup normally leaves no mapping. If the host could not
/// confirm the rollback, the owner must keep the original reservation.
#[derive(Debug)]
pub enum ResidentReserveError {
    Refused(io::Error),
    Unreleased(io::Error),
}

impl From<io::Error> for ResidentReserveError {
    fn from(error: io::Error) -> Self {
        Self::Refused(error)
    }
}

impl ResidentPixels {
    /// Convenience for direct probes without a budget. Accounted users
    /// must use reserve_tracked to distinguish an incomplete rollback.
    pub fn reserve(length: usize, allowance: usize) -> io::Result<Self> {
        Self::reserve_tracked(length, allowance).map_err(|error| match error {
            ResidentReserveError::Refused(e) | ResidentReserveError::Unreleased(e) => e,
        })
    }
}

#[cfg(not(target_os = "linux"))]
pub struct ResidentPixels(std::convert::Infallible);

#[cfg(not(target_os = "linux"))]
impl ResidentPixels {
    pub fn extent(_: usize) -> io::Result<usize> {
        Err(io::ErrorKind::Unsupported.into())
    }

    pub fn reserve_tracked(_: usize, _: usize) -> Result<Self, ResidentReserveError> {
        Err(io::Error::from(io::ErrorKind::Unsupported).into())
    }

    pub fn release(self) -> io::Result<()> {
        match self.0 {}
    }

    pub fn bytes(&self) -> &[u8] {
        match self.0 {}
    }

    pub fn bytes_mut(&mut self) -> &mut [u8] {
        match self.0 {}
    }
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
pub use linux::intake;
#[cfg(target_os = "linux")]
pub use linux::{ResidentPixels, pins::PinFailure};

#[cfg(target_os = "linux")]
mod linux {
    #[cfg(target_arch = "x86_64")]
    pub mod intake;
    pub(super) mod pins;
    use super::{ResidentReserveError, io};

    pub(super) fn rollback(cause: io::Error, result: io::Result<()>) -> ResidentReserveError {
        match result {
            Ok(()) => ResidentReserveError::Refused(cause),
            Err(error) => ResidentReserveError::Unreleased(error),
        }
    }

    // SAFETY: the caller owns exactly this mapping and has retired every borrow.
    unsafe fn unmap(address: *mut libc::c_void, extent: usize) -> io::Result<()> {
        // SAFETY: callers give exactly one owned extent. Either no Rust
        // pointer was constructed, or the last owner is being consumed.
        if unsafe { libc::munmap(address, extent) } == 0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    }
    use std::ptr::NonNull;

    /// A page-aligned destination charged before allocation. Its size never
    /// changes. Only the owner of an exclusive borrow can write to it.
    pub struct ResidentPixels {
        base: NonNull<libc::c_void>,
        extent: usize,
        visible: usize,
        pin: Option<pins::Slot>,
        #[cfg(target_arch = "x86_64")]
        intake: Option<Box<intake::Destination>>,
    }

    // SAFETY: moving the owner leaves the mapping intact. A helper can
    // write only after begin takes &mut and disables slice access. Only
    // its matching completion can reopen access after write protection.
    unsafe impl Send for ResidentPixels {}
    // SAFETY: shared references expose only immutable slices. Unmapping
    // requires the last owner to drop, after all such borrows have ended.
    unsafe impl Sync for ResidentPixels {}

    pub(super) fn rounded(length: usize, page: usize) -> io::Result<usize> {
        if !(1..=33_177_600).contains(&length) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        if !page.is_power_of_two() || page < 4096 {
            return Err(io::ErrorKind::Unsupported.into());
        }
        length
            .checked_next_multiple_of(page)
            .filter(|&n| n <= isize::MAX as usize)
            .ok_or_else(|| io::ErrorKind::InvalidInput.into())
    }

    impl ResidentPixels {
        /// Number of bytes the mapping and its lock need on this host.
        /// The owner accounts for the full extent before allocating.
        pub fn extent(length: usize) -> io::Result<usize> {
            // SAFETY: sysconf takes a constant and no pointers.
            let raw = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
            let page = usize::try_from(raw).map_err(|_| io::ErrorKind::Unsupported)?;
            rounded(length, page)
        }

        /// Refuse a short reservation, unavailable page lock or unsupported
        /// page size. No change to the process limit and no unlocked fallback.
        pub fn reserve_tracked(
            length: usize,
            allowance: usize,
        ) -> Result<Self, ResidentReserveError> {
            let extent = Self::extent(length)?;
            if extent > allowance {
                return Err(io::Error::from(io::ErrorKind::InvalidInput).into());
            }
            // SAFETY: a fresh, zero-initialized anonymous range. No fixed
            // address, shared mapping, file or executable permission.
            let address = unsafe {
                libc::mmap(
                    std::ptr::null_mut(),
                    extent,
                    libc::PROT_READ | libc::PROT_WRITE,
                    libc::MAP_PRIVATE | libc::MAP_ANONYMOUS,
                    -1,
                    0,
                )
            };
            if address == libc::MAP_FAILED {
                return Err(io::Error::last_os_error().into());
            }
            let Some(base) = NonNull::new(address) else {
                return Err(rollback(
                    io::ErrorKind::OutOfMemory.into(),
                    // SAFETY: a valid extent at zero, with no owner or slices yet.
                    unsafe { unmap(address, extent) },
                ));
            };
            let storage = Self {
                base,
                extent,
                visible: length,
                pin: None,
                #[cfg(target_arch = "x86_64")]
                intake: None,
            };
            // SAFETY: these calls cover exactly the pages the mapping owns.
            // The owner guard unmaps on every error. Child launches should
            // not copy private pixels into the pre-exec address space.
            if unsafe { libc::madvise(address, extent, libc::MADV_WIPEONFORK) } != 0
                || unsafe { libc::mlock(address, extent) } != 0
            {
                let error = io::Error::last_os_error();
                return Err(rollback(error, storage.release()));
            }
            Ok(storage)
        }

        /// Consume the last owner. A failed unmap must not be counted
        /// as a released reservation or retried against a reused address.
        pub fn release(self) -> io::Result<()> {
            let mut mapping = std::mem::ManuallyDrop::new(self);
            mapping.release_inner()
        }

        // This owner has no remaining borrows. Failed deregistration
        // leaves the mapping intact and the outer debit outstanding.
        fn release_inner(&mut self) -> io::Result<()> {
            if let Some(slot) = self.pin.take() {
                slot.remove()?;
            }
            #[cfg(target_arch = "x86_64")]
            drop(self.intake.take());
            // SAFETY: only release (with Drop disarmed) and Drop call this.
            unsafe { unmap(self.base.as_ptr(), self.extent) }
        }

        pub fn bytes(&self) -> &[u8] {
            #[cfg(target_arch = "x86_64")]
            assert!(self.intake.as_ref().is_none_or(|d| !d.writing));
            // SAFETY: the initialized, mapped prefix lives at least as long
            // as this borrow, and there is no other path to a writable alias.
            unsafe { std::slice::from_raw_parts(self.base.as_ptr().cast(), self.visible) }
        }

        pub fn bytes_mut(&mut self) -> &mut [u8] {
            #[cfg(target_arch = "x86_64")]
            assert!(self.intake.is_none(), "intake destination");
            // SAFETY: the unique borrow excludes all readers and spans only
            // the checked payload. Padding is never handed to the receiver.
            unsafe { std::slice::from_raw_parts_mut(self.base.as_ptr().cast(), self.visible) }
        }
    }

    impl Drop for ResidentPixels {
        fn drop(&mut self) {
            let _ = self.release_inner();
        }
    }
}
#[cfg(all(target_os = "linux", test))]
#[path = "../tests/support/resident_rounding.rs"]
mod tests;
