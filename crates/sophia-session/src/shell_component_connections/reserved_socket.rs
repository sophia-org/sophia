//! Capture the filesystem identity immediately after binding each private
//! listener. Runtime must still pin and check the same object before spawn.
use std::io;
use std::os::unix::fs::{FileTypeExt, MetadataExt};
use std::path::Path;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct SocketIdentity {
    pub device: u64,
    pub inode: u64,
}

#[derive(Debug, Eq, PartialEq)]
pub(crate) struct ReservedSocket<'a> {
    pub path: &'a Path,
    pub identity: SocketIdentity,
}

impl SocketIdentity {
    pub(crate) fn capture(path: &Path) -> io::Result<Self> {
        let metadata = path.symlink_metadata()?;
        if !path.is_absolute()
            || !metadata.file_type().is_socket()
            || metadata.uid() != rustix::process::geteuid().as_raw()
            || metadata.mode() & 0o777 != 0o600
        {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        Ok(Self {
            device: metadata.dev(),
            inode: metadata.ino(),
        })
    }

    pub(crate) fn checked(self, path: &Path) -> io::Result<ReservedSocket<'_>> {
        if Self::capture(path)? != self {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(ReservedSocket {
            path,
            identity: self,
        })
    }
}
