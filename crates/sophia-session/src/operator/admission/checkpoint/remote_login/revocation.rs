//! One installation has one registration. Keep its retired keys outside the
//! rotating checkpoint, including when the registration is replaced.
use super::*;
use rustix::fs::{AtFlags, inotify, statat};
use std::os::fd::AsRawFd;

fn directory(receipts: &File) -> io::Result<File> {
    let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC | OFlags::NOFOLLOW;
    let dir = File::from(openat(receipts, "revoked", flags, Mode::empty())?);
    protected_pair(receipts, &dir)?;
    Ok(dir)
}

fn name(key: [u8; 32]) -> String {
    format!("{:x}", Sha256::digest(key))
}

pub(super) fn retire(receipts: &File, key: [u8; 32]) -> io::Result<()> {
    let dir = directory(receipts)?;
    // A retry must finish both syncs even if the first writer died after create.
    let flags =
        OFlags::RDONLY | OFlags::CREATE | OFlags::NONBLOCK | OFlags::CLOEXEC | OFlags::NOFOLLOW;
    let record = File::from(openat(&dir, name(key), flags, Mode::RUSR | Mode::WUSR)?);
    protected(&record)?;
    record.sync_all()?;
    dir.sync_all()
}

fn check(dir: &File, pins: &Selection) -> io::Result<()> {
    pins.validate()?;
    for key in [Some(pins.device_key), pins.agent.map(|a| a.key)]
        .into_iter()
        .flatten()
    {
        if !matches!(
            statat(dir, name(key), AtFlags::SYMLINK_NOFOLLOW),
            Err(rustix::io::Errno::NOENT)
        ) {
            return Err(denied());
        }
    }
    Ok(())
}

pub(super) fn preflight(receipts: &File, pins: &Selection) -> io::Result<()> {
    check(&directory(receipts)?, pins)
}

pub(super) fn watch(receipts: &File, pins: &Selection) -> io::Result<OwnedFd> {
    use inotify::WatchFlags as W;
    let dir = directory(receipts)?;
    let fd = inotify::init(inotify::CreateFlags::CLOEXEC)?;
    // Watch the pinned directory before checking the keys. Any edit, watch
    // loss or overflow wakes the relay owner and ends this operation.
    inotify::add_watch(
        &fd,
        format!("/proc/self/fd/{}", dir.as_raw_fd()),
        W::ONLYDIR
            | W::CREATE
            | W::MOVE
            | W::DELETE
            | W::ATTRIB
            | W::MODIFY
            | W::MOVE_SELF
            | W::DELETE_SELF,
    )?;
    check(&dir, pins)?;
    Ok(fd)
}
