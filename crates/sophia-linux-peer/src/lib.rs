//! Narrow kernel ABI operations absent from the runtime's safe syscall
//! dependency: socket peer queries and child-process descriptor hooks.
//!
//! Linux is the reference. FreeBSD implements what its kernel can guarantee
//! equally; every other operation returns `ErrorKind::Unsupported` there.
//! Darwin implements a single launch channel, the disconnect check and a
//! wake channel. Other operations refuse in `unsupported`.
use std::io;
use std::os::fd::{AsRawFd, BorrowedFd, FromRawFd, OwnedFd};

#[cfg(all(
    target_os = "linux",
    any(
        feature = "experimental-resident-transfer",
        feature = "experimental-panel-exchange"
    )
))]
pub mod byte_stream;
#[cfg(target_os = "macos")]
mod darwin_fifo;
#[cfg(target_os = "macos")]
mod darwin_launch;
mod exec_gate;
#[cfg(all(
    target_os = "linux",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
pub mod namespace;
#[cfg(all(target_os = "linux", feature = "experimental-linux-direct"))]
mod single_process;
#[cfg(all(
    target_os = "linux",
    target_arch = "x86_64",
    target_pointer_width = "64",
    feature = "experimental-linux-direct"
))]
pub use single_process::{ApplicationRoot, ProcessPackage};
#[cfg(all(target_os = "linux", feature = "experimental-linux-direct"))]
pub use single_process::{SingleProcess, restrict_single_process_on_exec};
#[cfg(any(target_os = "linux", target_os = "freebsd", target_os = "macos"))]
mod exit_handle;
#[cfg(all(target_os = "linux", feature = "experimental-resident-transfer"))]
pub mod launch_limit;
#[cfg(all(
    target_os = "linux",
    target_pointer_width = "64",
    target_has_atomic = "64",
    feature = "experimental-panel-exchange"
))]
pub mod panel_sheet;
mod pixel_source;
#[cfg(any(target_os = "linux", test))]
mod placement;
#[cfg(target_os = "linux")]
pub use placement::linux::place_host_application;
#[cfg(all(feature = "queue-test", target_os = "linux", target_arch = "x86_64"))]
#[path = "../tests/support/queue.rs"]
pub mod queue_test;
#[cfg(feature = "experimental-resident-transfer")]
mod resident_pixels;
#[cfg(all(target_os = "linux", feature = "experimental-resident-transfer"))]
pub use resident_pixels::PinFailure;
#[cfg(all(
    feature = "experimental-resident-transfer",
    target_arch = "x86_64",
    target_os = "linux"
))]
pub use resident_pixels::intake;
#[cfg(feature = "experimental-resident-transfer")]
pub use resident_pixels::{ResidentPixels, ResidentReserveError};
mod producer_ring;
#[cfg(any(target_os = "linux", target_os = "freebsd"))]
mod rights;
mod sealed_file;
#[cfg(any(target_os = "linux", target_os = "freebsd"))]
mod sealed_mapping;
#[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
mod unsupported;
pub use exec_gate::{ExecGate, ExecGateChild};
#[cfg(any(target_os = "linux", target_os = "freebsd", target_os = "macos"))]
pub use exit_handle::child_exit_handle;
pub use pixel_source::{MAX_PIXEL_SOURCE, PixelSource, PixelView};
#[cfg(target_has_atomic = "64")]
pub use producer_ring::AtomicRing;
pub use producer_ring::ProducerRing;
#[cfg(any(target_os = "linux", target_os = "freebsd"))]
pub use rights::receive_rights;
pub use sealed_file::sealed_file;
#[cfg(any(target_os = "linux", target_os = "freebsd"))]
pub use sealed_mapping::SealedMapping;
#[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
pub use unsupported::{SealedMapping, receive_rights, recv_plain, socket_peer_credentials};
#[cfg(not(any(target_os = "linux", target_os = "freebsd", target_os = "macos")))]
pub use unsupported::{child_exit_handle, peer_gone, random, wake_pair};
#[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
use unsupported::{
    refuse_exec as mark_non_stdio_cloexec, refuse_exec as set_no_new_privs,
    refuse_exec as set_parent_death_kill,
};

