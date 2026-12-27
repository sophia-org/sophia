//! Pixel memory that its reader makes and one client writes: the Create and
//! Secure steps of `docs/sophia-shared-pixel-memory.md`. It states no guarantee
//! of the host. Who may have such memory is the caller's policy.
use std::io;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
#[cfg(target_os = "linux")]
use std::os::fd::{AsRawFd, FromRawFd};
use std::ptr::NonNull;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

/// Four slots of one 3840 by 2160 frame, each with its header.
pub const MAX_PIXEL_SOURCE: usize = 4 * (4096 + 33_177_600);

/// Created and backed, not yet readable here.
pub struct PixelSource {
    file: OwnedFd,
    #[cfg(target_os = "linux")]
    length: usize,
}

/// Secured. The mapping is read-only, and another process writes behind it.
pub struct PixelView {
    mapping: Mapping,
    source: PixelSource,
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
struct Mapping {
    address: NonNull<libc::c_void>,
    length: usize,
}

// SAFETY: the mapping lives as long as the value and has a fixed size. It is
// only ever read, and only with atomic loads.
unsafe impl Send for Mapping {}
unsafe impl Sync for Mapping {}

impl PixelSource {
    /// No other host has a source for this yet.
    #[cfg(not(target_os = "linux"))]
    pub fn create(_length: usize) -> io::Result<Self> {
        Err(io::ErrorKind::Unsupported.into())
    }

    /// Zeroed memory of exactly `length` bytes, all of it backed.
    #[cfg(target_os = "linux")]
    pub fn create(length: usize) -> io::Result<Self> {
        if length == 0 || length > MAX_PIXEL_SOURCE || !length.is_multiple_of(4096) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        // SAFETY: a constant NUL-terminated name and valid memfd flags.
        let file = unsafe {
            libc::memfd_create(
                c"sophia-pixels".as_ptr(),
                libc::MFD_CLOEXEC | libc::MFD_ALLOW_SEALING,
            )
        };
        if file < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: memfd_create returned a new descriptor owned by this call.
        let file = unsafe { OwnedFd::from_raw_fd(file) };
        let source = Self { file, length };
        source.allocate()?;
        source.seal(libc::F_SEAL_GROW | libc::F_SEAL_SHRINK)?;
        Ok(source)
    }

    /// For the one message to the one client. It allows writing.
    pub fn handle(&self) -> BorrowedFd<'_> {
        self.file.as_fd()
    }

    #[cfg(not(target_os = "linux"))]
    pub fn secure(self) -> io::Result<PixelView> {
        Err(io::ErrorKind::Unsupported.into())
    }

    /// Call it once the client has made its mapping: no handle gives a writable
    /// one afterwards. A source that came from a view is protected already. The time it takes grows with the length. On an error the
    /// memory was not mapped here and must not be used.
    #[cfg(target_os = "linux")]
    pub fn secure(self) -> io::Result<PixelView> {
        let all =
            libc::F_SEAL_GROW | libc::F_SEAL_SHRINK | libc::F_SEAL_FUTURE_WRITE | libc::F_SEAL_SEAL;
        // F_SEAL_SEAL refuses every later seal, also one that is there.
        if self.seals()? & all != all {
            self.seal(libc::F_SEAL_FUTURE_WRITE | libc::F_SEAL_SEAL)?;
            if self.seals()? & all != all {
                return Err(io::ErrorKind::PermissionDenied.into());
            }
        }
        self.allocate()?;
        self.require_backing()?;
        // SAFETY: the kernel chooses the address of this new read-only mapping,
        // and the object can no longer change its size.
        let address = unsafe {
            libc::mmap(
                std::ptr::null_mut(),
                self.length,
                libc::PROT_READ,
                libc::MAP_SHARED,
                self.file.as_raw_fd(),
                0,
            )
        };
        if address == libc::MAP_FAILED {
            return Err(io::Error::last_os_error());
        }
        let address = NonNull::new(address).ok_or(io::ErrorKind::OutOfMemory)?;
        let mapping = Mapping {
            address,
            length: self.length,
        };
        for advice in [libc::MADV_DONTFORK, libc::MADV_POPULATE_READ] {
            // SAFETY: the range is exactly the mapping that `mapping` owns.
            if unsafe { libc::madvise(address.as_ptr(), self.length, advice) } != 0 {
                return Err(io::Error::last_os_error());
            }
        }
        Ok(PixelView {
            mapping,
            source: self,
        })
    }

