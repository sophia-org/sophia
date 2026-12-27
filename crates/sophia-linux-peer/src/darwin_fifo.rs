//! A private, short-lived name permits two atomic opens on Darwin without
//! pipe2. Only the descriptors survive setup. No process-wide umask change.
use std::fs::{self, DirBuilder, File, Metadata, OpenOptions};
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::fs::{DirBuilderExt, FileTypeExt, MetadataExt, OpenOptionsExt};
use std::path::Path;

type MkfifoAt = unsafe extern "C" fn(libc::c_int, *const libc::c_char, libc::mode_t) -> libc::c_int;

pub(super) fn open() -> io::Result<(OwnedFd, OwnedFd)> {
    // mkfifoat itself only arrived with macOS 13. Keep the library loadable
    // and refuse if neither primitive is present.
    let symbol = super::darwin_symbol(c"mkfifoat")?.ok_or(io::ErrorKind::Unsupported)?;
    // SAFETY: sys/stat.h declares int mkfifoat(int, const char *, mode_t).
    let create = unsafe { std::mem::transmute::<*mut libc::c_void, MkfifoAt>(symbol) };
    let base = Path::new("/private/tmp");
    let parent = base.symlink_metadata()?;
    if !parent.is_dir()
        || parent.uid() != 0
        || (parent.mode() & 0o1000 == 0 && parent.mode() & 0o022 != 0)
    {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let mut nonce = [0; 16];
    crate::random(&mut nonce)?;
    let path = base.join(format!(".sophia-wake-{:032x}", u128::from_ne_bytes(nonce)));
    DirBuilder::new().mode(0o700).create(&path)?;
    let result = in_directory(&path, create);
    let removed = fs::remove_dir(path);
    let pair = result?;
    removed?;
    Ok(pair)
}

fn in_directory(path: &Path, create: MkfifoAt) -> io::Result<(OwnedFd, OwnedFd)> {
    let directory = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(path)?;
    let metadata = directory.metadata()?;
    // SAFETY: geteuid reads the effective uid and has no preconditions.
    let owner = unsafe { libc::geteuid() };
    if metadata.uid() != owner || metadata.mode() & 0o777 != 0o700 {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let dir = directory.as_raw_fd();
    // SAFETY: dir stays open and the relative name is a single NUL-terminated component.
    if unsafe { create(dir, c"wake".as_ptr(), 0o600) } != 0 {
        return Err(io::Error::last_os_error());
    }
    let result = open_ends(dir, owner);
    // SAFETY: remove just our FIFO, even when opening the second end failed.
    if unsafe { libc::unlinkat(dir, c"wake".as_ptr(), 0) } != 0 {
        return Err(io::Error::last_os_error());
    }
    let (reader, writer) = result?;
    if reader.metadata()?.nlink() != 0 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok((reader.into(), writer.into()))
}

fn open_ends(dir: libc::c_int, owner: u32) -> io::Result<(File, File)> {
    let end = |access| -> io::Result<File> {
        let flags = access | libc::O_NONBLOCK | libc::O_CLOEXEC | libc::O_NOFOLLOW;
        // SAFETY: dir is live, the name is NUL-terminated and O_CREAT is absent.
        let fd = unsafe { libc::openat(dir, c"wake".as_ptr(), flags) };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: openat returned a fresh descriptor.
        Ok(unsafe { File::from_raw_fd(fd) })
    };
    // With no reader a nonblocking FIFO writer would get ENXIO.
    let reader = end(libc::O_RDONLY)?;
    let writer = end(libc::O_WRONLY)?;
    same_fifo(&reader.metadata()?, &writer.metadata()?, owner)?;
    Ok((reader, writer))
}

fn same_fifo(a: &Metadata, b: &Metadata, owner: u32) -> io::Result<()> {
    for file in [a, b] {
        if !file.file_type().is_fifo()
            || file.uid() != owner
            || file.mode() & 0o777 != 0o600
            || file.nlink() != 1
            || (file.dev(), file.ino()) != (a.dev(), a.ino())
        {
            return Err(io::ErrorKind::InvalidData.into());
        }
    }
    Ok(())
}

#[path = "../tests/support/darwin_fifo.rs"]
mod tests;