/// What one message carried: its byte count and the descriptors it installed.
pub struct ReceivedRights {
    pub bytes: usize,
    pub descriptors: [Option<OwnedFd>; 4],
    pub count: usize,
}

/// Duplicate an inherited descriptor without claiming ownership of its number.
/// An invalid number returns EBADF; callers must authenticate the channel.
pub fn duplicate_inherited_fd(descriptor: i32) -> io::Result<OwnedFd> {
    // SAFETY: fcntl accepts any integer descriptor and validates it in the
    // kernel. No Rust borrow or ownership is asserted for the supplied number.
    let duplicate = unsafe { libc::fcntl(descriptor, libc::F_DUPFD_CLOEXEC, 3) };
    if duplicate < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: successful F_DUPFD_CLOEXEC returns a fresh owned descriptor.
    Ok(unsafe { OwnedFd::from_raw_fd(duplicate) })
}

/// Fill `bytes`, at most 256, from the kernel's generator, all or none. It never
/// waits: a kernel that has not gathered enough yet is an error.
#[cfg(any(target_os = "linux", target_os = "freebsd", target_os = "macos"))]
pub fn random(bytes: &mut [u8]) -> io::Result<()> {
    if bytes.len() > 256 {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    // SAFETY: the kernel writes at most the length of this live buffer.
    let filled =
        unsafe { libc::getrandom(bytes.as_mut_ptr().cast(), bytes.len(), libc::GRND_NONBLOCK) };
    // Darwin seeds its generator before the first process, so this never waits.
    #[cfg(target_os = "macos")]
    // SAFETY: as above. Zero means that the whole buffer was filled.
    let filled = match unsafe { libc::getentropy(bytes.as_mut_ptr().cast(), bytes.len()) } {
        0 => bytes.len() as isize,
        failed => failed as isize,
    };
    if filled < 0 {
        return Err(io::Error::last_os_error());
    }
    if filled as usize != bytes.len() {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    Ok(())
}

/// A wake channel as (reader, writer). Both ends are nonblocking and
/// close-on-exec from creation, so no program another thread starts can keep
/// them. A wake is a hint and carries no authority. Keep both ends alive
/// while waiting. On Darwin without pipe2 an unlinked FIFO wakes on bytes
/// but poll need not report the last writer closing.
#[cfg(any(target_os = "linux", target_os = "freebsd", target_os = "macos"))]
pub fn wake_pair() -> io::Result<(OwnedFd, OwnedFd)> {
    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    use libc::pipe2;
    #[cfg(target_os = "macos")]
    let pipe2 = match darwin_symbol(c"pipe2")? {
        None => return darwin_fifo::open(),
        // SAFETY: sys/unistd.h declares int pipe2(int [2], int).
        Some(symbol) => unsafe { std::mem::transmute::<*mut libc::c_void, Pipe2>(symbol) },
    };
    let mut ends: [libc::c_int; 2] = [-1; 2];
    // SAFETY: pipe2 fills the live two-descriptor array.
    if unsafe { pipe2(ends.as_mut_ptr(), libc::O_CLOEXEC | libc::O_NONBLOCK) } < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: a successful pipe2 returns two fresh owned descriptors.
    Ok(unsafe { (OwnedFd::from_raw_fd(ends[0]), OwnedFd::from_raw_fd(ends[1])) })
}

#[cfg(target_os = "macos")]
type Pipe2 = unsafe extern "C" fn(*mut libc::c_int, libc::c_int) -> libc::c_int;

// The Apple SDK declares pipe2 from macOS 27. A hard reference would
// prevent the whole binary from loading on older systems. A pipe followed
// by fcntl would let a concurrent exec inherit the original descriptors.
#[cfg(target_os = "macos")]
fn darwin_symbol(name: &std::ffi::CStr) -> io::Result<Option<*mut libc::c_void>> {
    // SAFETY: the path is NUL-terminated. Look only in the already loaded
    // system library, including its re-exports, never in the application.
    let library = unsafe {
        libc::dlopen(
            c"/usr/lib/libSystem.B.dylib".as_ptr(),
            libc::RTLD_NOLOAD | libc::RTLD_FIRST | libc::RTLD_LOCAL | libc::RTLD_LAZY,
        )
    };
    if library.is_null() {
        return Err(io::ErrorKind::Unsupported.into());
    }
    // SAFETY: the handle is live. Drop only this lookup's reference.
    // libSystem is a dependency of the executable for its entire lifetime.
    let symbol = unsafe {
        let symbol = libc::dlsym(library, name.as_ptr());
        libc::dlclose(library);
        symbol
    };
    Ok((!symbol.is_null()).then_some(symbol))
}

/// Whether the peer has stopped sending: it closed, or shut down its writing
/// half. Bytes still unread stay unread and do not count as an answer.
///
/// A caller must treat an error as gone. Pass only a connected socket: for any
/// other descriptor the answer means nothing and differs between hosts. A copy
/// of the peer's end in another process keeps the peer present.
#[cfg(any(target_os = "linux", target_os = "freebsd", target_os = "macos"))]
pub fn peer_gone(socket: BorrowedFd<'_>) -> io::Result<bool> {
    let mut state = libc::pollfd {
        fd: socket.as_raw_fd(),
        // Darwin reports a half-close as POLLIN | POLLHUP only with read interest.
        #[cfg(target_os = "macos")]
        events: libc::POLLIN,
        #[cfg(any(target_os = "linux", target_os = "freebsd"))]
        events: libc::POLLRDHUP,
        revents: 0,
    };
    // SAFETY: poll receives one live initialized descriptor record.
    match unsafe { libc::poll(&mut state, 1, 0) } {
        ready if ready < 0 => Err(io::Error::last_os_error()),
        // POLLIN alone is queued data. Leave it for the next server turn.
        #[cfg(target_os = "macos")]
        1 if state.revents == libc::POLLIN => Ok(false),
        ready => Ok(ready != 0),
    }
}

/// FreeBSD has no descriptor for a socket's connector, so a peer cannot be
/// pinned against PID reuse there.
#[cfg(not(target_os = "linux"))]
pub fn socket_peer_pidfd(_socket: BorrowedFd<'_>) -> io::Result<OwnedFd> {
    Err(io::ErrorKind::Unsupported.into())
}

/// A reference to the connector captured by the socket, immune to numeric PID reuse.
#[cfg(target_os = "linux")]
pub fn socket_peer_pidfd(socket: BorrowedFd<'_>) -> io::Result<OwnedFd> {
    let mut descriptor: libc::c_int = -1;
    let mut length = std::mem::size_of_val(&descriptor) as libc::socklen_t;
    // SAFETY: both output pointers describe live, correctly sized stack objects.
    let result = unsafe {
        libc::getsockopt(
            socket.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERPIDFD,
            (&mut descriptor as *mut libc::c_int).cast(),
            &mut length,
        )
    };
    if result < 0 {
        return Err(io::Error::last_os_error());
    }
    if descriptor < 0 {
        return Err(io::Error::other("SO_PEERPIDFD returned no descriptor"));
    }
    // SAFETY: a successful SO_PEERPIDFD transfers a fresh close-on-exec descriptor.
    let descriptor = unsafe { OwnedFd::from_raw_fd(descriptor) };
    if length as usize != std::mem::size_of::<libc::c_int>() {
        return Err(io::Error::other("SO_PEERPIDFD size"));
    }
    Ok(descriptor)
}

/// Receive only ordinary bytes. Kernel-installed rights are closed before
/// rejecting ancillary data, even on a truncated message or peek.
#[cfg(any(target_os = "linux", target_os = "freebsd"))]
pub fn recv_plain(socket: BorrowedFd<'_>, buffer: &mut [u8], peek: bool) -> io::Result<usize> {
    let mut iov = libc::iovec {
        iov_base: buffer.as_mut_ptr().cast(),
        iov_len: buffer.len(),
    };
    // Word alignment also satisfies cmsghdr alignment. The kernel closes rights
    // which did not fit this buffer; we own and close every one which did.
    let mut ancillary = [0_usize; 32];
    // SAFETY: zero is a valid empty msghdr; its pointer fields are filled below.
    let mut header: libc::msghdr = unsafe { std::mem::zeroed() };
    header.msg_iov = &mut iov;
    header.msg_iovlen = 1;
    header.msg_control = ancillary.as_mut_ptr().cast();
    header.msg_controllen = std::mem::size_of_val(&ancillary) as _;
    let flags = libc::MSG_CMSG_CLOEXEC | libc::MSG_DONTWAIT | if peek { libc::MSG_PEEK } else { 0 };
    // SAFETY: the msghdr refers only to the live buffers above for this syscall.
    let count = unsafe { libc::recvmsg(socket.as_raw_fd(), &mut header, flags) };
    if count < 0 {
        return Err(io::Error::last_os_error());
    }
    let had_ancillary = header.msg_controllen != 0;
    #[cfg(target_os = "linux")]
    let installed = true;
    // A FreeBSD peek copies the kernel's internal form and installs nothing:
    // its payload must not be read as descriptors.
    #[cfg(target_os = "freebsd")]
    let installed = !peek;
    // SAFETY: libc's traversal checks the bounds of the kernel-filled buffer.
    unsafe {
        let mut item = libc::CMSG_FIRSTHDR(&header);
        while installed && !item.is_null() {
            if (*item).cmsg_level == libc::SOL_SOCKET && (*item).cmsg_type == libc::SCM_RIGHTS {
                let bytes = rights::cmsg_len(&*item).saturating_sub(libc::CMSG_LEN(0) as usize);
                for index in 0..bytes / std::mem::size_of::<libc::c_int>() {
                    let fd = std::ptr::read_unaligned(
                        libc::CMSG_DATA(item).cast::<libc::c_int>().add(index),
                    );
                    drop(OwnedFd::from_raw_fd(fd));
                }
            }
            item = libc::CMSG_NXTHDR(&header, item);
        }
    }
    // Before any refusal: on FreeBSD this also ends a connection whose
    // remaining bytes would read as the next record.
    let whole = rights::whole_record(socket, count as usize, header.msg_flags)?;
    if had_ancillary || header.msg_flags & (libc::MSG_CTRUNC | libc::MSG_TRUNC) != 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "control ancillary data is forbidden",
        ));
    }
    if !whole {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "control record is incomplete",
        ));
    }
    Ok(count as usize)
}

