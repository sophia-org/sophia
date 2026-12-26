//! Single-owner, fixed-image launch of the trusted diagnostic. The parent must
//! exclusively reap its children and must never ignore SIGCHLD.
use super::DarwinChild;
use std::{
    ffi::CString,
    io,
    os::{
        fd::{AsRawFd, FromRawFd, OwnedFd},
        unix::{ffi::OsStrExt, net::UnixStream, process::ExitStatusExt},
    },
    process::ExitStatus,
    ptr,
    sync::Arc,
};

fn checked(errno: i32) -> io::Result<()> {
    if errno == 0 {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(errno))
    }
}

struct Actions(libc::posix_spawn_file_actions_t);
impl Drop for Actions {
    fn drop(&mut self) {
        // SAFETY: only successful initialization constructs this owner.
        unsafe { libc::posix_spawn_file_actions_destroy(&mut self.0) };
    }
}
struct Attributes(libc::posix_spawnattr_t);
impl Drop for Attributes {
    fn drop(&mut self) {
        // SAFETY: only successful initialization constructs this owner.
        unsafe { libc::posix_spawnattr_destroy(&mut self.0) };
    }
}

pub struct DarwinProcess {
    pid: libc::pid_t,
    status: Option<ExitStatus>,
}

impl DarwinProcess {
    /// Snapshot descriptor numbers at quiescent boundaries of the diagnostic.
    /// No ownership is taken, even when a descriptor is invalid.
    pub fn open_descriptors() -> io::Result<Vec<i32>> {
        // SAFETY: getdtablesize has no pointer arguments.
        let limit = unsafe { libc::getdtablesize() };
        if limit <= 0 {
            return Err(io::Error::last_os_error());
        }
        let mut open = Vec::new();
        for fd in 0..limit {
            // SAFETY: F_GETFD validates the integer without modifying the fd.
            if unsafe { libc::fcntl(fd, libc::F_GETFD) } >= 0 {
                open.push(fd);
            } else {
                let e = io::Error::last_os_error();
                if e.raw_os_error() != Some(libc::EBADF) {
                    return Err(e);
                }
            }
        }
        Ok(open)
    }

    /// The parent supplies a private socket, never an executable or environment.
    /// Reopen stdio to exclude accidental capabilities in the parent's stdio.
    pub fn spawn_self(path: &str, mode: &str, channel: UnixStream) -> io::Result<Self> {
        Self::spawn_with_inbox(path, mode, channel, None)
    }

    /// Optionally give the fixed producer a private bootstrap send right.
    pub fn spawn_with_inbox(
        path: &str,
        mode: &str,
        channel: UnixStream,
        frames: Option<&super::FrameInbox>,
    ) -> io::Result<Self> {
        let image = CString::new(std::env::current_exe()?.as_os_str().as_bytes())?;
        Self::spawn(image, path, mode, channel, frames)
    }