    #[cfg(target_os = "linux")]
    fn seals(&self) -> io::Result<libc::c_int> {
        // SAFETY: this only inspects a live descriptor.
        let seals = unsafe { libc::fcntl(self.file.as_raw_fd(), libc::F_GET_SEALS) };
        if seals < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(seals)
    }

    #[cfg(target_os = "linux")]
    fn seal(&self, seals: libc::c_int) -> io::Result<()> {
        // SAFETY: a live descriptor and valid seal bits.
        if unsafe { libc::fcntl(self.file.as_raw_fd(), libc::F_ADD_SEALS, seals) } != 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    #[cfg(target_os = "linux")]
    fn allocate(&self) -> io::Result<()> {
        let length = self.length as libc::off_t;
        // SAFETY: a live descriptor and a checked length.
        if unsafe { libc::fallocate(self.file.as_raw_fd(), 0, 0, length) } != 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    /// Too few blocks show a gap. Enough of them prove nothing by themselves.
    #[cfg(target_os = "linux")]
    fn require_backing(&self) -> io::Result<()> {
        // SAFETY: zero is a valid stat, and fstat writes only this record.
        let mut status: libc::stat = unsafe { std::mem::zeroed() };
        // SAFETY: a live descriptor and a live record.
        if unsafe { libc::fstat(self.file.as_raw_fd(), &mut status) } != 0 {
            return Err(io::Error::last_os_error());
        }
        let backed = u64::try_from(status.st_blocks).unwrap_or(0) * 512;
        if status.st_size != self.length as libc::off_t || backed < self.length as u64 {
            return Err(io::ErrorKind::OutOfMemory.into());
        }
        Ok(())
    }
}

impl PixelView {
    pub fn length(&self) -> usize {
        self.mapping.length
    }

    /// Ends this mapping. The client keeps its own, and `secure` maps the same
    /// memory here again.
    pub fn into_source(self) -> PixelSource {
        self.source
    }

    /// The word at a slot's start, stored little-endian. Pixels that are read
    /// after it are not older than it. None: not a whole word inside.
    pub fn generation(&self, offset: usize) -> Option<u64> {
        let word = self.range(offset, 8)?.cast::<AtomicU64>();
        // SAFETY: `range` checked eight aligned bytes inside the live mapping.
        Some(u64::from_le(unsafe { (*word).load(Ordering::Acquire) }))
    }

    /// Copies pixels while the client may be writing them. A torn word is the
    /// client's own picture, and the second look at the generation finds it.
    /// Fence with `Acquire` between the last copy and that look. False: the
    /// range is not whole pixels inside, and nothing was copied.
    pub fn copy(&self, offset: usize, to: &mut [u8]) -> bool {
        if !to.len().is_multiple_of(4) {
            return false;
        }
        let Some(from) = self.range(offset, to.len()) else {
            return false;
        };
        let (words, tail) = to.as_chunks_mut::<8>();
        let source = from.cast::<AtomicU64>();
        for (index, word) in words.iter_mut().enumerate() {
            // SAFETY: `range` checked every whole word of `to`, aligned to
            // eight, inside the live mapping.
            *word = unsafe { (*source.add(index)).load(Ordering::Relaxed) }.to_ne_bytes();
        }
        if let Ok(tail) = <&mut [u8; 4]>::try_from(tail) {
            // SAFETY: the last four bytes of the same checked range.
            let last = unsafe { &*source.add(words.len()).cast::<AtomicU32>() };
            *tail = last.load(Ordering::Relaxed).to_ne_bytes();
        }
        true
    }

    fn range(&self, offset: usize, length: usize) -> Option<*const u8> {
        let inside = offset.is_multiple_of(8)
            && offset
                .checked_add(length)
                .is_some_and(|end| end <= self.mapping.length);
        // SAFETY: the offset lies inside the mapping or at its end.
        inside.then(|| unsafe {
            self.mapping
                .address
                .as_ptr()
                .cast::<u8>()
                .add(offset)
                .cast_const()
        })
    }
}

impl Drop for Mapping {
    fn drop(&mut self) {
        // SAFETY: this exact mapping is owned by self and no pointer leaves it.
        unsafe {
            libc::munmap(self.address.as_ptr(), self.length);
        }
    }
}
