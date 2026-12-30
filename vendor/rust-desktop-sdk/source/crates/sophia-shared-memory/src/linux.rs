//! Linux file seals. Keep mappings private to this adapter.
#![allow(unsafe_code)]
use crate::{Error, Result, SourceError};
use std::fs::File;
use std::os::fd::{AsFd, AsRawFd, BorrowedFd, FromRawFd, OwnedFd};
use std::os::unix::fs::FileExt;
use std::ptr::NonNull;

const SIZE: i32 = libc::F_SEAL_GROW | libc::F_SEAL_SHRINK;
const FIXED: i32 = SIZE | libc::F_SEAL_WRITE | libc::F_SEAL_SEAL;
const RING: i32 = SIZE | libc::F_SEAL_FUTURE_WRITE | libc::F_SEAL_SEAL;

fn os_error() -> Error {
    std::io::Error::last_os_error().into()
}

fn seal(fd: &OwnedFd, flags: i32) -> Result<()> {
    // SAFETY: the descriptor is borrowed, F_ADD_SEALS takes an integer argument.
    if unsafe { libc::fcntl(fd.as_raw_fd(), libc::F_ADD_SEALS, flags) } != 0 {
        return Err(os_error());
    }
    Ok(())
}

// Classify the new receiver's setup errors without changing the legacy
// frozen and four-seal readers' public error contract.
fn check_seals(fd: &OwnedFd, required: i32) -> std::result::Result<(), SourceError> {
    // SAFETY: each fcntl borrows the live descriptor and takes no third argument.
    let fd_flags = unsafe { libc::fcntl(fd.as_raw_fd(), libc::F_GETFD) };
    if fd_flags < 0 {
        return Err(SourceError::System(std::io::Error::last_os_error()));
    }
    if fd_flags & libc::FD_CLOEXEC == 0 {
        return Err(SourceError::Invalid);
    }
    // SAFETY: the descriptor is owned and remains live throughout the call.
    let flags = unsafe { libc::fcntl(fd.as_raw_fd(), libc::F_GET_SEALS) };
    if flags < 0 {
        let e = std::io::Error::last_os_error();
        return Err(if e.raw_os_error() == Some(libc::EINVAL) {
            SourceError::BadSeals
        } else {
            SourceError::System(e)
        });
    }
    if flags & required != required {
        return Err(SourceError::BadSeals);
    }
    Ok(())
}

fn checked_file(fd: OwnedFd, len: usize) -> std::result::Result<File, SourceError> {
    let file = File::from(fd);
    let metadata = file.metadata().map_err(SourceError::System)?;
    if !metadata.is_file() {
        return Err(SourceError::Invalid);
    }
    if metadata.len() != len as u64 {
        return Err(SourceError::WrongLength);
    }
    Ok(file)
}

fn validate(fd: OwnedFd, len: usize, required: i32) -> Result<File> {
    check_seals(&fd, required).map_err(|_| Error::Invalid)?;
    checked_file(fd, len).map_err(|e| match e {
        SourceError::System(e) => Error::System(e),
        _ => Error::Invalid,
    })
}

pub(super) fn import_r10(fd: OwnedFd, len: usize) -> std::result::Result<File, SourceError> {
    // SAFETY: F_GETFL only queries the open file description.
    let flags = unsafe { libc::fcntl(fd.as_raw_fd(), libc::F_GETFL) };
    if flags < 0 {
        return Err(SourceError::System(std::io::Error::last_os_error()));
    }
    if flags & libc::O_PATH != 0
        || !matches!(flags & libc::O_ACCMODE, libc::O_RDONLY | libc::O_RDWR)
    {
        return Err(SourceError::Invalid);
    }
    check_seals(&fd, SIZE)?;
    checked_file(fd, len)
}

struct Map {
    addr: NonNull<u8>,
    len: usize,
}
impl Map {
    fn new(file: BorrowedFd<'_>, len: usize, prot: i32) -> Result<Self> {
        // SAFETY: the caller has verified the fixed extent, the kernel selects the address.
        let ptr = unsafe {
            libc::mmap(
                std::ptr::null_mut(),
                len,
                prot,
                libc::MAP_SHARED,
                file.as_raw_fd(),
                0,
            )
        };
        if ptr == libc::MAP_FAILED {
            return Err(os_error());
        }
        let Some(addr) = NonNull::new(ptr.cast()) else {
            // SAFETY: this successful mapping is not usable as a Rust slice.
            unsafe { libc::munmap(ptr, len) };
            return Err(Error::Invalid);
        };
        let map = Self { addr, len };
        // SAFETY: the new writable view must stay exclusive across fork.
        if prot & libc::PROT_WRITE != 0
            && unsafe { libc::madvise(ptr, len, libc::MADV_DONTFORK) } != 0
        {
            return Err(os_error());
        }
        Ok(map)
    }
}
impl Drop for Map {
    fn drop(&mut self) {
        // SAFETY: the owner outlives all borrows of this exact mapping.
        unsafe { libc::munmap(self.addr.as_ptr().cast(), self.len) };
    }
}

