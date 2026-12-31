//! File mounts prepared in the parent for a separately supervised PID tree.
//! The caller owns namespace creation, release, capability and syscall policy.
use super::{Mount, Root};
use std::fs::{File, Metadata};
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{FileExt, FileTypeExt, MetadataExt};
use std::path::{Component, Path};

pub struct ApplicationRoot {
    root: Root,
    trees: Vec<i32>,
}

impl ApplicationRoot {
    /// The fixed X endpoint and a private regular cookie file. No host
    /// directory is ever visible. All construction runs before fork.
    pub fn new(display: u16, socket: File, cookie: File) -> io::Result<Self> {
        // SAFETY: scalar credential query in the parent.
        let uid = unsafe { libc::geteuid() };
        let s = socket.metadata()?;
        let c = cookie.metadata()?;
        if uid == 0
            || s.uid() != uid
            || !s.file_type().is_socket()
            || c.uid() != uid
            || !c.is_file()
            || !matches!(c.mode() & 0o7777, 0o600 | 0o400)
        {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let mut prepared = Self {
            root: Root {
                mounts: Vec::new(),
                dirs: Default::default(),
                proc_dirs: Vec::new(),
                readable: vec![],
            },
            trees: Vec::new(),
        };
        prepared.add(
            Path::new(&format!("tmp/.X11-unix/X{display}")),
            socket,
            true,
            s,
        )?;
        prepared.add(Path::new("run/sophia-x/Xauthority"), cookie, true, c)?;
        Ok(prepared)
    }

    /// The caller selects each executable, helper, interpreter and library.
    /// Require a readable ELF rather than a directory or executable data.
    pub fn image(&mut self, target: &Path, file: File) -> io::Result<()> {
        let (target, meta) = Self::target(target, &file)?;
        let mut header = [0; 20];
        file.read_exact_at(&mut header, 0)?;
        if &header[..7] != b"\x7fELF\x02\x01\x01" || header[18..] != 62_u16.to_le_bytes() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        self.add(target, file, false, meta)
    }

    /// One explicitly selected config or font. Never a recursive directory.
    pub fn data(&mut self, target: &Path, file: File) -> io::Result<()> {
        let (target, meta) = Self::target(target, &file)?;
        self.add(target, file, true, meta)
    }

    fn target<'a>(path: &'a Path, file: &File) -> io::Result<(&'a Path, Metadata)> {
        let target = path
            .strip_prefix("/")
            .map_err(|_| io::ErrorKind::InvalidInput)?;
        if target.as_os_str().is_empty()
            || !target
                .components()
                .all(|c| matches!(c, Component::Normal(_)))
            || path
                .components()
                .collect::<std::path::PathBuf>()
                .as_os_str()
                != path.as_os_str()
            || ["dev", "proc", "sys", "tmp", "run"]
                .iter()
                .any(|name| target.starts_with(name))
        {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let m = file.metadata()?;
        // SAFETY: scalar credential query in the parent.
        let uid = unsafe { libc::geteuid() };
        if !m.is_file() || (m.uid() != 0 && m.uid() != uid) || m.mode() & 0o6022 != 0 {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        Ok((target, m))
    }

    fn add(&mut self, target: &Path, file: File, data: bool, meta: Metadata) -> io::Result<()> {
        // SAFETY: F_GETFD borrows the live descriptor and takes no extra argument.
        let flags = unsafe { libc::fcntl(file.as_raw_fd(), libc::F_GETFD) };
        if file.as_raw_fd() < 3 || flags < 0 || flags & libc::FD_CLOEXEC == 0 {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        for existing in &self.root.mounts {
            let path = Path::new(std::ffi::OsStr::from_bytes(existing.target.as_bytes()));
            if path.starts_with(target) || target.starts_with(path) {
                return Err(io::ErrorKind::AlreadyExists.into());
            }
        }
        let mut mount = Mount::new(&file, target)?;
        mount.change = Some((meta.ctime(), meta.ctime_nsec()));
        mount.data = data;
        self.root.parents(target)?;
        self.root.mounts.push(mount);
        self.root.readable.push(file);
        self.trees.push(-1);
        Ok(())
    }

    /// Install the private root and enter it. This neither forks nor executes
    /// anything. The detached mounts must still match the pinned files.
    ///
    /// # Safety
    /// Only in a new PID 1 after mapping credentials and making its isolated
    /// mount namespace private. Retain the pins through this call. On any
    /// error immediately _exit. Drop capabilities, close all unrelated fds
    /// and apply the remaining restrictions before running the workload.
    pub unsafe fn install(&mut self) -> io::Result<()> {
        // SAFETY: scalar query and the caller satisfies Root::install.
        unsafe {
            if libc::getpid() != 1 {
                return Err(io::Error::from_raw_os_error(libc::EPERM));
            }
            self.root.install(&mut self.trees)
        }
    }
}
