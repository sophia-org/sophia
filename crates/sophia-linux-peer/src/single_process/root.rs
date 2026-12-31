//! Build a private root before the kernel resolves the ELF interpreter.
//! Landlock limits file access but does not hide host pathname existence.
use super::SingleProcess;
use std::ffi::{CStr, CString};
use std::fs::File;
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::fs::{FileTypeExt, MetadataExt, OpenOptionsExt};
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::Command;
use std::ptr::null;

mod application;
mod package;
pub use application::ApplicationRoot;
pub use package::ProcessPackage;

struct Mount {
    path: CString,
    device: u64,
    inode: u64,
    target: CString,
    directory: bool,
    data: bool,
    change: Option<(i64, i64)>,
}

impl Mount {
    fn new(file: &File, target: &Path) -> io::Result<Self> {
        let path = std::fs::read_link(format!("/proc/self/fd/{}", file.as_raw_fd()))?;
        let metadata = file.metadata()?;
        Ok(Self {
            path: CString::new(path.as_os_str().as_encoded_bytes())?,
            device: metadata.dev(),
            inode: metadata.ino(),
            target: CString::new(target.as_os_str().as_encoded_bytes())?,
            directory: metadata.is_dir(),
            change: None,
            data: target.starts_with("proc")
                || target.starts_with("sys")
                || target == Path::new("pulse")
                || target == Path::new("lock.kdl")
                || target == Path::new("endpoints")
                || metadata.file_type().is_socket(),
        })
    }

    // The inherited fd belongs to the parent's mount namespace. Clone in
    // the child's namespace and verify the detached mount against the inode
    // pinned by the parent before using it. No second lookup after this check.
    fn clone_file(&self) -> io::Result<i32> {
        // SAFETY: NUL-terminated source, empty stat storage filled by fstat.
        // The child exits on any failure, closing all detached mounts.
        unsafe {
            let tree = libc::syscall(
                libc::SYS_open_tree,
                libc::AT_FDCWD,
                self.path.as_ptr(),
                libc::O_CLOEXEC as u32 | libc::OPEN_TREE_CLONE | libc::AT_SYMLINK_NOFOLLOW as u32,
            ) as i32;
            check(tree)?;
            let mut stat = std::mem::MaybeUninit::<libc::stat>::uninit();
            check(libc::fstat(tree, stat.as_mut_ptr()))?;
            let stat = stat.assume_init();
            if stat.st_dev != self.device
                || stat.st_ino != self.inode
                || self
                    .change
                    .is_some_and(|change| change != (stat.st_ctime, stat.st_ctime_nsec))
            {
                return Err(io::Error::from_raw_os_error(libc::ESTALE));
            }
            Ok(tree)
        }
    }
}

pub(super) struct Root {
    mounts: Vec<Mount>,
    dirs: std::collections::BTreeSet<CString>,
    proc_dirs: Vec<&'static CStr>,
    pub(super) readable: Vec<File>,
}

impl Root {
    pub(super) fn new(
        program: &File,
        loader: &File,
        libraries: &[File],
        profile: &SingleProcess,
    ) -> io::Result<Self> {
        if libraries.len() != profile.libraries().len() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let mut root = Self {
            mounts: vec![
                Mount::new(program, Path::new(&profile.executable()[1..]))?,
                Mount::new(loader, Path::new("lib64/ld-linux-x86-64.so.2"))?,
            ],
            dirs: [c"lib64".to_owned(), c"lib".to_owned()].into(),
            proc_dirs: Vec::new(),
            readable: vec![],
        };
        for (file, name) in libraries.iter().zip(profile.libraries()) {
            root.mounts
                .push(Mount::new(file, &Path::new("lib").join(name))?);
        }
        root.inputs(profile)
    }

