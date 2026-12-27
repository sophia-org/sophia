//! Positioned reads into an owner's reserved destination. The caller
//! authenticates the source and owns all admission, deadline and copy state.
use crate::{Layout, MAX_BYTES};
use std::io;

/// The owner checks cancellation and its original deadline between units.
pub const MAX_READ_BYTES: usize = 1024 * 1024;
const APPLICATION_MAX: usize = 33_177_600;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SourceRole {
    /// The shipping shell ring permits a single slot.
    ShellR10,
    /// Version 1 shell, two to four slots, up to 4 MiB per slot.
    Shell,
    /// Version 1 application, two to four slots, up to 33,177,600 bytes per slot.
    Application,
}

/// A checked logical extent. Host allocation rounding is separate.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SourceLayout {
    role: SourceRole,
    layout: Layout,
}

#[derive(Debug)]
pub enum SourceError {
    /// Invalid geometry, role, descriptor mode or read range.
    Invalid,
    /// Size seals are missing or unavailable.
    BadSeals,
    /// The file does not have the exact logical source size.
    WrongLength,
    /// Fewer bytes arrived than requested. Never retry a suffix.
    ShortRead,
    /// A host operation failed, including interruption.
    System(io::Error),
    Unsupported,
}

impl SourceLayout {
    /// Select the role and maximum bytes per slot from the local grant.
    /// The caller checks the grant's slot count and total budgets separately.
    pub fn new(
        role: SourceRole,
        slots: usize,
        capacity: usize,
        max_slot_bytes: usize,
    ) -> Result<Self, SourceError> {
        if role != SourceRole::ShellR10 && slots < 2 {
            return Err(SourceError::Invalid);
        }
        let ceiling = match role {
            SourceRole::ShellR10 | SourceRole::Shell => MAX_BYTES,
            SourceRole::Application => APPLICATION_MAX,
        };
        let layout = Layout::bounded(slots, capacity, ceiling.min(max_slot_bytes))
            .map_err(|_| SourceError::Invalid)?;
        Ok(Self { role, layout })
    }

    pub(crate) fn role(self) -> SourceRole {
        self.role
    }
    #[cfg(all(target_os = "linux", target_has_atomic = "64"))]
    pub(crate) fn capacity(self) -> usize {
        self.layout.capacity()
    }
    pub fn source_bytes(self) -> usize {
        self.layout.source_bytes()
    }
    pub fn slot_extent(self) -> usize {
        self.layout.source_bytes() / self.layout.slots()
    }
    pub fn slot_offset(self, slot: usize) -> Result<u64, SourceError> {
        if slot >= self.layout.slots() {
            return Err(SourceError::Invalid);
        }
        Ok((slot * self.slot_extent()) as u64)
    }
}

/// A checked r10 source, shareable by reference or Arc. Keep the source
/// reservation alive until the last user's reader has been dropped.
/// No mapped bytes, authority, deadline or guarantee of read duration.
#[derive(Debug)]
pub struct SourceReader {
    #[cfg(target_os = "linux")]
    file: std::fs::File,
    layout: SourceLayout,
}

impl SourceReader {
    /// Consumes the descriptor on every outcome. Linux checks close-on-exec,
    /// readable access, the two size seals, regular type and exact length.
    /// Never import a client descriptor for a version 1 ring.
    #[cfg(unix)]
    pub fn import_r10(fd: std::os::fd::OwnedFd, layout: SourceLayout) -> Result<Self, SourceError> {
        if layout.role() != SourceRole::ShellR10 {
            return Err(SourceError::Invalid);
        }
        #[cfg(target_os = "linux")]
        {
            let file = crate::platform::import_r10(fd, layout.source_bytes())?;
            Ok(Self { file, layout })
        }
        #[cfg(not(target_os = "linux"))]
        {
            drop(fd);
            Err(SourceError::Unsupported)
        }
    }

    pub fn layout(&self) -> SourceLayout {
        self.layout
    }

    /// One positioned read of 1..=MAX_READ_BYTES at any in-range offset,
    /// including the generation word. No retries, allocation or shared cursor.
    /// On error discard the entire attempted image, including any changed
    /// prefix of dst. The caller checks both generations and orders the reads.
    pub fn read_at(&self, offset: u64, dst: &mut [u8]) -> Result<(), SourceError> {
        #[cfg(target_os = "linux")]
        {
            use std::os::unix::fs::FileExt;
            read_unit(self.layout, offset, dst, |dst, offset| {
                self.file.read_at(dst, offset)
            })
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = (offset, dst);
            Err(SourceError::Unsupported)
        }
    }
}

#[cfg(any(target_os = "linux", test))]
fn read_unit(
    layout: SourceLayout,
    offset: u64,
    dst: &mut [u8],
    read: impl FnOnce(&mut [u8], u64) -> io::Result<usize>,
) -> Result<(), SourceError> {
    if !(1..=MAX_READ_BYTES).contains(&dst.len())
        || offset
            .checked_add(dst.len() as u64)
            .is_none_or(|end| end > layout.source_bytes() as u64)
    {
        return Err(SourceError::Invalid);
    }
    match read(dst, offset) {
        Ok(n) if n == dst.len() => Ok(()),
        Ok(_) => Err(SourceError::ShortRead),
        Err(e) => Err(SourceError::System(e)),
    }
}

#[cfg(test)]
#[path = "../tests/support/read_unit.rs"]
mod tests;