/// The PID, UID and GID the kernel recorded when the peer connected, or for
/// both ends when a socket pair was created. The PID is a number only: nothing
/// here pins the process, and a connector that this PID namespace cannot see
/// is reported as 0.
///
/// METADATA, NEVER AUTHORITY. Credentials may refuse a peer. They must never
/// admit one by themselves. A host without all three fields refuses.
#[cfg(target_os = "linux")]
pub fn socket_peer_credentials(socket: BorrowedFd<'_>) -> io::Result<(i32, u32, u32)> {
    // SAFETY: zero initializes a plain credential record; getsockopt fills it.
    let mut credentials: libc::ucred = unsafe { std::mem::zeroed() };
    let mut length = std::mem::size_of_val(&credentials) as libc::socklen_t;
    // SAFETY: the output pointer and length refer to the live record above.
    let result = unsafe {
        libc::getsockopt(
            socket.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&mut credentials as *mut libc::ucred).cast(),
            &mut length,
        )
    };
    if result < 0 {
        return Err(io::Error::last_os_error());
    }
    if length as usize != std::mem::size_of::<libc::ucred>() {
        return Err(io::Error::other("SO_PEERCRED record"));
    }
    Ok((credentials.pid, credentials.uid, credentials.gid))
}

/// The PID, UID and GID the kernel recorded when the peer connected. The PID is
/// a number only: nothing here pins the process.
///
/// METADATA, NEVER AUTHORITY. Credentials may refuse a peer. They must never
/// admit one by themselves.
#[cfg(target_os = "freebsd")]
pub fn socket_peer_credentials(socket: BorrowedFd<'_>) -> io::Result<(i32, u32, u32)> {
    // From sys/un.h; absent from libc.
    const SOL_LOCAL: libc::c_int = 0;
    // SAFETY: zero initializes a plain credential record; getsockopt fills it.
    let mut credentials: libc::xucred = unsafe { std::mem::zeroed() };
    let mut length = std::mem::size_of_val(&credentials) as libc::socklen_t;
    // SAFETY: the output pointer and length refer to the live record above.
    let result = unsafe {
        libc::getsockopt(
            socket.as_raw_fd(),
            SOL_LOCAL,
            libc::LOCAL_PEERCRED,
            (&mut credentials as *mut libc::xucred).cast(),
            &mut length,
        )
    };
    if result < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the union was zeroed, then filled by the kernel with a pid.
    let pid = unsafe { credentials.cr_pid__c_anonymous_union.cr_pid };
    if length as usize != std::mem::size_of::<libc::xucred>()
        || credentials.cr_version != libc::XUCRED_VERSION
        || credentials.cr_ngroups < 1
        || pid <= 0
    {
        return Err(io::Error::other("LOCAL_PEERCRED record"));
    }
    Ok((pid, credentials.cr_uid, credentials.cr_groups[0]))
}

