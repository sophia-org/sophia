//! Experimental producer source, never an immutable buffer. No borrowed pixels.
use crate::mapping::Mapping;
use rustix::fs::{SealFlags, fcntl_get_seals};
use std::{fs, io, os::fd::AsFd};

/// The fixed test bar owns the only producer mapping. Its trusted launcher
/// binds the descriptor to the role before exec and keeps readers separate.
/// File properties cannot authenticate that binding. Never fork this owner.
pub struct PullSource(pub(crate) Mapping);

impl PullSource {
    pub const BYTES: usize = 1920 * 24 * 4;

    /// Check the inherited access mode before reopening. A read-only handle
    /// may otherwise reopen writable via procfs. The caller keeps the launch
    /// descriptor open and stable until exit. No arbitrary raw fd is adopted.
    pub fn inherited(fd: i32) -> io::Result<Self> {
        Self::fixed(fd, Self::BYTES)
    }

    pub(crate) fn fixed(fd: i32, size: usize) -> io::Result<Self> {
        let invalid = || io::Error::from(io::ErrorKind::InvalidInput);
        if fd < 3 {
            return Err(invalid());
        }
        let path = format!("/proc/self/fd/{fd}");
        let name = fs::read_link(&path)?;
        if !name.as_os_str().as_encoded_bytes().starts_with(b"/memfd:") {
            return Err(invalid());
        }
        let info = fs::read_to_string(format!("/proc/self/fdinfo/{fd}"))?;
        let flags = info
            .lines()
            .find_map(|s| s.strip_prefix("flags:"))
            .ok_or_else(invalid)?;
        let flags = u32::from_str_radix(flags.trim(), 8).map_err(|_| invalid())?;
        if flags & rustix::fs::OFlags::ACCMODE.bits() != rustix::fs::OFlags::RDWR.bits() {
            return Err(invalid());
        }
        let file = fs::OpenOptions::new().read(true).write(true).open(path)?;
        let seals = fcntl_get_seals(&file)?;
        let fixed = SealFlags::GROW | SealFlags::SHRINK | SealFlags::SEAL;
        if seals != fixed || file.metadata()?.len() != size as u64 {
            return Err(invalid());
        }
        Ok(Self(Mapping::new(file.as_fd(), size)?))
    }

    pub fn paint(&mut self, pixel: impl FnMut(usize) -> [u8; 4]) {
        self.0.paint(pixel);
    }
}

#[cfg(target_arch = "x86_64")]
#[path = "pull_peer.rs"]
mod peer;
