//! Mount sources stay pinned from construction through detached-tree
//! verification. Targets are made in an empty tmpfs before attaching grants.
use super::check;
use std::collections::BTreeSet;
use std::ffi::{CStr, CString};
use std::fs::File;
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::fs::{FileTypeExt, MetadataExt, OpenOptionsExt};
use std::path::{Component, Path, PathBuf};
use std::ptr::null;

pub(super) struct Root {
    pins: Vec<Pin>,
    program: Option<Pin>,
    dirs: BTreeSet<CString>,
    lib64: &'static CStr,
    desktop: bool,
}

struct Pin {
    _file: File,
    source: CString,
    name: CString,
    identity: (u64, u64, u64),
    directory: bool,
    attributes: u64,
    recursive: bool,
    tree: i32,
}

fn invalid() -> io::Error {
    io::Error::from_raw_os_error(libc::EINVAL)
}

fn string(path: &Path) -> io::Result<CString> {
    Ok(CString::new(path.as_os_str().as_encoded_bytes())?)
}

fn open(path: &Path) -> io::Result<File> {
    File::options()
        .read(true)
        .custom_flags(libc::O_PATH | libc::O_NOFOLLOW)
        .open(path)
}

impl Root {
    pub(super) fn new() -> io::Result<Self> {
        let lib64 = lib64_target(std::fs::read_link("/lib64").ok().as_deref());
        Ok(Self {
            pins: Vec::new(),
            program: None,
            dirs: [c"dev", c"etc", c"home", c"proc", c"run", c"tmp"]
                .map(CStr::to_owned)
                .into(),
            lib64,
            desktop: false,
        })
    }

    pub(super) fn system(&mut self) -> io::Result<()> {
        self.desktop = true;
        self.dirs.insert(c"dev/shm".to_owned());
        self.dirs.insert(c"dev/pts".to_owned());
        for name in ["null", "zero", "full", "random", "urandom", "tty"] {
            let path = Path::new("/dev").join(name);
            let pin = open(&path)?;
            let meta = pin.metadata()?;
            self.add(
                pin,
                &path,
                true,
                Some((meta.dev(), meta.ino(), meta.rdev())),
            )?;
        }
        Ok(())
    }

    pub(super) fn bind(
        &mut self,
        source: &Path,
        destination: &Path,
        writable: bool,
        device: Option<(u64, u64, u64)>,
    ) -> io::Result<()> {
        if !source.is_absolute() {
            return Err(invalid());
        }
        let pin = if device.is_some() {
            open(source)?
        } else {
            open(&source.canonicalize()?)?
        };
        self.add(pin, destination, writable, device)
    }

    pub(super) fn add(
        &mut self,
        file: File,
        destination: &Path,
        writable: bool,
        device: Option<(u64, u64, u64)>,
    ) -> io::Result<()> {
        let target = destination.strip_prefix("/").map_err(|_| invalid())?;
        if target.as_os_str().is_empty()
            || target
                .components()
                .any(|c| !matches!(c, Component::Normal(_)))
            || target.components().collect::<PathBuf>().as_os_str() != target.as_os_str()
            || ["bin", "lib", "lib64", "proc"]
                .iter()
                .any(|p| target.starts_with(p))
            || target.starts_with("dev") != device.is_some()
            || ["tmp", "run", "home", "etc", "dev"]
                .iter()
                .any(|p| target == Path::new(p))
        {
            return Err(invalid());
        }
        let source = std::fs::read_link(format!("/proc/self/fd/{}", file.as_raw_fd()))?;
        let meta = file.metadata()?;
        let identity = (meta.dev(), meta.ino(), meta.rdev());
        if !source.is_absolute()
            || file.as_raw_fd() < 3
            || match device {
                Some(expected) => !meta.file_type().is_char_device() || expected != identity,
                None => {
                    !(meta.is_dir()
                        || meta.is_file()
                        || meta.file_type().is_socket()
                        || meta.file_type().is_fifo())
                }
            }
        {
            return Err(invalid());
        }
        let name = string(target)?;
        let attributes = libc::MOUNT_ATTR_NOSUID
            | if device.is_some() {
                libc::MOUNT_ATTR_NOEXEC
            } else {
                libc::MOUNT_ATTR_NODEV
            }
            | if writable { 0 } else { libc::MOUNT_ATTR_RDONLY };
        for existing in &self.pins {
            use std::os::unix::ffi::OsStrExt;
            let other = Path::new(std::ffi::OsStr::from_bytes(existing.name.as_bytes()));
            if other == target && existing.identity == identity && existing.attributes == attributes
            {
                return Ok(());
            }
            if target.starts_with(other) || other.starts_with(target) {
                return Err(invalid());
            }
        }
        for parent in target
            .ancestors()
            .skip(1)
            .filter(|p| !p.as_os_str().is_empty())
        {
            self.dirs.insert(string(parent)?);
        }
        self.pins.push(Pin {
            _file: file,
            source: string(&source)?,
            name,
            directory: meta.is_dir(),
            // Host modules beneath /usr may be locked to their parent mount
            // in a user namespace. Clone and restrict that entire system tree.
            recursive: meta.is_dir()
                && !writable
                && target == Path::new("usr")
                && source == Path::new("/usr"),
            identity,
            attributes,
            tree: -1,
        });
        Ok(())
    }