    fn inputs(self, profile: &SingleProcess) -> io::Result<Self> {
        let mut root = self;
        match profile {
            SingleProcess::WindowManager | SingleProcess::Network => {}
            SingleProcess::MetadataBroker(socket) | SingleProcess::OutputAuthority(socket) => {
                if !socket.metadata()?.file_type().is_socket() {
                    return Err(io::ErrorKind::InvalidInput.into());
                }
                // Pin just the socket. The child cannot see its host directory.
                let name = if matches!(profile, SingleProcess::OutputAuthority(_)) {
                    "output.sock"
                } else {
                    "broker.sock"
                };
                root.mounts.push(Mount::new(socket, Path::new(name))?);
            }
            SingleProcess::Shell {
                socket,
                reader,
                config,
            } => {
                let mut endpoint = |file: &File, target: &str| -> io::Result<()> {
                    if !file.metadata()?.file_type().is_socket() {
                        return Err(io::ErrorKind::InvalidInput.into());
                    }
                    root.mounts.push(Mount::new(file, Path::new(target))?);
                    Ok(())
                };
                endpoint(socket, "t533.9p")?;
                if let Some(reader) = reader {
                    endpoint(reader, "service-reader.sock")?;
                }
                if let Some((path, file)) = config {
                    // Preserve the resolved config name without mounting even
                    // its parent. No target may be inside a system mount.
                    let target = path
                        .strip_prefix("/")
                        .map_err(|_| io::ErrorKind::InvalidInput)?;
                    if !file.metadata()?.is_file()
                        || [
                            "proc",
                            "lib",
                            "lib64",
                            "shell",
                            "t533.9p",
                            "service-reader.sock",
                        ]
                        .iter()
                        .any(|name| target.starts_with(name))
                    {
                        return Err(io::ErrorKind::InvalidInput.into());
                    }
                    root.parents(target)?;
                    let mut mount = Mount::new(file, target)?;
                    mount.data = true;
                    root.mounts.push(mount);
                    root.readable.push(file.try_clone()?);
                }
                root.proc_dirs
                    .extend([c"/proc/self/fd", c"/proc/self/fdinfo"]);
            }
            SingleProcess::LockProvider {
                directory,
                socket,
                config,
            } => {
                // The image listener appears only after the role has negotiated.
                // Hold the private directory and the original 9P socket separately.
                root.mounts
                    .push(Mount::new(directory, Path::new("endpoints"))?);
                root.mounts
                    .push(Mount::new(socket, Path::new("endpoints/lock.sock"))?);
                if let Some(config) = config {
                    root.mounts.push(Mount::new(config, Path::new("lock.kdl"))?);
                    root.readable.push(config.try_clone()?);
                }
                root.proc_dirs.push(c"/proc/self/fd");
            }
            SingleProcess::System => {
                for name in ["/proc/stat", "/proc/meminfo"] {
                    root.read_only(Path::new(name))?;
                }
            }
            SingleProcess::Battery(paths) => {
                for dir in ["sys", "sys/class", "sys/class/power_supply"] {
                    root.dirs.insert(CString::new(dir)?);
                }
                for path in paths {
                    let relative = path
                        .strip_prefix("/sys/class/power_supply")
                        .map_err(|_| io::ErrorKind::InvalidInput)?;
                    if relative.components().count() != 2 {
                        return Err(io::ErrorKind::InvalidInput.into());
                    }
                    root.read_only(path)?;
                }
            }
            SingleProcess::Volume(path) => {
                let directory = File::options()
                    .read(true)
                    .custom_flags(libc::O_NOFOLLOW | libc::O_DIRECTORY)
                    .open(path)?;
                let mode = directory.metadata()?;
                // SAFETY: scalar credential query in the parent.
                if mode.uid() != unsafe { libc::geteuid() } || mode.mode() & 0o022 != 0 {
                    return Err(io::ErrorKind::InvalidInput.into());
                }
                root.mounts
                    .push(Mount::new(&directory, Path::new("pulse"))?);
                root.readable.push(directory);
            }
        }
        if !root.proc_dirs.is_empty() {
            root.dirs
                .extend([c"proc".to_owned(), c"proc/self".to_owned()]);
        }
        Ok(root)
    }

