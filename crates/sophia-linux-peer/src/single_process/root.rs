//! Build a private root before the kernel resolves the ELF interpreter.
//! Landlock limits file access but does not hide host pathname existence.
use std::ffi::{CStr, CString};
use std::fs::File;
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::fs::MetadataExt;
use std::os::unix::process::CommandExt;
use std::process::Command;
use std::ptr::null;

struct Mount {
    path: CString,
    device: u64,
    inode: u64,
    target: &'static CStr,
}

impl Mount {
    fn new(file: &File, target: &'static CStr) -> io::Result<Self> {
        let path = std::fs::read_link(format!("/proc/self/fd/{}", file.as_raw_fd()))?;
        let metadata = file.metadata()?;
        Ok(Self {
            path: CString::new(path.as_os_str().as_encoded_bytes())?,
            device: metadata.dev(),
            inode: metadata.ino(),
            target,
        })
    }

    // The inherited fd belongs to the parent's mount namespace. Clone in
    // the child's namespace and verify the detached mount against the inode
    // pinned by Landlock before using it. No second lookup after this check.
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
            if stat.st_dev != self.device || stat.st_ino != self.inode {
                return Err(io::Error::from_raw_os_error(libc::ESTALE));
            }
            Ok(tree)
        }
    }
}

pub(super) fn prepare(
    command: &mut Command,
    program: &File,
    loader: &File,
    libraries: &[File; 2],
) -> io::Result<()> {
    // SAFETY: scalar credential queries in the parent.
    let (uid, gid) = unsafe { (libc::getuid(), libc::getgid()) };
    if uid == 0 || gid == 0 {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let uid_map = format!("{uid} {uid} 1\n");
    let gid_map = format!("{gid} {gid} 1\n");
    let mounts = [
        Mount::new(program, c"wm")?,
        Mount::new(loader, c"lib64/ld-linux-x86-64.so.2")?,
        Mount::new(&libraries[0], c"lib/libc.so.6")?,
        Mount::new(&libraries[1], c"lib/libm.so.6")?,
    ];
    // SAFETY: prebuilt strings and descriptors live in Command. Only raw
    // kernel operations and errno in the child. No allocations or locks.
    unsafe {
        command.pre_exec(move || {
            check(libc::unshare(libc::CLONE_NEWUSER | libc::CLONE_NEWNS))?;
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
            let mut trees = [-1; 4];
            for (tree, mount) in trees.iter_mut().zip(&mounts) {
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
            check(libc::mkdir(c"lib64".as_ptr(), 0o700))?;
            check(libc::mkdir(c"lib".as_ptr(), 0o700))?;
            for (tree, mount) in trees.into_iter().zip(&mounts) {
                bind(tree, mount.target)?;
            }
            check(libc::chroot(c".".as_ptr()))?;
            check(libc::chdir(c"/".as_ptr()))?;
            // Drop namespace capabilities before installing the remaining
            // restrictions. The same unprivileged UID survives exec.
            let header = [0x2008_0522_u32, 0]; // _LINUX_CAPABILITY_VERSION_3, self
            let empty = [0_u32; 6];
            check(libc::syscall(libc::SYS_capset, header.as_ptr(), empty.as_ptr()) as i32)
        });
    }
    Ok(())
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

fn bind(tree: i32, name: &CStr) -> io::Result<()> {
    let target = name.as_ptr();
    // SAFETY: private, empty tmpfs, fixed relative destinations and a live
    // descriptor. Bind the file itself, never the parent directory.
    unsafe {
        let fd = libc::open(target, libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL, 0o600);
        check(fd)?;
        check(libc::close(fd))?;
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
            libc::MS_BIND | libc::MS_REMOUNT | libc::MS_RDONLY | libc::MS_NOSUID | libc::MS_NODEV,
            null(),
        ))
    }
}
