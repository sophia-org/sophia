//! Narrow safe adapter for querying classic DRI3 xshmfence file descriptors.

use std::os::fd::{AsRawFd, FromRawFd, IntoRawFd, OwnedFd};

#[cfg(not(target_os = "macos"))]
use rustix::fs::{SealFlags, fcntl_add_seals, fcntl_get_seals, fstat};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum XShmFenceQueryError {
    LibraryUnavailable,
    SymbolUnavailable,
    MapFailed,
    UnmapFailed,
    AllocationFailed,
    DescriptorCloneFailed,
    Unsealable,
    TooSmall,
}

impl XShmFenceQueryError {
    /// The word a log line gives as the cause.
    pub const fn cause(self) -> &'static str {
        match self {
            Self::LibraryUnavailable | Self::SymbolUnavailable => "library_unavailable",
            Self::MapFailed => "cannot_map",
            Self::UnmapFailed => "cannot_unmap",
            Self::AllocationFailed => "cannot_allocate",
            Self::DescriptorCloneFailed => "cannot_duplicate",
            Self::Unsealable => "cannot_seal",
            Self::TooSmall => "too_small",
        }
    }
}

impl core::fmt::Display for XShmFenceQueryError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for XShmFenceQueryError {}

/// Darwin has no file seals to keep an imported fence from shrinking.
#[cfg(target_os = "macos")]
pub fn admit(_fd: &OwnedFd) -> Result<(), XShmFenceQueryError> {
    Err(XShmFenceQueryError::Unsealable)
}

/// Checks a descriptor another process sent as a fence, before anything keeps
/// it. The seals stop its sender from shrinking the file, which would turn a
/// later access into SIGBUS, and from sealing it against our mappings. They
/// belong to the file, so every duplicate has them.
#[cfg(not(target_os = "macos"))]
pub fn admit(fd: &OwnedFd) -> Result<(), XShmFenceQueryError> {
    let wanted = SealFlags::SHRINK | SealFlags::SEAL;
    let sealed = fcntl_get_seals(fd).is_ok_and(|seals| seals.contains(wanted));
    if !sealed {
        fcntl_add_seals(fd, wanted).map_err(|_| XShmFenceQueryError::Unsealable)?;
    }
    // Only now can the size no longer fall.
    let size = fstat(fd)
        .map_err(|_| XShmFenceQueryError::TooSmall)?
        .st_size;
    if size < size_of::<i32>() as i64 {
        return Err(XShmFenceQueryError::TooSmall);
    }
    query(fd).map(|_| ())
}

/// A duplicate to map: libxshmfence closes the descriptor when mapping fails.
fn lend(fd: &OwnedFd) -> Result<OwnedFd, XShmFenceQueryError> {
    fd.try_clone()
        .map_err(|_| XShmFenceQueryError::DescriptorCloneFailed)
}

pub fn query(fd: &OwnedFd) -> Result<bool, XShmFenceQueryError> {
    type Map = unsafe extern "C" fn(i32) -> *mut core::ffi::c_void;
    type Query = unsafe extern "C" fn(*mut core::ffi::c_void) -> i32;
    type Unmap = unsafe extern "C" fn(*mut core::ffi::c_void) -> i32;

    // SAFETY: the library name is fixed and no constructors receive caller data.
    let library = unsafe { libloading::Library::new("libxshmfence.so.1") }
        .map_err(|_| XShmFenceQueryError::LibraryUnavailable)?;
    // SAFETY: these signatures are the stable libxshmfence C ABI.
    let map = unsafe { library.get::<Map>(b"xshmfence_map_shm\0") }
        .map_err(|_| XShmFenceQueryError::SymbolUnavailable)?;
    // SAFETY: these signatures are the stable libxshmfence C ABI.
    let query = unsafe { library.get::<Query>(b"xshmfence_query\0") }
        .map_err(|_| XShmFenceQueryError::SymbolUnavailable)?;
    // SAFETY: these signatures are the stable libxshmfence C ABI.
    let unmap = unsafe { library.get::<Unmap>(b"xshmfence_unmap_shm\0") }
        .map_err(|_| XShmFenceQueryError::SymbolUnavailable)?;
    let lent = lend(fd)?;
    // SAFETY: lent is open, and is given up below if the library closed it.
    let fence = unsafe { map(lent.as_raw_fd()) };
    if fence.is_null() {
        let _ = lent.into_raw_fd();
        return Err(XShmFenceQueryError::MapFailed);
    }
    // SAFETY: fence is the live mapping returned by xshmfence_map_shm.
    let signaled = unsafe { query(fence) } != 0;
    // SAFETY: fence is unmapped exactly once before the library is dropped.
    if unsafe { unmap(fence) } != 0 {
        return Err(XShmFenceQueryError::UnmapFailed);
    }
    Ok(signaled)
}

