//! Two bar sources form one handoff. They must remain distinct even if
//! two different descriptor numbers were made by duplicating one file.
use super::LaunchChannel;
use rustix::fs::{OFlags, SealFlags, fcntl_get_seals, fcntl_getfl, fstat};
use rustix::io::{FdFlags, fcntl_getfd};
use std::io;
use std::os::fd::{AsFd, AsRawFd, OwnedFd};

fn validate([first, second]: [&impl AsFd; 2]) -> io::Result<()> {
    let identity = |file: std::os::fd::BorrowedFd<'_>| -> io::Result<_> {
        let required = SealFlags::GROW | SealFlags::SHRINK | SealFlags::SEAL;
        let seals = fcntl_get_seals(file)?;
        let stat = fstat(file)?;
        if file.as_raw_fd() < 3
            || !fcntl_getfd(file)?.contains(FdFlags::CLOEXEC)
            || fcntl_getfl(file)? & OFlags::ACCMODE != OFlags::RDWR
            || !seals.contains(required)
            || seals.intersects(SealFlags::WRITE | SealFlags::FUTURE_WRITE)
            || stat.st_size != 4 << 20
        {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        Ok((stat.st_dev, stat.st_ino))
    };
    if identity(first.as_fd())? == identity(second.as_fd())? {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    Ok(())
}

impl LaunchChannel {
    /// Check the entire set before either source is exposed.
    pub(crate) fn check_panel_sources(&self, files: [&std::fs::File; 2]) -> io::Result<()> {
        if self.companion_count() != 0 {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        validate(files)
    }
}

pub(super) fn inherit(
    command: &mut std::process::Command,
    launch: OwnedFd,
    sources: [OwnedFd; 2],
) -> io::Result<()> {
    validate(sources.each_ref())?;
    let [first, second] = sources.each_ref().map(AsRawFd::as_raw_fd);
    command.env("SOPHIA_PIXEL_SOURCE_FDS", format!("{first},{second}"));
    sophia_linux_peer::inherit_panel_sources_on_exec(command, launch, sources)
}