    fn parents(&mut self, target: &Path) -> io::Result<()> {
        if target.as_os_str().is_empty()
            || !target
                .components()
                .all(|part| matches!(part, std::path::Component::Normal(_)))
        {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        for dir in target
            .ancestors()
            .skip(1)
            .filter(|d| !d.as_os_str().is_empty())
        {
            self.dirs
                .insert(CString::new(dir.as_os_str().as_encoded_bytes())?);
        }
        Ok(())
    }

    fn read_only(&mut self, path: &Path) -> io::Result<()> {
        let target = path
            .strip_prefix("/")
            .map_err(|_| io::ErrorKind::InvalidInput)?;
        self.parents(target)?;
        let file = File::options()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW)
            .open(path)?;
        if !file.metadata()?.is_file() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        self.mounts.push(Mount::new(&file, target)?);
        self.readable.push(file);
        Ok(())
    }

    pub(super) fn prepare(self, command: &mut Command, temporary: bool) -> io::Result<()> {
        // SAFETY: scalar credential queries in the parent.
        let (uid, gid) = unsafe { (libc::getuid(), libc::getgid()) };
        if uid == 0 || gid == 0 {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let uid_map = format!("{uid} {uid} 1\n");
        let gid_map = format!("{gid} {gid} 1\n");
        let mut trees = vec![-1; self.mounts.len()];
        // SAFETY: prebuilt strings and descriptors live in Command. Only raw
        // kernel operations and errno in the child. No allocations or locks.
        unsafe {
            command.pre_exec(move || {
                check(libc::unshare(
                    libc::CLONE_NEWUSER | libc::CLONE_NEWNS | libc::CLONE_NEWNET,
                ))?;
                write_map(c"/proc/self/uid_map", uid_map.as_bytes())?;
                write_map(c"/proc/self/setgroups", b"deny")?;
                write_map(c"/proc/self/gid_map", gid_map.as_bytes())?;
                check(libc::mount(
                    null(),
                    c"/".as_ptr(),
                    null(),
                    libc::MS_REC | libc::MS_PRIVATE,
                    null(),
                ))?;
                self.install(&mut trees)?;
                if temporary {
                    // This is the fresh root. Refuse to hide any selected
                    // input that was placed under /tmp.
                    check(libc::mkdir(c"/tmp".as_ptr(), 0o700))?;
                    check(libc::mount(
                        c"tmpfs".as_ptr(),
                        c"/tmp".as_ptr(),
                        c"tmpfs".as_ptr(),
                        libc::MS_NOSUID | libc::MS_NODEV | libc::MS_NOEXEC,
                        c"mode=0700,size=1M,nr_inodes=128".as_ptr().cast(),
                    ))?;
                }
                // Drop namespace capabilities before installing the remaining
                // restrictions. The same unprivileged UID survives exec.
                let header = [0x2008_0522_u32, 0]; // _LINUX_CAPABILITY_VERSION_3, self
                let empty = [0_u32; 6];
                check(libc::syscall(libc::SYS_capset, header.as_ptr(), empty.as_ptr()) as i32)
            });
        }
        Ok(())
    }
    // SAFETY: the caller has isolated mount propagation in the fork child,
    // mapped credentials and allocated one tree slot per mount before fork.
    // Any error must end the child without returning to untrusted code.
    unsafe fn install(&self, trees: &mut [i32]) -> io::Result<()> {
        // SAFETY: all names and buffers are prepared and pinned in the parent.
        unsafe {
            let _keep_pinned = &self.readable;
            for (tree, mount) in trees.iter_mut().zip(&self.mounts) {
                *tree = mount.clone_file()?;
            }
            // Do not create any name until the child has its own tmpfs.
            check(libc::mount(
                c"tmpfs".as_ptr(),
                c"/tmp".as_ptr(),
                c"tmpfs".as_ptr(),
                libc::MS_NOSUID | libc::MS_NODEV,
                c"mode=0700,size=1M".as_ptr().cast(),
            ))?;
            check(libc::chdir(c"/tmp".as_ptr()))?;
            for dir in &self.dirs {
                check(libc::mkdir(dir.as_ptr(), 0o700))?;
            }
            for (tree, mount) in trees.iter().zip(&self.mounts) {
                bind(*tree, mount)?;
            }
            for source in &self.proc_dirs {
                // The SDK connects through its own O_PATH descriptor. Resolve
                // self in this child, not the launcher. No other procfs tree
                // or sibling process is visible in the new root.
                // All proc_dirs are static absolute names. Skip the slash
                // to mount at the corresponding path below the new root.
                let target = source.as_ptr().add(1);
                check(libc::mkdir(target, 0o700))?;
                check(libc::mount(
                    source.as_ptr(),
                    target,
                    null(),
                    libc::MS_BIND,
                    null(),
                ))?;
                check(libc::mount(
                    null(),
                    target,
                    null(),
                    libc::MS_BIND
                        | libc::MS_REMOUNT
                        | libc::MS_RDONLY
                        | libc::MS_NOSUID
                        | libc::MS_NODEV
                        | libc::MS_NOEXEC,
                    null(),
                ))?;
            }
            check(libc::chroot(c".".as_ptr()))?;
            check(libc::chdir(c"/".as_ptr()))?;
            Ok(())
        }
    }
}

fn check(result: i32) -> io::Result<()> {
    if result == -1 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

fn write_map(path: &CStr, bytes: &[u8]) -> io::Result<()> {
    // SAFETY: NUL-terminated proc path and one complete, borrowed map.
    unsafe {
        let fd = libc::open(path.as_ptr(), libc::O_WRONLY | libc::O_CLOEXEC);
        check(fd)?;
        let n = libc::write(fd, bytes.as_ptr().cast(), bytes.len());
        let result = check(n as i32);
        libc::close(fd);
        result?;
        if n as usize != bytes.len() {
            return Err(io::Error::from_raw_os_error(libc::EIO));
        }
    }
    Ok(())
}

fn bind(tree: i32, mount: &Mount) -> io::Result<()> {
    let target = mount.target.as_ptr();
    let noexec = if mount.data { libc::MS_NOEXEC } else { 0 };
    // SAFETY: private, empty tmpfs, fixed relative destinations and a live
    // descriptor. Bind the file itself, never the parent directory.
    unsafe {
        if mount.target.as_c_str() == c"endpoints/lock.sock" {
            // This target already exists inside the read-only endpoint mount.
            // Never create a file there. move_mount does not follow symlinks.
            let mut st = std::mem::MaybeUninit::<libc::stat>::uninit();
            check(libc::fstatat(
                libc::AT_FDCWD,
                target,
                st.as_mut_ptr(),
                libc::AT_SYMLINK_NOFOLLOW,
            ))?;
            let st = st.assume_init();
            if (st.st_dev, st.st_ino) != (mount.device, mount.inode) {
                return Err(io::Error::from_raw_os_error(libc::ESTALE));
            }
        } else if mount.directory {
            check(libc::mkdir(target, 0o700))?;
        } else {
            let fd = libc::open(target, libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL, 0o600);
            check(fd)?;
            check(libc::close(fd))?;
        }
        const MOVE_MOUNT_F_EMPTY_PATH: u32 = 0x4;
        let result = check(libc::syscall(
            libc::SYS_move_mount,
            tree,
            c"".as_ptr(),
            libc::AT_FDCWD,
            target,
            MOVE_MOUNT_F_EMPTY_PATH,
        ) as i32);
        libc::close(tree);
        result?;
        check(libc::mount(
            null(),
            target,
            null(),
            libc::MS_BIND
                | libc::MS_REMOUNT
                | libc::MS_RDONLY
                | libc::MS_NOSUID
                | libc::MS_NODEV
                | noexec,
            null(),
        ))
    }
}
