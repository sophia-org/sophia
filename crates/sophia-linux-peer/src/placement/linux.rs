use super::{Layout, select_application};
use std::fs::{self, File};
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::Command;

/// Join the login's app group before executing an ordinary host application.
/// The parent stays in owner/session. Failure aborts this spawn.
pub fn place_host_application(command: &mut Command) -> io::Result<()> {
    const ROOT: &str = "SOPHIA_APPLICATION_CGROUP_ROOT";
    let Some(layout) = select_application(
        // SAFETY: geteuid has no preconditions.
        unsafe { libc::geteuid() },
        std::env::var_os(ROOT).as_deref(),
        &fs::read("/proc/self/cgroup")?,
    )?
    else {
        return Ok(());
    };
    let placement = Placement::open(layout)?;
    command.env_remove(ROOT);
    // SAFETY: the closure owns its preopened descriptor and expected bytes.
    // enter uses only async-signal-safe syscalls and stack storage.
    unsafe { command.pre_exec(move || placement.enter()) };
    Ok(())
}

pub(crate) struct Placement {
    procs: File,
    expected: Vec<u8>,
}

impl Placement {
    #[cfg(all(feature = "experimental-resident-transfer", target_arch = "x86_64"))]
    pub(crate) fn prepare() -> io::Result<Option<Self>> {
        let Some(layout) = super::select(
            option_env!("SOPHIA_INTAKE_PROGRAM").is_some(),
            // SAFETY: geteuid reads the effective UID and has no preconditions.
            unsafe { libc::geteuid() },
            std::env::var_os("SOPHIA_INTAKE_CGROUP_ROOT").as_deref(),
            &fs::read("/proc/self/cgroup")?,
        )?
        else {
            return Ok(None);
        };
        Self::open(layout).map(Some)
    }

    fn open(layout: Layout) -> io::Result<Self> {
        let dir = Path::new(&layout.directory);
        if dir.canonicalize()? != dir {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        for ancestor in dir.ancestors() {
            let meta = ancestor.symlink_metadata()?;
            if !meta.is_dir() || meta.uid() != 0 || meta.mode() & 0o022 != 0 {
                return Err(io::ErrorKind::PermissionDenied.into());
            }
        }
        let procs = File::options()
            .write(true)
            .custom_flags(libc::O_NOFOLLOW)
            .open(dir.join("cgroup.procs"))?;
        let mut info = std::mem::MaybeUninit::<libc::statfs>::uninit();
        // SAFETY: procs is live and fstatfs initializes the result on success.
        if unsafe { libc::fstatfs(procs.as_raw_fd(), info.as_mut_ptr()) } != 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: the call succeeded.
        if unsafe { info.assume_init() }.f_type != libc::CGROUP2_SUPER_MAGIC {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        Ok(Self {
            procs,
            expected: layout.expected,
        })
    }

    /// After fork use only async-signal-safe syscalls and stack storage.
    pub(crate) fn enter(&self) -> io::Result<()> {
        // SAFETY: the preopened descriptor and the byte are both live.
        if unsafe { libc::write(self.procs.as_raw_fd(), b"0".as_ptr().cast(), 1) } != 1 {
            return Err(io::Error::from_raw_os_error(libc::EACCES));
        }
        // Open here: opening before fork would name the parent.
        // SAFETY: constant C string, no creation, private read buffer and fd.
        let mut buf = [0u8; 128];
        let count = unsafe {
            let fd = libc::open(
                c"/proc/self/cgroup".as_ptr(),
                libc::O_RDONLY | libc::O_CLOEXEC,
            );
            if fd < 0 {
                return Err(io::Error::last_os_error());
            }
            let n = libc::read(fd, buf.as_mut_ptr().cast(), buf.len());
            libc::close(fd);
            n
        };
        if count != self.expected.len() as isize || !buf.starts_with(&self.expected) {
            return Err(io::Error::from_raw_os_error(libc::EXDEV));
        }
        Ok(())
    }
}
