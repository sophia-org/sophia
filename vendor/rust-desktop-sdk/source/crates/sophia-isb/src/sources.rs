//! The pixel sources of a bar on more than one output, draft shell revision 22.
//! Private to the experimental feature.
#![allow(unsafe_code)]
use crate::ExclusivePanel;
use std::{env, fs, io, os::unix::fs::MetadataExt};

const LIST: &str = "SOPHIA_PIXEL_SOURCE_FDS";
const SINGLE: &str = "SOPHIA_PIXEL_SOURCE_FD";
/// The most sources that the draft allows for one connection.
const MOST: usize = 3;

/// Decimal numbers with one comma between them, each 3 or more, none twice.
fn parse(list: &str) -> Option<Vec<i32>> {
    let mut fds = Vec::new();
    for part in list.split(',') {
        let fd = part.parse::<i32>().ok()?;
        // One spelling for each number: no sign, no leading zero.
        if fd < 3 || fd.to_string() != part || fds.contains(&fd) || fds.len() == MOST {
            return None;
        }
        fds.push(fd);
    }
    Some(fds)
}

/// # Safety
/// As [`ExclusivePanel::inherit_sources`].
unsafe fn inherit(list: &str) -> io::Result<Vec<ExclusivePanel>> {
    let invalid = || io::Error::from(io::ErrorKind::InvalidInput);
    let fds = parse(list).ok_or_else(invalid)?;
    let mut files = Vec::new();
    for fd in &fds {
        let file = fs::metadata(format!("/proc/self/fd/{fd}"))?;
        let file = (file.dev(), file.ino());
        // Two numbers of one file would be two writers of the same pixels.
        if files.contains(&file) {
            return Err(invalid());
        }
        files.push(file);
    }
    // SAFETY: the caller's promise, and each file is mapped once.
    let map = |fd| unsafe { ExclusivePanel::inherit(fd) };
    fds.into_iter().map(map).collect()
}

impl ExclusivePanel {
    /// Maps every source that the launcher names in `SOPHIA_PIXEL_SOURCE_FDS`,
    /// in that order. Source 1 is the first.
    ///
    /// # Safety
    /// As [`ExclusivePanel::inherit`], for every descriptor in the list. Call it
    /// once.
    ///
    /// # Errors
    /// A list that is absent, malformed or too long, a launch that also has
    /// `SOPHIA_PIXEL_SOURCE_FD`, one file under two numbers, or a file that is
    /// not a fixed writable source of [`ExclusivePanel::CAPACITY`] bytes. No
    /// mapping stays after an error.
    pub unsafe fn inherit_sources() -> io::Result<Vec<Self>> {
        let invalid = |_| io::Error::from(io::ErrorKind::InvalidInput);
        if env::var_os(SINGLE).is_some() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        // SAFETY: the caller's promise.
        unsafe { inherit(&env::var(LIST).map_err(invalid)?) }
    }

    /// A source that no launcher made, and a file that only reads it. The
    /// writable descriptor is closed, so nothing else can write the pixels.
    #[doc(hidden)]
    pub fn for_tests() -> io::Result<(Self, fs::File)> {
        use rustix::fs::{MemfdFlags, SealFlags, fcntl_add_seals, memfd_create};
        use std::os::fd::AsRawFd;
        let file = fs::File::from(memfd_create("source", MemfdFlags::ALLOW_SEALING)?);
        file.set_len(Self::CAPACITY as u64)?;
        let seals = SealFlags::GROW | SealFlags::SHRINK | SealFlags::SEAL;
        fcntl_add_seals(&file, seals)?;
        let reader = fs::File::open(format!("/proc/self/fd/{}", file.as_raw_fd()))?;
        // SAFETY: the file is new and this is its one writer.
        Ok((unsafe { Self::inherit(file.as_raw_fd()) }?, reader))
    }
}

#[cfg(test)]
#[path = "../tests/support/sources.rs"]
mod tests;
