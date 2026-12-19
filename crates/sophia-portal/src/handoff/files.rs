//! Files are selected locally. A remote peer supplies only a sealed snapshot.
use super::*;
use rustix::fs::{
    AtFlags, CWD, MemfdFlags, Mode, OFlags, SealFlags, fcntl_add_seals, fcntl_get_seals, linkat,
    memfd_create, openat, statat,
};
use sophia_portal_protocol::handoff::MAX_FILE;
use sophia_ring_transport::packet;
use std::{
    fs::File,
    io::Write,
    os::{
        fd::{AsFd, AsRawFd},
        unix::fs::{FileExt, MetadataExt},
    },
};

pub(super) enum Local {
    Open {
        directory: File,
        name: String,
        source: File,
        stamp: Stamp,
    },
    Save {
        directory: File,
        name: String,
    },
}

#[derive(PartialEq)]
pub(super) struct Stamp {
    size: u64,
    dev: u64,
    ino: u64,
    changed: (i64, i64),
}

fn stamp(f: &File) -> io::Result<Stamp> {
    let m = f.metadata()?;
    if !m.is_file() || m.nlink() != 1 || m.len() > MAX_FILE {
        return Err(invalid());
    }
    Ok(Stamp {
        size: m.len(),
        dev: m.dev(),
        ino: m.ino(),
        changed: (m.ctime(), m.ctime_nsec()),
    })
}

fn check(directory: &File, name: &str) -> io::Result<()> {
    if !directory.metadata()?.is_dir()
        || matches!(name, "" | "." | "..")
        || name.len() > 255
        || name.contains(['/', '\\', ':'])
        || name.chars().any(char::is_control)
    {
        return Err(invalid());
    }
    Ok(())
}

impl Item {
    /// Pin a single approved regular file before reading any of its contents.
    pub fn open(directory: &File, name: &str) -> io::Result<Self> {
        check(directory, name)?;
        let path = File::from(openat(
            directory,
            name,
            OFlags::PATH | OFlags::CLOEXEC | OFlags::NOFOLLOW,
            Mode::empty(),
        )?);
        let approved = stamp(&path)?;
        let source = File::open(format!("/proc/self/fd/{}", path.as_raw_fd()))?;
        if stamp(&source)? != approved {
            return Err(invalid());
        }
        Ok(Self(Kind::File(Local::Open {
            directory: directory.try_clone()?,
            name: name.to_owned(),
            source,
            stamp: approved,
        })))
    }
    /// Pin the destination directory. Publication still requires an unused name.
    pub fn save(directory: File, name: String) -> io::Result<Self> {
        check(&directory, &name)?;
        match statat(&directory, &name, AtFlags::SYMLINK_NOFOLLOW) {
            Err(rustix::io::Errno::NOENT) => Ok(Self(Kind::File(Local::Save { directory, name }))),
            Ok(_) => Err(io::ErrorKind::AlreadyExists.into()),
            Err(e) => Err(e.into()),
        }
    }
}

fn seals() -> SealFlags {
    SealFlags::WRITE | SealFlags::GROW | SealFlags::SHRINK | SealFlags::SEAL
}

// A save sender can close its end immediately after the one packet.
fn queued(side: &OwnedFd) -> io::Result<Option<usize>> {
    use rustix::net::{RecvFlags, recv};
    match recv(
        side,
        &mut [0u8; 1],
        RecvFlags::DONTWAIT | RecvFlags::PEEK | RecvFlags::TRUNC,
    ) {
        Err(rustix::io::Errno::AGAIN) => Ok(None),
        Ok((_, length)) => Ok(Some(length)),
        Err(e) => Err(e.into()),
    }
}

impl Local {
    pub(super) fn ready(&self, side: &OwnedFd) -> bool {
        matches!(
            (self, queued(side)),
            (Self::Save { .. }, Ok(Some(40))) | (Self::Open { .. }, Ok(None))
        )
    }

    pub(super) fn size(&self, declared: u64) -> u64 {
        match self {
            Self::Open { stamp, .. } => stamp.size,
            Self::Save { .. } => declared,
        }
    }
    pub(super) fn current(&self) -> bool {
        match self {
            Self::Open {
                directory,
                name,
                source,
                stamp: expected,
            } => {
                stamp(source).is_ok_and(|s| s == *expected)
                    && statat(directory, name, AtFlags::SYMLINK_NOFOLLOW)
                        .is_ok_and(|s| s.st_dev == expected.dev && s.st_ino == expected.ino)
            }
            Self::Save { .. } => true,
        }
    }

    pub(super) fn prepare(
        &self,
        side: &OwnedFd,
        selected: Selection,
    ) -> io::Result<(Vec<u8>, File)> {
        match self {
            Self::Open {
                source,
                stamp: expected,
                ..
            } => {
                let mut bytes = vec![0; expected.size as usize];
                source.read_exact_at(&mut bytes, 0)?;
                if !self.current() {
                    return Err(invalid());
                }
                let mut file = File::from(memfd_create(
                    "portal-open",
                    MemfdFlags::ALLOW_SEALING | MemfdFlags::CLOEXEC,
                )?);
                file.write_all(&bytes)?;
                fcntl_add_seals(&file, seals())?;
                Ok((bytes, file))
            }
            Self::Save { directory, .. } => {
                let length = selected.declared();
                let packet = selected.descriptor(length).map_err(|_| invalid())?;
                let f = packet::receive_file(side.as_fd(), &packet)?;
                if queued(side)?.unwrap_or(0) != 0 || !fcntl_get_seals(&f)?.contains(seals()) {
                    return Err(invalid());
                }
                let meta = f.metadata()?;
                if !meta.is_file() || meta.len() != length {
                    return Err(invalid());
                }
                let mut bytes = vec![0; length as usize];
                f.read_exact_at(&mut bytes, 0)?;
                let mut temp = File::from(openat(
                    directory,
                    ".",
                    OFlags::TMPFILE | OFlags::RDWR | OFlags::CLOEXEC,
                    Mode::RUSR | Mode::WUSR,
                )?);
                temp.write_all(&bytes)?;
                Ok((bytes, temp))
            }
        }
    }

    pub(super) fn publish(
        &self,
        side: &OwnedFd,
        file: &File,
        selection: Selection,
        len: u64,
    ) -> io::Result<()> {
        match self {
            Self::Open { .. } => {
                if !self.ready(side) {
                    return Err(invalid());
                }
                let bytes = selection.descriptor(len).map_err(|_| invalid())?;
                packet::send_file(side.as_fd(), &bytes, file)
            }
            Self::Save { directory, name } => {
                if queued(side)?.unwrap_or(0) != 0 {
                    return Err(invalid());
                }
                // O_TMPFILE leaves no partial destination. linkat cannot overwrite a collision.
                linkat(
                    CWD,
                    format!("/proc/self/fd/{}", file.as_raw_fd()),
                    directory,
                    name.as_str(),
                    AtFlags::SYMLINK_FOLLOW,
                )?;
                Ok(())
            }
        }
    }
}
