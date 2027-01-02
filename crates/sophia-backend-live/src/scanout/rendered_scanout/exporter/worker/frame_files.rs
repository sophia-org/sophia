//! The plane files of a finished frame, for a card that did not draw it (t552).
//!
//! The worker keeps the buffer. Another card can take the frame only through
//! its files, so they leave the worker with the result and live in the lease.

use std::io;
use std::os::fd::OwnedFd;

pub(super) type PlaneFiles = (u8, [Option<OwnedFd>; 4]);

/// Files that were asked for, or why there are none.
#[derive(Debug)]
pub(super) struct WorkerFrameFiles(io::Result<PlaneFiles>);

impl WorkerFrameFiles {
    pub(super) fn new(exported: io::Result<PlaneFiles>) -> Self {
        Self(exported)
    }

    /// Every caller gets its own files. They outlive the lease.
    pub(super) fn duplicate(&self) -> io::Result<PlaneFiles> {
        self.duplicate_with(OwnedFd::try_clone)
    }

    /// A refused plane closes the duplicates made before it.
    pub(super) fn duplicate_with(
        &self,
        mut duplicate: impl FnMut(&OwnedFd) -> io::Result<OwnedFd>,
    ) -> io::Result<PlaneFiles> {
        let (count, files) = self.0.as_ref().map_err(same_error)?;
        let planes = files
            .get(..usize::from(*count))
            .filter(|planes| !planes.is_empty())
            .ok_or(io::ErrorKind::InvalidData)?;
        let mut duplicates = [const { None }; 4];
        for (slot, file) in duplicates.iter_mut().zip(planes) {
            *slot = Some(duplicate(file.as_ref().ok_or(io::ErrorKind::InvalidData)?)?);
        }
        Ok((*count, duplicates))
    }
}

fn same_error(error: &io::Error) -> io::Error {
    error
        .raw_os_error()
        .map_or_else(|| error.kind().into(), io::Error::from_raw_os_error)
}