    /// Keep the selected file pinned when its read-only parent is also
    /// granted. The ordinary binder still refuses every overlapping grant.
    pub(super) fn pin_covered_program(&mut self, program: &Path) -> io::Result<()> {
        use std::os::unix::ffi::OsStrExt;
        let Some(parent) = program.parent() else {
            return Ok(());
        };
        let Some(pin) = self.pins.iter().find(|pin| {
            pin.directory
                && parent
                    .strip_prefix("/")
                    .is_ok_and(|path| path.as_os_str().as_bytes() == pin.name.as_bytes())
        }) else {
            return Ok(());
        };
        if pin.attributes & libc::MOUNT_ATTR_RDONLY == 0
            || pin.source.as_bytes() != parent.as_os_str().as_bytes()
            || program.canonicalize()? != program
        {
            return Err(invalid());
        }
        let file = open(program)?;
        let meta = file.metadata()?;
        if !meta.is_file() {
            return Err(invalid());
        }
        self.program = Some(Pin {
            _file: file,
            source: string(program)?,
            name: string(program.strip_prefix("/").map_err(|_| invalid())?)?,
            directory: false,
            recursive: false,
            identity: (meta.dev(), meta.ino(), meta.rdev()),
            attributes: pin.attributes,
            tree: -1,
        });
        Ok(())
    }

    // Called only after the namespace clone. Abort the child on any error.
    pub(super) unsafe fn install(&mut self) -> io::Result<()> {
        use libc::*;
        // SAFETY: all paths and storage were prepared in the parent. None of
        // these calls allocates or enters the libc filesystem wrappers.
        unsafe {
            check(mount(
                null(),
                c"/".as_ptr(),
                null(),
                MS_REC | MS_PRIVATE,
                null(),
            ))?;
            for pin in self.pins.iter_mut().chain(&mut self.program) {
                pin.detach()?;
            }
            check(mount(
                c"tmpfs".as_ptr(),
                c"/tmp".as_ptr(),
                c"tmpfs".as_ptr(),
                MS_NOSUID | MS_NODEV,
                c"mode=0755,size=256m,nr_inodes=65536".as_ptr().cast(),
            ))?;
            check(chdir(c"/tmp".as_ptr()))?;
            for dir in &self.dirs {
                check(mkdir(dir.as_ptr(), 0o755))?;
            }
            for (target, name) in [
                (c"usr/bin", c"bin"),
                (c"usr/lib", c"lib"),
                (self.lib64, c"lib64"),
            ] {
                check(symlink(target.as_ptr(), name.as_ptr()))?;
            }
            if self.desktop {
                // Terminals allocate from this instance only. A host PTY is
                // never granted by the generic device policy.
                check(mount(
                    c"devpts".as_ptr(),
                    c"dev/pts".as_ptr(),
                    c"devpts".as_ptr(),
                    MS_NOSUID | MS_NOEXEC,
                    c"newinstance,ptmxmode=0666,mode=0620".as_ptr().cast(),
                ))?;
                for (target, name) in [
                    (c"pts/ptmx", c"dev/ptmx"),
                    (c"/proc/self/fd", c"dev/fd"),
                    (c"/proc/self/fd/0", c"dev/stdin"),
                    (c"/proc/self/fd/1", c"dev/stdout"),
                    (c"/proc/self/fd/2", c"dev/stderr"),
                ] {
                    check(symlink(target.as_ptr(), name.as_ptr()))?;
                }
                check(mount(
                    c"proc".as_ptr(),
                    c"proc".as_ptr(),
                    c"proc".as_ptr(),
                    MS_RDONLY | MS_NODEV | MS_NOSUID | MS_NOEXEC,
                    null(),
                ))?;
            }
            for pin in &self.pins {
                pin.attach()?;
            }
            if let Some(program) = &self.program {
                program.attach_program()?;
            }
            check(chroot(c".".as_ptr()))?;
            check(chdir(c"/".as_ptr()))
        }
    }
}