    /// The companion is a separate executable staged by the trusted owner.
    /// A mode string alone must never switch a self-launch to this path.
    /// The private directory must remain under exclusive owner control
    /// through posix_spawn, which takes a path, not the checked descriptor.
    pub fn spawn_companion(
        path: &str,
        channel: UnixStream,
        frames: &super::FrameInbox,
        staged: std::fs::File,
    ) -> io::Result<Self> {
        use std::os::unix::fs::MetadataExt;
        let dir = format!("/tmp/sophia-session-{}", std::process::id());
        if path != format!("{dir}/role") {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let image = format!("{dir}/app");
        let name = std::fs::symlink_metadata(&image)?;
        let file = staged.metadata()?;
        if !name.is_file() || name.dev() != file.dev() || name.ino() != file.ino() {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        drop(staged);
        Self::spawn(CString::new(image)?, path, "app", channel, Some(frames))
    }

    fn spawn(
        image: CString,
        path: &str,
        mode: &str,
        channel: UnixStream,
        frames: Option<&super::FrameInbox>,
    ) -> io::Result<Self> {
        let path = CString::new(path)?;
        let mode = CString::new(mode)?;
        let argv = [
            image.as_ptr().cast_mut(),
            c"--child".as_ptr().cast_mut(),
            path.as_ptr().cast_mut(),
            mode.as_ptr().cast_mut(),
            ptr::null_mut(),
        ];
        let env = [
            c"SOPHIA_LAUNCH_AUTH_FD=3".as_ptr().cast_mut(),
            ptr::null_mut(),
        ];
        // SAFETY: channel is live. Use a distinct source even when it is fd 3.
        let source = unsafe { libc::fcntl(channel.as_raw_fd(), libc::F_DUPFD_CLOEXEC, 4) };
        if source < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: fcntl returned a new owned descriptor.
        let source = unsafe { OwnedFd::from_raw_fd(source) };
        let mut pid = 0;
        // SAFETY: all strings and arrays are terminated and live through spawn.
        // Each POSIX object is initialized before use and destroyed once.
        unsafe {
            let mut raw = ptr::null_mut();
            checked(libc::posix_spawnattr_init(&mut raw))?;
            let mut attrs = Attributes(raw);
            if let Some(frames) = frames {
                checked(frames.install(&mut attrs.0))?;
            }
            checked(libc::posix_spawnattr_setflags(
                &mut attrs.0,
                libc::POSIX_SPAWN_CLOEXEC_DEFAULT as i16,
            ))?;
            let mut raw = ptr::null_mut();
            checked(libc::posix_spawn_file_actions_init(&mut raw))?;
            let mut actions = Actions(raw);
            for fd in 0..=2 {
                checked(libc::posix_spawn_file_actions_addopen(
                    &mut actions.0,
                    fd,
                    c"/dev/null".as_ptr(),
                    libc::O_RDWR,
                    0,
                ))?;
            }
            checked(libc::posix_spawn_file_actions_adddup2(
                &mut actions.0,
                source.as_raw_fd(),
                3,
            ))?;
            checked(libc::posix_spawn(
                &mut pid,
                image.as_ptr(),
                &actions.0,
                &attrs.0,
                argv.as_ptr(),
                env.as_ptr(),
            ))?;
        }
        Ok(Self { pid, status: None })
    }

    /// Subscribe before pinning. A short-lived child must fail closed even
    /// when it exits between the two kernel calls.
    pub fn watch(&mut self) -> io::Result<(Arc<DarwinChild>, OwnedFd)> {
        if self.try_wait()?.is_some() {
            return Err(io::ErrorKind::NotFound.into());
        }
        // SAFETY: kqueue takes no arguments and returns a new descriptor.
        let fd = unsafe { libc::kqueue() };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: successful kqueue transfers unique ownership.
        let queue = unsafe { OwnedFd::from_raw_fd(fd) };
        let change = libc::kevent {
            ident: self.pid as usize,
            filter: libc::EVFILT_PROC,
            flags: libc::EV_ADD | libc::EV_ONESHOT,
            fflags: libc::NOTE_EXIT,
            data: 0,
            udata: ptr::null_mut(),
        };
        // SAFETY: one valid change, no output events or timeout.
        if unsafe { libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC) } < 0
            || unsafe { libc::kevent(fd, &change, 1, ptr::null_mut(), 0, ptr::null()) } < 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok((Arc::new(DarwinChild::pin_spawned(self.pid as u32)?), queue))
    }

    fn wait(&mut self, flags: i32) -> io::Result<Option<ExitStatus>> {
        while self.status.is_none() {
            let mut status = 0;
            // SAFETY: this owner waits only for its own unreaped direct child.
            let result = unsafe { libc::waitpid(self.pid, &mut status, flags) };
            if result == 0 {
                break;
            }
            if result < 0 {
                let error = io::Error::last_os_error();
                if error.kind() == io::ErrorKind::Interrupted {
                    continue;
                }
                return Err(error);
            }
            self.status = Some(ExitStatus::from_raw(status));
        }
        Ok(self.status)
    }

    pub fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        self.wait(libc::WNOHANG)
    }
}
impl Drop for DarwinProcess {
    fn drop(&mut self) {
        if let Ok(None) = self.try_wait() {
            // SAFETY: while unreaped this child's PID cannot be reused.
            unsafe { libc::kill(self.pid, libc::SIGKILL) };
            let _ = self.wait(0);
        }
    }
}