/// Return the UID only for the expected socket peer. Reject an invisible
/// PID before converting it. The caller must independently pin the process.
pub fn socket_peer_uid(socket: BorrowedFd<'_>, pid: u32) -> io::Result<u32> {
    match socket_peer_credentials(socket)? {
        (peer, uid, _) if peer > 0 && peer as u32 == pid => Ok(uid),
        _ => Err(io::Error::other(
            "process identity does not name the socket peer",
        )),
    }
}

/// Without a pinned connector the start time could belong to a reused PID.
#[cfg(not(target_os = "linux"))]
pub fn socket_peer_start_time(_socket: BorrowedFd<'_>, _pid: u32) -> io::Result<u64> {
    Err(io::ErrorKind::Unsupported.into())
}

/// Start identity read while the socket-pinned connector is still alive. PID
/// numbers alone cannot authenticate provenance after a connector exits.
#[cfg(target_os = "linux")]
pub fn socket_peer_start_time(socket: BorrowedFd<'_>, pid: u32) -> io::Result<u64> {
    let pin = socket_peer_pidfd(socket)?;
    socket_peer_uid(socket, pid)?;
    let alive = || -> io::Result<()> {
        let mut descriptor = libc::pollfd {
            fd: pin.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        // SAFETY: poll receives one live initialized descriptor record.
        let ready = unsafe { libc::poll(&mut descriptor, 1, 0) };
        if ready == 0 {
            Ok(())
        } else {
            Err(io::Error::other(
                "X connector exited during identity capture",
            ))
        }
    };
    alive()?;
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat"))?;
    let fields = stat
        .rsplit_once(')')
        .ok_or_else(|| io::Error::other("process stat lacks comm"))?
        .1
        .split_whitespace()
        .collect::<Vec<_>>();
    let start = fields
        .get(19)
        .and_then(|s| s.parse::<u64>().ok())
        .filter(|v| *v != 0)
        .ok_or_else(|| io::Error::other("process stat lacks start time"))?;
    alive()?;
    Ok(start)
}

/// Mark every descriptor above stdio close-on-exec in the child, after fork
/// and before exec.
///
/// MARKS, DOES NOT CLOSE. `close_range(3, u32::MAX, CLOSE_RANGE_CLOEXEC)`
/// only sets the flag, so descriptors stay open until the exec itself: the
/// pipe `std` uses to report a failed exec keeps working, and stdio (0..=2) is
/// untouched. The parent's descriptors and their flags are not changed.
///
/// FAILS CLOSED. Any failure -- `ENOSYS` before Linux 5.11 or under a seccomp
/// filter, `EINVAL` where the flag is unsupported -- is returned from the
/// hook, so `spawn` fails rather than exec with descriptors still inherited.
/// There is no fallback.
///
/// HOOK ORDER. Hooks run in registration order. A hook registered after this
/// one must not reopen a descriptor or clear `FD_CLOEXEC` on one that is meant
/// to be excluded; this function installs no intentional descriptor handoff.
pub fn cloexec_inherited_fds_on_exec(command: &mut std::process::Command) {
    use std::os::unix::process::CommandExt as _;
    // SAFETY: the callback runs in the forked child, where only
    // async-signal-safe work is allowed. It makes one raw syscall and reads
    // errno: no allocation, logging, locking or panicking path, and it
    // captures nothing.
    unsafe {
        command.pre_exec(mark_non_stdio_cloexec);
    }
}

/// Masking needs a private mount namespace, which FreeBSD lacks. Refuse the
/// launch instead of exposing the directories.
#[cfg(not(target_os = "linux"))]
pub fn mask_directories_on_exec(
    _command: &mut std::process::Command,
    _directories: &[&std::fs::File],
) -> io::Result<()> {
    Err(io::ErrorKind::Unsupported.into())
}

/// Hide stable, manager-owned directories in the child only. The caller
/// must exclude aliases and keep the paths and their parents immutable
/// through spawn. Open descriptors still work until exec.
#[cfg(target_os = "linux")]
pub fn mask_directories_on_exec(
    command: &mut std::process::Command,
    directories: &[&std::fs::File],
) -> io::Result<()> {
    use std::os::unix::{ffi::OsStrExt, fs::MetadataExt, process::CommandExt};
    let mut targets = Vec::new();
    for dir in directories {
        let path = std::fs::read_link(format!("/proc/self/fd/{}", dir.as_raw_fd()))?;
        let expected = dir.metadata()?;
        let found = std::fs::symlink_metadata(&path)?;
        if !path.is_absolute()
            || !found.is_dir()
            || (found.dev(), found.ino()) != (expected.dev(), expected.ino())
        {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        targets.push(std::ffi::CString::new(path.as_os_str().as_bytes())?);
    }
    // SAFETY: only raw Linux syscalls and errno in the forked child. All
    // strings are prepared before fork and live through each syscall.
    unsafe {
        command.pre_exec(move || {
            if libc::syscall(libc::SYS_unshare, libc::CLONE_NEWNS) < 0
                || libc::syscall(
                    libc::SYS_mount,
                    std::ptr::null::<libc::c_char>(),
                    c"/".as_ptr(),
                    std::ptr::null::<libc::c_char>(),
                    libc::MS_REC | libc::MS_PRIVATE,
                    std::ptr::null::<libc::c_char>(),
                ) < 0
            {
                return Err(io::Error::last_os_error());
            }
            for path in &targets {
                if libc::syscall(
                    libc::SYS_mount,
                    c"tmpfs".as_ptr(),
                    path.as_ptr(),
                    c"tmpfs".as_ptr(),
                    libc::MS_RDONLY | libc::MS_NODEV | libc::MS_NOSUID | libc::MS_NOEXEC,
                    c"mode=0000".as_ptr(),
                ) < 0
                {
                    return Err(io::Error::last_os_error());
                }
            }
            Ok(())
        });
    }
    Ok(())
}

/// Restrict this child before exec and before a language runtime can start
/// threads. The launching thread must live as long as its child.
pub fn bind_service_on_exec(command: &mut std::process::Command) {
    bind_child_on_exec(command, true);
}

/// Tie a protected login to its parent without changing the privilege
/// policy inherited by the system PAM stack and its account helpers.
pub fn bind_login_on_exec(command: &mut std::process::Command) {
    bind_child_on_exec(command, false);
}

fn bind_child_on_exec(command: &mut std::process::Command, service: bool) {
    use std::os::unix::process::CommandExt as _;
    let parent = std::process::id();
    // SAFETY: only raw syscalls with scalar arguments and errno after fork.
    unsafe {
        command.pre_exec(move || {
            if service {
                set_no_new_privs()?;
            }
            set_parent_death_kill()?;
            if libc::getppid() as u32 != parent {
                return Err(io::Error::from_raw_os_error(libc::ESRCH));
            }
            Ok(())
        });
    }
}

// Called only from the child pre-exec hook above: one raw syscall and errno.
#[cfg(target_os = "linux")]
fn set_no_new_privs() -> io::Result<()> {
    // SAFETY: prctl takes only scalar arguments here.
    if unsafe { libc::syscall(libc::SYS_prctl, libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn set_parent_death_kill() -> io::Result<()> {
    // SAFETY: prctl takes only scalar arguments here.
    let result = unsafe {
        libc::syscall(
            libc::SYS_prctl,
            libc::PR_SET_PDEATHSIG,
            libc::SIGKILL,
            0,
            0,
            0,
        )
    };
    if result < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(target_os = "freebsd")]
fn set_no_new_privs() -> io::Result<()> {
    procctl_self(libc::PROC_NO_NEW_PRIVS_CTL, libc::PROC_NO_NEW_PRIVS_ENABLE)
}

#[cfg(target_os = "freebsd")]
fn set_parent_death_kill() -> io::Result<()> {
    procctl_self(libc::PROC_PDEATHSIG_CTL, libc::SIGKILL)
}

#[cfg(target_os = "freebsd")]
fn procctl_self(request: libc::c_int, mut value: libc::c_int) -> io::Result<()> {
    // SAFETY: id zero names the caller; both requests read one live c_int.
    if unsafe { libc::procctl(libc::P_PID, 0, request, (&raw mut value).cast()) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// Retain exactly this owned descriptor above stdio across exec. The Command
/// owns it until dropped. All other descriptors above stdio become CLOEXEC in
/// the child only, including any unintentionally inheritable parent descriptor.
/// Register this last; a later hook must not create another inheritance path.
/// The caller owns the launch policy and must use a fresh descriptor per launch.
/// On Darwin use Command::spawn. Direct exec in the parent refuses. The
/// child inspects its own descriptor table after fork. A later open in a
/// parent thread cannot add to it. Other launch hooks keep their refusals.
pub fn inherit_one_fd_on_exec(
    command: &mut std::process::Command,
    descriptor: OwnedFd,
) -> io::Result<()> {
    #[cfg(target_os = "macos")]
    return darwin_launch::inherit(command, descriptor);
    #[cfg(not(target_os = "macos"))]
    inherit_launch_fds_on_exec(command, descriptor, None)
}

/// Preserve the launch channel and one optional descriptor selected by the supervisor.
/// The same ownership and hook-order rules as `inherit_one_fd_on_exec` apply.
pub fn inherit_launch_fds_on_exec(
    command: &mut std::process::Command,
    descriptor: OwnedFd,
    companion: Option<OwnedFd>,
) -> io::Result<()> {
    inherit_descriptors(command, descriptor, companion, None)
}

/// Two ordered panel sources accompany one authenticated shell launch.
#[cfg(all(
    target_os = "linux",
    target_arch = "x86_64",
    feature = "experimental-resident-transfer"
))]
pub fn inherit_panel_sources_on_exec(
    command: &mut std::process::Command,
    launch: OwnedFd,
    [first, second]: [OwnedFd; 2],
) -> io::Result<()> {
    inherit_descriptors(command, launch, Some(first), Some(second))
}

/// The network provider receives its authenticated role and a single
/// host route socket. Other callers keep the one-companion interface.
#[cfg(all(target_os = "linux", feature = "experimental-linux-direct"))]
pub fn inherit_network_provider_on_exec(
    command: &mut std::process::Command,
    launch: OwnedFd,
    role: OwnedFd,
    network: OwnedFd,
) -> io::Result<()> {
    inherit_descriptors(command, launch, Some(role), Some(network))
}

fn inherit_descriptors(
    command: &mut std::process::Command,
    descriptor: OwnedFd,
    companion: Option<OwnedFd>,
    second: Option<OwnedFd>,
) -> io::Result<()> {
    use std::os::unix::process::CommandExt as _;
    if std::iter::once(&descriptor)
        .chain(&companion)
        .chain(&second)
        .any(|fd| fd.as_raw_fd() < 3)
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "handoff overlaps stdio",
        ));
    }
    // SAFETY: capture keeps the fd alive in Command; the forked child performs
    // only async-signal-safe syscalls. No allocation, locks or logging occur.
    // No descriptor is moved over std's exec-error pipe: it keeps its own fd.
    unsafe {
        command.pre_exec(move || {
            mark_non_stdio_cloexec()?;
            for fd in std::iter::once(&descriptor)
                .chain(&companion)
                .chain(&second)
            {
                if libc::fcntl(fd.as_raw_fd(), libc::F_SETFD, 0) < 0 {
                    return Err(io::Error::last_os_error());
                }
            }
            Ok(())
        });
    }
    Ok(())
}

/// Called only from the child pre-exec hooks above.
#[cfg(any(target_os = "linux", target_os = "freebsd"))]
fn mark_non_stdio_cloexec() -> io::Result<()> {
    // SAFETY: close_range with CLOEXEC changes flags, not ownership or memory.
    #[cfg(target_os = "freebsd")]
    let result = unsafe { libc::close_range(3, u32::MAX, libc::CLOSE_RANGE_CLOEXEC as _) };
    // SAFETY: as above; the raw syscall needs no libc wrapper.
    #[cfg(target_os = "linux")]
    let result = unsafe {
        libc::syscall(
            libc::SYS_close_range,
            3_u32,
            u32::MAX,
            libc::CLOSE_RANGE_CLOEXEC,
        )
    };
    if result != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}
