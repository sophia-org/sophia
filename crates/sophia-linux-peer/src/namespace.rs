//! A Linux process tree supervised by the caller's ordinary Child handle.
//! Build the entire filesystem plan in the parent. Only the inner process
//! returns to Command's exec path. Its PID namespace dies with it.
use std::ffi::{CStr, CString};
use std::io;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};

mod mounts;
mod policy;
use mounts::Root;

pub struct Namespace {
    root: Root,
    cwd: CString,
    hostname: CString,
}

impl Namespace {
    pub fn new(hostname: &str, cwd: &Path) -> io::Result<Self> {
        if !cwd.is_absolute() || hostname.is_empty() || hostname.len() > 64 {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        Ok(Self {
            root: Root::new()?,
            cwd: CString::new(cwd.as_os_str().as_encoded_bytes())?,
            hostname: CString::new(hostname)?,
        })
    }

    /// A private procfs and generic device files for desktop roles.
    pub fn desktop(&mut self) -> io::Result<()> {
        self.root.system()
    }

    /// A signer receives the selected store through a read-only mount.
    /// Its caller supplies the connected control endpoint as standard input.
    pub fn signer(program: &Path, store: std::fs::File) -> io::Result<Command> {
        // SAFETY: scalar credential queries only.
        if unsafe { libc::getuid() != 0 || libc::geteuid() != 0 }
            || !program.is_absolute()
            || !program.is_file()
            || !store.metadata()?.is_dir()
        {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let mut ns = Self::new("sophia-domain", Path::new("/key"))?;
        ns.bind(Path::new("/usr/lib"), Path::new("/usr/lib"), false)?;
        for path in [Path::new("/usr/lib64"), Path::new("/nix/store")] {
            match std::fs::symlink_metadata(path) {
                Ok(meta) if meta.is_dir() => ns.bind(path, path, false)?,
                Ok(meta) if path == Path::new("/usr/lib64") && meta.is_symlink() => {
                    ns.bind(path, path, false)?;
                }
                Err(error) if error.kind() == io::ErrorKind::NotFound => (),
                _ => return Err(io::ErrorKind::InvalidInput.into()),
            }
        }
        let cache = Path::new("/etc/ld.so.cache");
        if cache.try_exists()? {
            ns.bind(cache, cache, false)?;
        }
        ns.bind(program, Path::new("/signer"), false)?;
        ns.root.add(store, Path::new("/key"), false, None)?;
        let mut command = Command::new("/signer");
        command
            .env_clear()
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        crate::cloexec_inherited_fds_on_exec(&mut command);
        ns.install(&mut command)?;
        Ok(command)
    }

    /// Bind one selected file, socket or directory. No path grant authorizes a device.
    pub fn bind(&mut self, source: &Path, destination: &Path, writable: bool) -> io::Result<()> {
        self.root.bind(source, destination, writable, None)
    }

    /// The policy owner must supply the identity it admitted, including the inode.
    pub fn device(
        &mut self,
        source: &Path,
        destination: &Path,
        identity: (u64, u64, u64),
    ) -> io::Result<()> {
        self.root.bind(source, destination, true, Some(identity))
    }

    /// Install after any provenance gate and descriptor handoff. The caller
    /// supplies a cleared environment and remains responsible for reaping.
    pub fn install(mut self, command: &mut Command) -> io::Result<()> {
        self.root
            .pin_covered_program(Path::new(command.get_program()))?;
        let filter = policy::filter();
        prepare(command);
        // SAFETY: all names, descriptors and buffers are retained by the
        // command. Only raw syscalls and errno are used in either child.
        unsafe {
            command.pre_exec(move || {
                check(libc::sethostname(
                    self.hostname.as_ptr(),
                    self.hostname.as_bytes().len(),
                ))?;
                self.root.install()?;
                check(libc::chdir(self.cwd.as_ptr()))?;
                policy::restrict(&filter)
            });
        }
        Ok(())
    }
}

/// Re-execute a trusted test driver as namespace init. The driver still
/// has to construct its filesystem and drop its last namespace capabilities
/// before running any workload: SYS_ADMIN, and SETFCAP when it is UID 0.
/// Never use this for desktop roles.
pub fn isolate(command: &mut Command) -> io::Result<()> {
    if command.get_program() != std::env::current_exe()?.as_os_str() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    prepare(command);
    // SAFETY: a scalar credential query. The namespace keeps this uid.
    let root = unsafe { libc::getuid() } == 0;
    // SAFETY: post-fork calls only use stack buffers and raw Linux APIs.
    unsafe {
        command.pre_exec(move || {
            loopback()?;
            policy::mount_capability(root)
        });
    }
    Ok(())
}

fn prepare(command: &mut Command) {
    // SAFETY: scalar credential queries before fork.
    let (uid, gid) = unsafe { (libc::getuid(), libc::getgid()) };
    let user = format!("{uid} {uid} 1\n");
    let group = format!("{gid} {gid} 1\n");
    crate::bind_service_on_exec(command);
    // SAFETY: mappings prepared in the parent. The monitor never returns.
    unsafe {
        command.pre_exec(move || {
            start_inner()?;
            write_map(c"/proc/self/uid_map", user.as_bytes())?;
            write_map(c"/proc/self/setgroups", b"deny")?;
            write_map(c"/proc/self/gid_map", group.as_bytes())?;
            check(libc::setsid())?;
            Ok(())
        });
    }
}

fn loopback() -> io::Result<()> {
    use libc::*;
    // SAFETY: a zero-filled ifreq with terminated interface name. These
    // two ioctls read and write only the flags field of the union.
    unsafe {
        let mut request = std::mem::zeroed::<ifreq>();
        request.ifr_name[0] = b'l' as _;
        request.ifr_name[1] = b'o' as _;
        let socket = socket(AF_INET, SOCK_DGRAM | SOCK_CLOEXEC, 0);
        check(socket)?;
        check(ioctl(socket, SIOCGIFFLAGS as _, &mut request))?;
        request.ifr_ifru.ifru_flags |= IFF_UP as i16;
        check(ioctl(socket, SIOCSIFFLAGS as _, &request))?;
        check(close(socket))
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
    // SAFETY: one complete mapping or failure, no descriptor crosses exec.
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

// The monitor never enters the child's namespaces. It closes every fd,
// including std's exec-error pipe, so only the inner exec can signal readiness.
fn start_inner() -> io::Result<()> {
    use libc::*;
    // SAFETY: fork-like clone, separate stack, address space and descriptors.
    // Both branches stay in the post-fork syscall-only region. A pidfd closes
    // the race between creation and arming the inner parent-death signal.
    unsafe {
        let monitor = syscall(SYS_pidfd_open, getpid(), 0) as i32;
        check(monitor)?;
        let flags = CLONE_NEWUSER
            | CLONE_NEWNS
            | CLONE_NEWPID
            | CLONE_NEWNET
            | CLONE_NEWIPC
            | CLONE_NEWUTS
            | CLONE_NEWCGROUP
            | SIGCHLD;
        let peer = syscall(SYS_clone, flags, 0usize, 0usize, 0usize, 0usize) as i32;
        check(peer)?;
        if peer > 0 {
            if syscall(SYS_close_range, 0u32, u32::MAX, 0u32) != 0 {
                kill(peer, SIGKILL);
                _exit(125);
            }
            let mut status = 0;
            loop {
                let rc = waitpid(peer, &mut status, 0);
                if rc == peer {
                    break;
                }
                if rc != -1 || io::Error::last_os_error().raw_os_error() != Some(EINTR) {
                    _exit(125);
                }
            }
            if WIFEXITED(status) {
                _exit(WEXITSTATUS(status));
            }
            _exit(128 + WTERMSIG(status));
        }
        crate::set_parent_death_kill()?;
        let mut fd = pollfd {
            fd: monitor,
            events: POLLIN,
            revents: 0,
        };
        if poll(&mut fd, 1, 0) != 0 || getpid() != 1 {
            return Err(io::Error::from_raw_os_error(ESRCH));
        }
        check(close(monitor))
    }
}