pub(super) struct Writer {
    map: Map,
    fd: Option<OwnedFd>,
}
impl Writer {
    pub fn new(len: usize) -> Result<Self> {
        // SAFETY: valid static name. Adopt the fresh descriptor exactly once.
        let raw = unsafe {
            libc::memfd_create(
                c"sophia-memory".as_ptr(),
                libc::MFD_ALLOW_SEALING | libc::MFD_CLOEXEC,
            )
        };
        if raw < 0 {
            return Err(os_error());
        }
        let fd = unsafe { OwnedFd::from_raw_fd(raw) };
        // SAFETY: bounded length, newly created regular file.
        if unsafe { libc::fallocate(raw, 0, 0, len as libc::off_t) } != 0 {
            return Err(os_error());
        }
        seal(&fd, SIZE)?;
        let map = Map::new(fd.as_fd(), len, libc::PROT_READ | libc::PROT_WRITE)?;
        Ok(Self { map, fd: Some(fd) })
    }
    pub fn ring(len: usize) -> Result<Self> {
        let writer = Self::new(len)?;
        seal(writer.fd.as_ref().ok_or(Error::Invalid)?, RING & !SIZE)?;
        Ok(writer)
    }
    pub fn bytes_mut(&mut self) -> &mut [u8] {
        // SAFETY: sole writable mapping, pinned by size seals. No handle is
        // exported until future writes through other handles have been sealed.
        unsafe { std::slice::from_raw_parts_mut(self.map.addr.as_ptr(), self.map.len) }
    }
    pub fn freeze(self) -> Result<Frozen> {
        let len = self.map.len;
        drop(self.map);
        let fd = self.fd.ok_or(Error::Invalid)?;
        seal(&fd, FIXED & !SIZE)?;
        Frozen::import(fd, len)
    }
    pub fn reader(&mut self) -> Result<Reader> {
        // Keep only the fork-excluded mapping in the producer. The registered
        // reader takes the existing sealed descriptor before any child starts.
        Reader::import(self.fd.take().ok_or(Error::Busy)?, self.map.len)
    }
}

pub(super) struct Frozen {
    map: Map,
    file: File,
}
// SAFETY: no alias can change the sealed backing. Drop requires exclusive ownership.
unsafe impl Send for Frozen {}
unsafe impl Sync for Frozen {}
impl Frozen {
    pub fn import(fd: OwnedFd, len: usize) -> Result<Self> {
        let file = validate(fd, len, FIXED)?;
        let map = Map::new(file.as_fd(), len, libc::PROT_READ)?;
        Ok(Self { map, file })
    }
    pub fn bytes(&self) -> &[u8] {
        // SAFETY: fixed size and WRITE seal were verified before mapping.
        unsafe { std::slice::from_raw_parts(self.map.addr.as_ptr(), self.map.len) }
    }
    pub fn descriptor(&self) -> BorrowedFd<'_> {
        self.file.as_fd()
    }
}

pub(super) struct Reader(File);
impl Reader {
    pub fn import(fd: OwnedFd, len: usize) -> Result<Self> {
        validate(fd, len, RING).map(Self)
    }
    pub fn descriptor(&self) -> BorrowedFd<'_> {
        self.0.as_fd()
    }
    pub fn read(&self, offset: usize, dst: &mut [u8]) -> Result<()> {
        if self.0.read_at(dst, offset as u64)? != dst.len() {
            return Err(Error::Changed);
        }
        Ok(())
    }
}

#[cfg(target_has_atomic = "64")]
/// Only the issuer establishes fixed backing and producer exclusivity.
/// A length check cannot establish either property.
pub(super) struct ApplicationMap(Map);

#[cfg(target_has_atomic = "64")]
impl ApplicationMap {
    pub(super) fn new(fd: OwnedFd, len: usize) -> std::result::Result<Self, SourceError> {
        let file = File::from(fd);
        if file.metadata().map_err(SourceError::System)?.len() != len as u64 {
            return Err(SourceError::WrongLength);
        }
        let map =
            Map::new(file.as_fd(), len, libc::PROT_READ | libc::PROT_WRITE).map_err(
                |e| match e {
                    Error::System(e) => SourceError::System(e),
                    _ => SourceError::Invalid,
                },
            )?;
        drop(file);
        Ok(Self(map))
    }

    pub(super) fn slot(
        &mut self,
        offset: usize,
        capacity: usize,
    ) -> (&std::sync::atomic::AtomicU64, &mut [u8]) {
        use std::sync::atomic::AtomicU64;
        let pixels = offset + 4096;
        assert!(pixels + capacity <= self.0.len && offset.is_multiple_of(4096));
        // SAFETY: the header is page aligned and disjoint from the bounded
        // image. The authenticated source has a fixed extent and one writer.
        // The mutable borrow keeps the mapping alive and excludes a second
        // borrow. Neither padding nor reserved words are made accessible.
        unsafe {
            let base = self.0.addr.as_ptr();
            let word = AtomicU64::from_ptr(base.add(offset).cast());
            (
                word,
                std::slice::from_raw_parts_mut(base.add(pixels), capacity),
            )
        }
    }
}

#[cfg(all(feature = "experimental-pixel-pull", target_has_atomic = "64"))]
impl ApplicationMap {
    pub(super) fn pull(fd: OwnedFd, len: usize) -> std::result::Result<Self, SourceError> {
        if !(4..=crate::MAX_BYTES).contains(&len) || !len.is_multiple_of(4) {
            return Err(SourceError::Invalid);
        }
        let fixed = SIZE | libc::F_SEAL_SEAL;
        check_seals(&fd, fixed)?;
        // SAFETY: both operations borrow the live descriptor without an argument.
        let (flags, seals) = unsafe {
            (
                libc::fcntl(fd.as_raw_fd(), libc::F_GETFL),
                libc::fcntl(fd.as_raw_fd(), libc::F_GET_SEALS),
            )
        };
        if flags < 0 || flags & libc::O_ACCMODE != libc::O_RDWR || seals != fixed {
            return Err(SourceError::Invalid);
        }
        Self::new(checked_file(fd, len)?.into(), len)
    }

    pub(super) fn pixels(&mut self) -> &mut [u8] {
        // SAFETY: authenticated SessionSource guarantees one writer and
        // exclusive access during paint. Fixed length and seals checked above.
        unsafe { std::slice::from_raw_parts_mut(self.0.addr.as_ptr(), self.0.len) }
    }
}
