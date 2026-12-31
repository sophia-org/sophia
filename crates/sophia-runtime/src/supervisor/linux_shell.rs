//! Files reserved for one Linux pull component. The original socket handles
//! stay with the Session attempt. Preparing inputs borrows those handles and
//! holds the selected configuration open until the request is discarded.
//! Only the owner of the launch channel and the pixel gate can start a child.
use rustix::fs::{Mode, OFlags};
use std::fs::{File, Metadata};
use std::io;
use std::num::NonZeroU16;
use std::os::unix::fs::{FileTypeExt, MetadataExt};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Kind {
    Shell,
    Reader,
    Config,
}

impl Kind {
    fn open(self, path: &Path) -> io::Result<File> {
        if !path.is_absolute() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let file = File::from(rustix::fs::open(
            path,
            OFlags::PATH | OFlags::CLOEXEC | OFlags::NOFOLLOW,
            Mode::empty(),
        )?);
        let meta = file.metadata()?;
        let uid = rustix::process::geteuid().as_raw();
        let allowed = match self {
            Self::Shell | Self::Reader => {
                let name = if self == Self::Shell {
                    "t533.9p"
                } else {
                    "service-reader.sock"
                };
                path.file_name() == Some(name.as_ref())
                    && meta.file_type().is_socket()
                    && meta.uid() == uid
                    && meta.mode() & 0o7777 == 0o600
            }
            Self::Config => {
                meta.is_file() && (meta.uid() == uid || meta.uid() == 0) && meta.mode() & 0o022 == 0
            }
        };
        if !allowed {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        Ok(file)
    }
}

fn identity(meta: &Metadata) -> (u64, u64) {
    (meta.dev(), meta.ino())
}

#[derive(Debug)]
struct Pin {
    kind: Kind,
    path: PathBuf,
    file: File,
}

impl Pin {
    fn new(kind: Kind, path: &Path) -> io::Result<Self> {
        Ok(Self {
            kind,
            path: path.to_owned(),
            file: kind.open(path)?,
        })
    }

    fn identity(&self) -> io::Result<(u64, u64)> {
        Ok(identity(&self.file.metadata()?))
    }

    fn verify(&self) -> io::Result<()> {
        let current = self.kind.open(&self.path)?;
        if identity(&current.metadata()?) != self.identity()? {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "reserved shell input changed",
            ));
        }
        Ok(())
    }
}

/// Captured by Session immediately after bind. An open O_PATH descriptor
/// keeps the inode alive even when the name is removed and reused.
#[derive(Debug)]
pub struct ReservedSocket(Pin);

impl ReservedSocket {
    pub fn shell(path: &Path) -> io::Result<Self> {
        Pin::new(Kind::Shell, path).map(Self)
    }

    pub fn reader(path: &Path) -> io::Result<Self> {
        Pin::new(Kind::Reader, path).map(Self)
    }

    pub fn path(&self) -> &Path {
        &self.0.path
    }

    pub fn identity(&self) -> io::Result<(u64, u64)> {
        self.0.identity()
    }

    pub fn checked(&self, path: &Path) -> io::Result<&Self> {
        if self.path() != path {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        self.0.verify()?;
        Ok(self)
    }
}

/// Only a panel has a configuration, a top edge allowance or a reader.
#[derive(Debug)]
pub struct Panel<'a> {
    config: Pin,
    thickness: NonZeroU16,
    reader: Option<&'a ReservedSocket>,
}

impl<'a> Panel<'a> {
    pub fn config(&self) -> &Path {
        &self.config.path
    }

    pub fn thickness(&self) -> NonZeroU16 {
        self.thickness
    }

    pub fn reader(&self) -> Option<&'a ReservedSocket> {
        self.reader
    }
}

#[derive(Debug)]
pub struct ShellInputs<'a> {
    shell: &'a ReservedSocket,
    panel: Option<Panel<'a>>,
}

impl<'a> ShellInputs<'a> {
    pub fn launcher(shell: &'a ReservedSocket) -> io::Result<Self> {
        Self::prepare(shell, None)
    }

    pub fn bar(
        shell: &'a ReservedSocket,
        config: &Path,
        thickness: NonZeroU16,
        reader: Option<&'a ReservedSocket>,
    ) -> io::Result<Self> {
        let panel = Panel {
            config: Pin::new(Kind::Config, config)?,
            thickness,
            reader,
        };
        Self::prepare(shell, Some(panel))
    }

    fn prepare(shell: &'a ReservedSocket, panel: Option<Panel<'a>>) -> io::Result<Self> {
        if shell.0.kind != Kind::Shell {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        if let Some(reader) = panel.as_ref().and_then(Panel::reader)
            && (reader.0.kind != Kind::Reader || reader.identity()? == shell.identity()?)
        {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let inputs = Self { shell, panel };
        inputs.check_before_spawn()?;
        Ok(inputs)
    }

    pub fn shell(&self) -> &ReservedSocket {
        self.shell
    }

    pub fn panel(&self) -> Option<&Panel<'a>> {
        self.panel.as_ref()
    }

    /// Recheck names and permissions while retaining the original pins.
    /// A launcher must use those pins for the child mount identity checks.
    pub fn check_before_spawn(&self) -> io::Result<()> {
        self.shell.0.verify()?;
        if let Some(panel) = &self.panel {
            panel.config.verify()?;
            if let Some(reader) = panel.reader {
                reader.0.verify()?;
            }
        }
        Ok(())
    }
}

#[cfg(feature = "experimental-linux-shell")]
mod files;
#[cfg(feature = "experimental-linux-shell")]
pub(super) use files::Files;