pub fn allocate() -> Result<OwnedFd, XShmFenceQueryError> {
    type Alloc = unsafe extern "C" fn() -> i32;
    // SAFETY: the library name is fixed and no constructors receive caller data.
    let library = unsafe { libloading::Library::new("libxshmfence.so.1") }
        .map_err(|_| XShmFenceQueryError::LibraryUnavailable)?;
    // SAFETY: this signature is the stable libxshmfence C ABI.
    let alloc = unsafe { library.get::<Alloc>(b"xshmfence_alloc_shm\0") }
        .map_err(|_| XShmFenceQueryError::SymbolUnavailable)?;
    // SAFETY: xshmfence_alloc_shm has no arguments and returns a new owned FD.
    let raw = unsafe { alloc() };
    if raw < 0 {
        return Err(XShmFenceQueryError::AllocationFailed);
    }
    // SAFETY: successful allocation returned a unique owned descriptor.
    Ok(unsafe { OwnedFd::from_raw_fd(raw) })
}

pub fn trigger(fd: &OwnedFd) -> Result<(), XShmFenceQueryError> {
    type Map = unsafe extern "C" fn(i32) -> *mut core::ffi::c_void;
    type Trigger = unsafe extern "C" fn(*mut core::ffi::c_void);
    type Unmap = unsafe extern "C" fn(*mut core::ffi::c_void) -> i32;
    // SAFETY: the library name is fixed and no constructors receive caller data.
    let library = unsafe { libloading::Library::new("libxshmfence.so.1") }
        .map_err(|_| XShmFenceQueryError::LibraryUnavailable)?;
    // SAFETY: these signatures are the stable libxshmfence C ABI.
    let map = unsafe { library.get::<Map>(b"xshmfence_map_shm\0") }
        .map_err(|_| XShmFenceQueryError::SymbolUnavailable)?;
    // SAFETY: these signatures are the stable libxshmfence C ABI.
    let trigger = unsafe { library.get::<Trigger>(b"xshmfence_trigger\0") }
        .map_err(|_| XShmFenceQueryError::SymbolUnavailable)?;
    // SAFETY: these signatures are the stable libxshmfence C ABI.
    let unmap = unsafe { library.get::<Unmap>(b"xshmfence_unmap_shm\0") }
        .map_err(|_| XShmFenceQueryError::SymbolUnavailable)?;
    let lent = lend(fd)?;
    // SAFETY: lent is open, and is given up below if the library closed it.
    let fence = unsafe { map(lent.as_raw_fd()) };
    if fence.is_null() {
        let _ = lent.into_raw_fd();
        return Err(XShmFenceQueryError::MapFailed);
    }
    // SAFETY: fence is the live mapping returned by xshmfence_map_shm.
    unsafe { trigger(fence) };
    // SAFETY: fence is unmapped exactly once.
    if unsafe { unmap(fence) } != 0 {
        return Err(XShmFenceQueryError::UnmapFailed);
    }
    Ok(())
}
