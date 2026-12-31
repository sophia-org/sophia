//! Private Linux lifetime trial. The synthetic process workload and the
//! fixed X client use the same monitor, pre-exec gate and wait protocol.
use std::fs;
use std::io::{self, Read, Write};
use std::os::fd::{AsFd, AsRawFd, BorrowedFd, FromRawFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::os::unix::process::ExitStatusExt;
use std::process::ExitStatus;
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(5);

/// The monitor belongs to the caller. Only it can release this launch.
/// The kernel holds the PID namespace until its init has reaped the tree.
pub struct Tree {
    pub pid: i32,
    init: OwnedFd,
    report: UnixStream,
    pub link: UnixStream,
    reaped: bool,
}

pub enum Workload {
    Lifetime,
    #[cfg(feature = "experimental-linux-direct")]
    X(Box<super::application_x::Client>),
}

impl Tree {
    pub fn prepare() -> io::Result<Self> {
        Self::prepare_for(Workload::Lifetime)
    }

    pub fn prepare_for(mut workload: Workload) -> io::Result<Self> {
        // SAFETY: read-only credential queries.
        let (uid, gid) = unsafe { (libc::getuid(), libc::getgid()) };
        if uid == 0 || gid == 0 {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let (owner, launch) = UnixStream::pair()?;
        owner.set_read_timeout(Some(TIMEOUT))?;
        owner.set_write_timeout(Some(TIMEOUT))?;
        let (report, reporter) = UnixStream::pair()?;
        // Keep the status path private to init. Do not let the workload
        // produce its own receipt by writing to the rendezvous.
        let channel = launch.as_raw_fd();
        let writer = reporter.as_raw_fd();
        if channel < 3 || writer <= 4 {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        report.set_read_timeout(Some(TIMEOUT))?;
        let mut pidfd = -1;
        let flags = libc::CLONE_NEWUSER
            | libc::CLONE_NEWNS
            | libc::CLONE_NEWNET
            | libc::CLONE_NEWIPC
            | libc::CLONE_NEWPID
            | libc::CLONE_PIDFD
            | libc::SIGCHLD;
        // SAFETY: x86-64 fork-like clone, separate memory, stack and files.
        // The third argument receives an owned pidfd atomically. The child
        // only uses raw kernel operations until exec or _exit, never unwinds.
        let pid =
            unsafe { libc::syscall(libc::SYS_clone, flags, 0usize, &mut pidfd, 0usize, 0usize) }
                as i32;
        if pid < 0 {
            return Err(io::Error::last_os_error());
        }
        if pid == 0 {
            init(channel, writer, owner.as_raw_fd(), &mut workload)
        }
        drop(launch);
        drop(reporter);
        let mut tree = Self {
            pid,
            // SAFETY: CLONE_PIDFD succeeded. No other handle owns the fd.
            init: unsafe { OwnedFd::from_raw_fd(pidfd) },
            report,
            link: owner,
            reaped: false,
        };

        // The parent can release only after init has armed parent death and
        // shed its copy of the owner end. Loss before that is EOF at the gate.
        tree.expect(b'I')?;
        let task = format!("/proc/{pid}");
        fs::write(format!("{task}/uid_map"), format!("{uid} {uid} 1\n"))?;
        fs::write(format!("{task}/setgroups"), "deny")?;
        fs::write(format!("{task}/gid_map"), format!("{gid} {gid} 1\n"))?;
        tree.link.write_all(b"M")?;
        tree.expect(b'P')?;
        Ok(tree)
    }

    fn expect(&mut self, expected: u8) -> io::Result<()> {
        let mut token = [0];
        self.link.read_exact(&mut token)?;
        if token[0] != expected {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(())
    }

    /// Only the fork child is allowed to consume the release. It has not
    /// executed yet and cannot create any descendants at this point.
    pub fn leader(&self) -> io::Result<i32> {
        let tasks = fs::read_to_string(format!("/proc/{}/task/{}/children", self.pid, self.pid))?;
        tasks
            .trim()
            .parse()
            .map_err(|_| io::ErrorKind::InvalidData.into())
    }

    pub fn release(&mut self) -> io::Result<()> {
        self.link.write_all(b"G")?;
        self.expect(b'A')
    }

    pub fn cancel(&self) -> io::Result<()> {
        signal(self.init.as_fd(), libc::SIGKILL)
    }

    /// Wait for PID 1 before trusting the leader's status. A signal to
    /// PID 1 cancels the whole launch, with no application result.
    pub fn complete(&mut self) -> io::Result<ExitStatus> {
        let status = self.wait()?;
        if !status.success() {
            return Err(io::Error::other(format!("launcher: {status}")));
        }
        let mut bytes = [0; 4];
        self.report.read_exact(&mut bytes)?;
        Ok(ExitStatus::from_raw(i32::from_ne_bytes(bytes)))
    }

    pub fn wait(&mut self) -> io::Result<ExitStatus> {
        if self.reaped {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        readable(self.init.as_fd())?;
        let mut status = 0;
        loop {
            // SAFETY: this is our own unreaped child. No group-wide wait in
            // the host, and the test never installs a global subreaper.
            let pid = unsafe { libc::waitpid(self.pid, &mut status, libc::WNOHANG) };
            if pid == self.pid {
                self.reaped = true;
                return Ok(ExitStatus::from_raw(status));
            }
            if pid == 0 {
                return Err(io::ErrorKind::WouldBlock.into());
            }
            let error = io::Error::last_os_error();
            if error.kind() != io::ErrorKind::Interrupted {
                return Err(error);
            }
        }
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        if !self.reaped {
            let _ = self.cancel();
            let _ = self.wait();
        }
    }
}

pub fn signal(fd: BorrowedFd<'_>, sig: i32) -> io::Result<()> {
    // SAFETY: signal the pinned process with no supplied signal information.
    if unsafe { libc::syscall(libc::SYS_pidfd_send_signal, fd.as_raw_fd(), sig, 0usize, 0) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

pub fn readable(fd: BorrowedFd<'_>) -> io::Result<()> {
    if !ready(fd, TIMEOUT)? {
        return Err(io::ErrorKind::TimedOut.into());
    }
    Ok(())
}

pub fn ready(fd: BorrowedFd<'_>, timeout: Duration) -> io::Result<bool> {
    let mut watch = libc::pollfd {
        fd: fd.as_raw_fd(),
        events: libc::POLLIN,
        revents: 0,
    };
    // SAFETY: one initialized entry with a live descriptor.
    let n = unsafe { libc::poll(&mut watch, 1, timeout.as_millis() as i32) };
    if n < 0 {
        return Err(io::Error::last_os_error());
    }
    if n == 0 {
        return Ok(false);
    }
    if watch.revents & libc::POLLIN == 0 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(true)
}

fn failed() -> ! {
    // SAFETY: never run destructors in a fork child.
    unsafe { libc::_exit(125) }
}

fn init(channel: i32, writer: i32, owner: i32, workload: &mut Workload) -> ! {
    // SAFETY: fork child, scalar syscalls and static NUL-terminated strings.
    // Close the host end before announcing readiness. The root pins can
    // occupy 3 and 4, so move the gate and report only after setup.
    unsafe {
        if libc::getpid() != 1
            || libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL, 0, 0, 0) != 0
            || libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) != 0
            || libc::close(owner) != 0
            || libc::write(channel, b"I".as_ptr().cast(), 1) != 1
        {
            failed();
        }
        let mut ready = 0u8;
        if libc::read(channel, (&mut ready as *mut u8).cast(), 1) != 1 || ready != b'M' {
            failed();
        }
        if libc::mount(
            std::ptr::null(),
            c"/".as_ptr(),
            std::ptr::null(),
            libc::MS_REC | libc::MS_PRIVATE,
            std::ptr::null(),
        ) != 0
        {
            failed();
        }
        match workload {
            Workload::Lifetime => {
                if libc::mount(
                    c"proc".as_ptr(),
                    c"/proc".as_ptr(),
                    c"proc".as_ptr(),
                    libc::MS_NOSUID | libc::MS_NODEV | libc::MS_NOEXEC,
                    std::ptr::null(),
                ) != 0
                {
                    failed();
                }
            }
            #[cfg(feature = "experimental-linux-direct")]
            Workload::X(client) => {
                if client.install().is_err() {
                    failed();
                }
            }
        }
        if libc::dup2(channel, 3) != 3
            || libc::fcntl(3, libc::F_SETFD, 0) != 0
            || libc::dup3(writer, 4, libc::O_CLOEXEC) != 4
            || libc::syscall(libc::SYS_close_range, 5u32, u32::MAX, 0) != 0
        {
            failed();
        }
        let header = [0x2008_0522u32, 0];
        let empty = [0u32; 6];
        if libc::syscall(libc::SYS_capset, header.as_ptr(), empty.as_ptr()) != 0 {
            failed();
        }
        let main = libc::syscall(libc::SYS_fork) as i32;
        if main == 0 {
            // A PID written by this child would be 2 on every launch.
            // Wait until the owner has pinned the outer process instead.
            let mut permit = 0u8;
            if libc::write(3, b"P".as_ptr().cast(), 1) != 1
                || libc::read(3, (&mut permit as *mut u8).cast(), 1) != 1
                || permit != b'G'
            {
                failed();
            }
            // Never hand a real program the gate or the status channel.
            #[cfg(feature = "experimental-linux-direct")]
            if let Workload::X(client) = workload {
                if libc::close(3) != 0 || libc::close(4) != 0 {
                    failed();
                }
                client.execute();
            }
            let args = [
                c"tree".as_ptr(),
                c"--exact".as_ptr(),
                c"fixture".as_ptr(),
                c"--ignored".as_ptr(),
                c"--nocapture".as_ptr(),
                std::ptr::null(),
            ];
            let env = [c"SOPHIA_TREE_FIXTURE=1".as_ptr(), std::ptr::null()];
            libc::execve(c"/proc/self/exe".as_ptr(), args.as_ptr(), env.as_ptr());
            failed();
        }
        if main < 0 || libc::syscall(libc::SYS_close_range, 0u32, 3u32, 0) != 0 {
            failed();
        }
        loop {
            let mut status = 0;
            let pid = libc::waitpid(-1, &mut status, libc::__WALL);
            if pid < 0 {
                if *libc::__errno_location() == libc::EINTR {
                    continue;
                }
                failed();
            }
            if pid == main {
                // Exiting PID 1 closes the namespace. The kernel kills and
                // reaps remaining tasks, including any in a new session.
                if libc::write(4, status.to_ne_bytes().as_ptr().cast(), 4) != 4 {
                    failed();
                }
                libc::_exit(0);
            }
        }
    }
}