impl Pin {
    fn verify(&self, fd: i32) -> io::Result<()> {
        use libc::*;
        // SAFETY: fstat initializes the entire stat record on success.
        unsafe {
            let mut stat = std::mem::MaybeUninit::<stat>::uninit();
            check(fstat(fd, stat.as_mut_ptr()))?;
            let stat = stat.assume_init();
            if (stat.st_dev, stat.st_ino, stat.st_rdev) != self.identity {
                return Err(io::Error::from_raw_os_error(ESTALE));
            }
        }
        Ok(())
    }

    fn detach(&mut self) -> io::Result<()> {
        use libc::*;
        // SAFETY: descriptors remain live until exit or exec. The detached
        // tree is restricted before any mount becomes visible to the workload.
        unsafe {
            let recursive = if self.recursive { AT_RECURSIVE } else { 0 };
            let flags =
                OPEN_TREE_CLONE | O_CLOEXEC as u32 | (AT_SYMLINK_NOFOLLOW | recursive) as u32;
            self.tree = syscall(SYS_open_tree, AT_FDCWD, self.source.as_ptr(), flags) as i32;
            check(self.tree)?;
            self.verify(self.tree)?;
            // mount_attr v0. Only set restrictions, never clear host flags.
            let attr = [self.attributes, 0, 0, 0];
            check(syscall(
                SYS_mount_setattr,
                self.tree,
                c"".as_ptr(),
                AT_EMPTY_PATH | recursive,
                attr.as_ptr(),
                size_of_val(&attr),
            ) as i32)
        }
    }

    // The parent mount is already attached. Use the existing file as a
    // mount point without following its last link or creating a placeholder.
    fn attach_program(&self) -> io::Result<()> {
        use libc::*;
        // SAFETY: name and tree are live, target is local to this child.
        unsafe {
            let target = open(self.name.as_ptr(), O_PATH | O_NOFOLLOW | O_CLOEXEC);
            check(target)?;
            self.verify(target)?;
            const EMPTY_SOURCE_AND_TARGET: u32 = 0x04 | 0x40;
            check(syscall(
                SYS_move_mount,
                self.tree,
                c"".as_ptr(),
                target,
                c"".as_ptr(),
                EMPTY_SOURCE_AND_TARGET,
            ) as i32)?;
            check(close(target))?;
            check(close(self.tree))
        }
    }

    fn attach(&self) -> io::Result<()> {
        use libc::*;
        let dest = self.name.as_ptr();
        // SAFETY: targets cannot overlap and the tree is private and empty.
        unsafe {
            if self.directory {
                check(mkdir(dest, 0o700))?;
            } else {
                let fd = libc::open(dest, O_WRONLY | O_CREAT | O_EXCL | O_CLOEXEC, 0o600);
                check(fd)?;
                check(close(fd))?;
            }
            check(syscall(
                SYS_move_mount,
                self.tree,
                c"".as_ptr(),
                AT_FDCWD,
                dest,
                4u32,
            ) as i32)?;
            check(close(self.tree))
        }
    }
}

fn lib64_target(link: Option<&Path>) -> &'static CStr {
    match link {
        Some(path) if path == Path::new("usr/lib64") || path == Path::new("/usr/lib64") => {
            c"usr/lib64"
        }
        _ => c"usr/lib",
    }
}

#[path = "../../tests/support/lib64.rs"]
mod lib64;
