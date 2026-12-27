//! Memory that its maker fills once, for one other process to read.
use std::io;
use std::os::fd::OwnedFd;

/// A file in memory with exactly these bytes. Nobody can change it afterwards,
/// its maker included: `SealedMapping::map` takes it.
#[cfg(target_os = "linux")]
pub fn sealed_file(bytes: &[u8]) -> io::Result<OwnedFd> {
    use std::io::Write;
    use std::os::fd::{AsRawFd, FromRawFd};
    if bytes.is_empty() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    // SAFETY: a constant NUL-terminated name and valid memfd flags.
    let file = unsafe {
        libc::memfd_create(
            c"sophia-picture".as_ptr(),
            libc::MFD_CLOEXEC | libc::MFD_ALLOW_SEALING,
        )
    };
    if file < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: memfd_create returned a new descriptor owned by this call.
    let mut file = unsafe { std::fs::File::from_raw_fd(file) };
    file.write_all(bytes)?;
    let seals = libc::F_SEAL_WRITE | libc::F_SEAL_GROW | libc::F_SEAL_SHRINK | libc::F_SEAL_SEAL;
    // SAFETY: a live descriptor and valid seal bits.
    if unsafe { libc::fcntl(file.as_raw_fd(), libc::F_ADD_SEALS, seals) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(file.into())
}

/// No test of this has run on another host yet.
#[cfg(not(target_os = "linux"))]
pub fn sealed_file(_bytes: &[u8]) -> io::Result<OwnedFd> {
    Err(io::ErrorKind::Unsupported.into())
}
