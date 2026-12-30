//! Only Session chooses a helper boundary. No caller path becomes a write target.
use std::ffi::OsStr;
use std::fs::{self, File};
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::Path;

struct Layout {
    directory: &'static str,
    owner: &'static [u8],
    helper: &'static [u8],
}

const LOGIN: Layout = Layout {
    directory: "/sys/fs/cgroup/sophia-pull/u1000/owner/intake",
    owner: b"0::/sophia-pull/u1000/owner/session\n",
    helper: b"0::/sophia-pull/u1000/owner/intake\n",
};
const GUEST: Layout = Layout {
    directory: "/cg/lab/owner/intake",
    owner: b"0::/lab/owner/session\n",
    helper: b"0::/lab/owner/intake\n",
};

fn select(
    packaged: bool,
    root: Option<&OsStr>,
    membership: &[u8],
) -> io::Result<Option<&'static Layout>> {
    let denied = io::ErrorKind::PermissionDenied;
    if membership == LOGIN.owner && root == Some(OsStr::new(LOGIN.directory)) {
        return Ok(Some(&LOGIN));
    }
    if packaged || membership == LOGIN.owner {
        return Err(denied.into());
    }
    if membership == GUEST.owner && root == Some(OsStr::new(GUEST.directory)) {
        return Ok(Some(&GUEST));
    }
    if root.is_some() || membership == GUEST.owner {
        return Err(denied.into());
    }
    Ok(None)
}

pub(super) struct Placement {
    procs: File,
    expected: &'static [u8],
}

impl Placement {
    pub(super) fn prepare() -> io::Result<Option<Self>> {
        let Some(layout) = select(
            option_env!("SOPHIA_INTAKE_PROGRAM").is_some(),
            std::env::var_os("SOPHIA_INTAKE_CGROUP_ROOT").as_deref(),
            &fs::read("/proc/self/cgroup")?,
        )?
        else {
            return Ok(None);
        };
        let dir = Path::new(layout.directory);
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
        Ok(Some(Self {
            procs,
            expected: layout.helper,
        }))
    }

    /// After fork use only async-signal-safe syscalls and stack storage.
    pub(super) fn enter(&self) -> io::Result<()> {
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
        if count != self.expected.len() as isize || !buf.starts_with(self.expected) {
            return Err(io::Error::from_raw_os_error(libc::EXDEV));
        }
        Ok(())
    }
}

#[path = "../../../../tests/support/intake_placement.rs"]
mod tests;
