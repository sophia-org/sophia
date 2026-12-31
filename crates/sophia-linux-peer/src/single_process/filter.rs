//! Linux x86-64 LP64. Deny every syscall outside the private client profile.
use super::SingleProcess;
use linux_raw_sys::{landlock::*, ptrace::AUDIT_ARCH_X86_64};
use std::fs::File;
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};

pub(super) fn filesystem(
    program: &File,
    loader: &File,
    libraries: &[File],
    inputs: &[File],
) -> io::Result<OwnedFd> {
    // ABI 6 includes truncate, device ioctls and the two scopes. Require
    // all of them even on hosts that could enforce only a subset.
    let attr = landlock_ruleset_attr {
        handled_access_fs: u64::from(
            LANDLOCK_ACCESS_FS_EXECUTE
                | LANDLOCK_ACCESS_FS_WRITE_FILE
                | LANDLOCK_ACCESS_FS_READ_FILE
                | LANDLOCK_ACCESS_FS_READ_DIR
                | LANDLOCK_ACCESS_FS_REMOVE_DIR
                | LANDLOCK_ACCESS_FS_REMOVE_FILE
                | LANDLOCK_ACCESS_FS_MAKE_CHAR
                | LANDLOCK_ACCESS_FS_MAKE_DIR
                | LANDLOCK_ACCESS_FS_MAKE_REG
                | LANDLOCK_ACCESS_FS_MAKE_SOCK
                | LANDLOCK_ACCESS_FS_MAKE_FIFO
                | LANDLOCK_ACCESS_FS_MAKE_BLOCK
                | LANDLOCK_ACCESS_FS_MAKE_SYM
                | LANDLOCK_ACCESS_FS_REFER
                | LANDLOCK_ACCESS_FS_TRUNCATE
                | LANDLOCK_ACCESS_FS_IOCTL_DEV,
        ),
        handled_access_net: u64::from(
            LANDLOCK_ACCESS_NET_BIND_TCP | LANDLOCK_ACCESS_NET_CONNECT_TCP,
        ),
        scoped: u64::from(LANDLOCK_SCOPE_ABSTRACT_UNIX_SOCKET | LANDLOCK_SCOPE_SIGNAL),
    };
    // SAFETY: initialized UAPI record with its exact byte length.
    let fd = unsafe {
        libc::syscall(
            libc::SYS_landlock_create_ruleset,
            &attr,
            size_of_val(&attr),
            0,
        )
    };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: success returned a fresh, close-on-exec ruleset descriptor.
    let rules = unsafe { OwnedFd::from_raw_fd(fd as i32) };
    let add = |file: &File, rights: u32| -> io::Result<()> {
        if !file.metadata()?.is_file() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let path = landlock_path_beneath_attr {
            allowed_access: u64::from(rights),
            parent_fd: file.as_raw_fd(),
        };
        // SAFETY: both descriptors are live. The packed UAPI object is
        // borrowed for exactly one syscall of the matching rule type.
        if unsafe {
            libc::syscall(
                libc::SYS_landlock_add_rule,
                rules.as_raw_fd(),
                landlock_rule_type::LANDLOCK_RULE_PATH_BENEATH as u32,
                &path,
                0,
            )
        } != 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    };
    add(
        program,
        LANDLOCK_ACCESS_FS_READ_FILE | LANDLOCK_ACCESS_FS_EXECUTE,
    )?;
    add(
        loader,
        LANDLOCK_ACCESS_FS_READ_FILE | LANDLOCK_ACCESS_FS_EXECUTE,
    )?;
    for library in libraries {
        add(library, LANDLOCK_ACCESS_FS_READ_FILE)?;
    }
    for input in inputs {
        // A PulseAudio directory is for socket connection only.
        if !input.metadata()?.is_dir() {
            add(input, LANDLOCK_ACCESS_FS_READ_FILE)?;
        }
    }
    Ok(rules)
}

// Authorize opening a directory in the finished root. Its files do not
// inherit read permission from this rule.
pub(super) fn directory(rules: i32, path: &std::ffi::CStr) -> io::Result<()> {
    grant_directory(rules, path, LANDLOCK_ACCESS_FS_READ_DIR)
}

// The producer checks the access mode of its inherited descriptor before
// reopening it. Only this process's fdinfo files can be opened.
pub(super) fn descriptor_info(rules: i32) -> io::Result<()> {
    grant_directory(rules, c"/proc/self/fdinfo", LANDLOCK_ACCESS_FS_READ_FILE)
}

// The font scanner creates and removes a directory. It cannot create
// files, links or sockets, or write anything outside the private tmpfs.
pub(super) fn cache_directory(rules: i32) -> io::Result<()> {
    grant_directory(
        rules,
        c"/tmp",
        LANDLOCK_ACCESS_FS_READ_DIR | LANDLOCK_ACCESS_FS_MAKE_DIR | LANDLOCK_ACCESS_FS_REMOVE_DIR,
    )
}

fn grant_directory(rules: i32, path: &std::ffi::CStr, rights: u32) -> io::Result<()> {
    // SAFETY: fixed path in the private root. The fd is live for the rule
    // addition and closed before returning from the child hook.
    unsafe {
        let fd = libc::open(
            path.as_ptr(),
            libc::O_PATH | libc::O_DIRECTORY | libc::O_CLOEXEC,
        );
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        let path = landlock_path_beneath_attr {
            allowed_access: u64::from(rights),
            parent_fd: fd,
        };
        let rc = libc::syscall(
            libc::SYS_landlock_add_rule,
            rules,
            landlock_rule_type::LANDLOCK_RULE_PATH_BENEATH as u32,
            &path,
            0,
        );
        let result = if rc == 0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        };
        libc::close(fd);
        result
    }
}

fn instruction(code: u32, k: u32, jt: u8, jf: u8) -> libc::sock_filter {
    libc::sock_filter {
        code: code as u16,
        jt,
        jf,
        k,
    }
}

pub(super) fn syscalls(profile: &SingleProcess, fonts: bool) -> Vec<libc::sock_filter> {
    use libc::*;
    const LOAD: u32 = BPF_LD | BPF_W | BPF_ABS;
    const EQUAL: u32 = BPF_JMP | BPF_JEQ | BPF_K;
    const DENY: u32 = SECCOMP_RET_ERRNO | EPERM as u32;
    // Check the ABI first. The x32 numbers also miss the exact comparisons.
    let mut code = vec![
        instruction(LOAD, std::mem::offset_of!(seccomp_data, arch) as u32, 0, 0),
        instruction(EQUAL, AUDIT_ARCH_X86_64, 1, 0),
        instruction(BPF_RET | BPF_K, SECCOMP_RET_KILL_PROCESS, 0, 0),
        instruction(LOAD, std::mem::offset_of!(seccomp_data, nr) as u32, 0, 0),
    ];
    // The loader needs openat and execve. Landlock limits the inodes.
    // Inherited streams need only byte I/O. Roles with a named endpoint
    // can also connect to a local stream in their private root.
    for call in [
        SYS_execve,
        SYS_close,
        SYS_read,
        SYS_pread64,
        SYS_write,
        SYS_writev,
        SYS_fstat,
        SYS_lseek,
        SYS_mmap,
        SYS_mprotect,
        SYS_munmap,
        SYS_mremap,
        SYS_madvise,
        SYS_brk,
        SYS_arch_prctl,
        SYS_set_tid_address,
        SYS_set_robust_list,
        SYS_rseq,
        SYS_futex,
        SYS_getrandom,
        SYS_getpid,
        SYS_gettid,
        SYS_clock_gettime,
        SYS_clock_nanosleep,
        SYS_nanosleep,
        SYS_rt_sigaction,
        SYS_rt_sigprocmask,
        SYS_rt_sigreturn,
        SYS_sigaltstack,
        SYS_pipe2,
        SYS_poll,
        SYS_ppoll,
        SYS_recvfrom,
        SYS_sendto,
        SYS_shutdown,
        SYS_exit,
        SYS_exit_group,
    ] {
        code.push(instruction(EQUAL, call as u32, 0, 1));
        code.push(instruction(BPF_RET | BPF_K, SECCOMP_RET_ALLOW, 0, 0));
    }
    let args = std::mem::offset_of!(seccomp_data, args) as u32;
    let mut extra = Vec::new();
    let mut open_flags = O_CLOEXEC;
    let mut ioctls = vec![FIOCLEX as u32];
    if !matches!(profile, SingleProcess::WindowManager) {
        extra.extend([SYS_getpeername, SYS_newfstatat, SYS_statx]);
        ioctls.push(FIONBIO as u32);
        // The 9P client clears both timeouts before polling. The sound
        // client sets them for requests. Refuse every other socket option.
        code.extend([
            instruction(EQUAL, SYS_setsockopt as u32, 0, 7),
            instruction(LOAD, args + 8, 0, 0),
            instruction(EQUAL, SOL_SOCKET as u32, 0, 3),
            instruction(LOAD, args + 16, 0, 0),
            instruction(EQUAL, SO_RCVTIMEO as u32, 2, 0),
            instruction(EQUAL, SO_SNDTIMEO as u32, 1, 0),
            instruction(BPF_RET | BPF_K, DENY, 0, 0),
            instruction(BPF_RET | BPF_K, SECCOMP_RET_ALLOW, 0, 0),
        ]);
    }
    match profile {
        SingleProcess::WindowManager | SingleProcess::System => {}
        SingleProcess::Battery(_) => {
            extra.push(SYS_getdents64);
            open_flags |= O_DIRECTORY | O_NONBLOCK;
        }
        SingleProcess::LockProvider { .. } => {
            thread_calls(&mut code, args);
            lock_calls(&mut code, args);
            extra.extend([SYS_connect, SYS_sendmsg]);
            open_flags |= O_DIRECTORY | O_PATH | O_NOFOLLOW;
        }
        SingleProcess::Shell { .. } => {
            thread_calls(&mut code, args);
            shell_calls(&mut code, args);
            extra.extend([
                SYS_connect,
                SYS_readlink,
                SYS_readlinkat,
                SYS_fstatfs,
                SYS_getuid,
                SYS_geteuid,
                SYS_sched_yield,
                SYS_sched_getaffinity,
                SYS_restart_syscall,
                SYS_getcwd,
            ]);
            // The SDK reopens its inherited memfd. Landlock grants no
            // write permission to any file on the private filesystem.
            open_flags |= O_PATH | O_DIRECTORY | O_NOFOLLOW | O_RDWR;
            if fonts {
                extra.extend([SYS_getdents64, SYS_mkdir, SYS_rmdir, SYS_access]);
                open_flags |= O_NONBLOCK;
            }
        }
        SingleProcess::Network => {
            extra.push(SYS_getsockopt);
            ioctls.extend([SIOCGIWNAME as u32, SIOCETHTOOL as u32]);
        }
        SingleProcess::Volume(_)
        | SingleProcess::MetadataBroker(_)
        | SingleProcess::OutputAuthority(_) => {
            let mut kind = SOCK_STREAM | SOCK_CLOEXEC;
            if !matches!(profile, SingleProcess::Volume(_)) {
                // The 9P client connects nonblocking and checks SO_ERROR
                // if the connection completes asynchronously.
                kind |= SOCK_NONBLOCK;
                let output = matches!(profile, SingleProcess::OutputAuthority(_));
                let additional = u8::from(output);
                code.extend([
                    instruction(EQUAL, SYS_getsockopt as u32, 0, 6 + additional),
                    instruction(LOAD, args + 8, 0, 0),
                    instruction(EQUAL, SOL_SOCKET as u32, 0, 2 + additional),
                    instruction(LOAD, args + 16, 0, 0),
                ]);
                if output {
                    // The C output client checks the server's UID.
                    extra.push(SYS_geteuid);
                    code.push(instruction(EQUAL, SO_PEERCRED as u32, 2, 0));
                }
                code.extend([
                    instruction(EQUAL, SO_ERROR as u32, 1, 0),
                    instruction(BPF_RET | BPF_K, DENY, 0, 0),
                    instruction(BPF_RET | BPF_K, SECCOMP_RET_ALLOW, 0, 0),
                ]);
            }
            // Only local stream sockets, in an isolated network namespace
            // and a private root with just the selected endpoint grant.
            code.extend([
                instruction(EQUAL, SYS_socket as u32, 0, 8),
                instruction(LOAD, args, 0, 0),
                instruction(EQUAL, AF_UNIX as u32, 0, 5),
                instruction(LOAD, args + 8, 0, 0),
                instruction(EQUAL, kind as u32, 0, 3),
                instruction(LOAD, args + 16, 0, 0),
                instruction(EQUAL, 0, 0, 1),
                instruction(BPF_RET | BPF_K, SECCOMP_RET_ALLOW, 0, 0),
                instruction(BPF_RET | BPF_K, DENY, 0, 0),
            ]);
            extra.push(SYS_connect);
        }
    }
    for call in extra {
        code.push(instruction(EQUAL, call as u32, 0, 1));
        code.push(instruction(BPF_RET | BPF_K, SECCOMP_RET_ALLOW, 0, 0));
    }
    // Restrict open flags as well. O_PATH does not imply a Landlock read.
    code.extend([
        instruction(EQUAL, SYS_openat as u32, 0, 4),
        instruction(LOAD, args + 16, 0, 0),
        instruction(BPF_JMP | BPF_JSET | BPF_K, !(open_flags as u32), 0, 1),
        instruction(BPF_RET | BPF_K, DENY, 0, 0),
        instruction(BPF_RET | BPF_K, SECCOMP_RET_ALLOW, 0, 0),
        instruction(EQUAL, SYS_ioctl as u32, 0, (2 + 2 * ioctls.len()) as u8),
        instruction(LOAD, args + 8, 0, 0),
    ]);
    for op in ioctls {
        code.push(instruction(EQUAL, op, 0, 1));
        code.push(instruction(BPF_RET | BPF_K, SECCOMP_RET_ALLOW, 0, 0));
    }
    code.extend([
        instruction(BPF_RET | BPF_K, DENY, 0, 0),
        instruction(EQUAL, SYS_fcntl as u32, 1, 0),
        instruction(BPF_RET | BPF_K, DENY, 0, 0),
        instruction(LOAD, args + 8, 0, 0),
    ]);
    let mut fcntls = vec![F_GETFD, F_SETFD, F_GETFL, F_SETFL, F_DUPFD_CLOEXEC];
    if matches!(profile, SingleProcess::LockProvider { .. }) {
        fcntls.extend([F_ADD_SEALS, F_GET_SEALS]);
    }
    if matches!(profile, SingleProcess::Shell { .. }) {
        fcntls.push(F_GET_SEALS);
    }
    for op in fcntls {
        code.push(instruction(EQUAL, op as u32, 0, 1));
        code.push(instruction(BPF_RET | BPF_K, SECCOMP_RET_ALLOW, 0, 0));
    }
    code.push(instruction(BPF_RET | BPF_K, DENY, 0, 0));
    code
}

/// A local stream for 9P, plus a distinct sequenced packet socket for
/// descriptor offers. The provider cannot bind, listen or receive rights.
fn lock_calls(code: &mut Vec<libc::sock_filter>, args: u32) {
    use libc::*;
    const LOAD: u32 = BPF_LD | BPF_W | BPF_ABS;
    const EQUAL: u32 = BPF_JMP | BPF_JEQ | BPF_K;
    const DENY: u32 = SECCOMP_RET_ERRNO | EPERM as u32;
    code.extend([
        // The CPU worker signals readiness and cancellation with initially
        // empty, nonblocking counters that cannot survive another exec.
        instruction(EQUAL, SYS_eventfd2 as u32, 0, 6),
        instruction(LOAD, args, 0, 0),
        instruction(EQUAL, 0, 0, 2),
        instruction(LOAD, args + 8, 0, 0),
        instruction(EQUAL, (EFD_CLOEXEC | EFD_NONBLOCK) as u32, 1, 0),
        instruction(BPF_RET | BPF_K, DENY, 0, 0),
        instruction(BPF_RET | BPF_K, SECCOMP_RET_ALLOW, 0, 0),
        instruction(EQUAL, SYS_socket as u32, 0, 9),
        instruction(LOAD, args, 0, 0),
        instruction(EQUAL, AF_UNIX as u32, 0, 5),
        instruction(LOAD, args + 8, 0, 0),
        instruction(EQUAL, (SOCK_STREAM | SOCK_CLOEXEC) as u32, 1, 0),
        instruction(
            EQUAL,
            (SOCK_SEQPACKET | SOCK_CLOEXEC | SOCK_NONBLOCK) as u32,
            0,
            2,
        ),
        instruction(LOAD, args + 16, 0, 0),
        instruction(EQUAL, 0, 1, 0),
        instruction(BPF_RET | BPF_K, DENY, 0, 0),
        instruction(BPF_RET | BPF_K, SECCOMP_RET_ALLOW, 0, 0),
        instruction(EQUAL, SYS_getsockopt as u32, 0, 6),
        instruction(LOAD, args + 8, 0, 0),
        instruction(EQUAL, SOL_SOCKET as u32, 0, 2),
        instruction(LOAD, args + 16, 0, 0),
        instruction(EQUAL, SO_TYPE as u32, 1, 0),
        instruction(BPF_RET | BPF_K, DENY, 0, 0),
        instruction(BPF_RET | BPF_K, SECCOMP_RET_ALLOW, 0, 0),
    ]);
    // Only the SDK's sealable private memory and mode-zero allocation.
    for (call, value) in [
        (SYS_memfd_create, MFD_CLOEXEC | MFD_ALLOW_SEALING),
        (SYS_fallocate, 0),
    ] {
        code.extend([
            instruction(EQUAL, call as u32, 0, 4),
            instruction(LOAD, args + 8, 0, 0),
            instruction(EQUAL, value, 1, 0),
            instruction(BPF_RET | BPF_K, DENY, 0, 0),
            instruction(BPF_RET | BPF_K, SECCOMP_RET_ALLOW, 0, 0),
        ]);
    }
}

/// Linux pthreads share the process, the file table and the signal handlers.
/// A pointer to clone3 arguments cannot be checked by the filter. Make libc
/// use clone instead and require its complete thread flags on x86-64.
fn thread_calls(code: &mut Vec<libc::sock_filter>, args: u32) {
    use libc::*;
    const LOAD: u32 = BPF_LD | BPF_W | BPF_ABS;
    const EQUAL: u32 = BPF_JMP | BPF_JEQ | BPF_K;
    const DENY: u32 = SECCOMP_RET_ERRNO | EPERM as u32;
    const THREAD: i32 = CLONE_VM
        | CLONE_FS
        | CLONE_FILES
        | CLONE_SIGHAND
        | CLONE_THREAD
        | CLONE_SYSVSEM
        | CLONE_SETTLS
        | CLONE_PARENT_SETTID
        | CLONE_CHILD_CLEARTID;
    code.extend([
        instruction(EQUAL, SYS_clone3 as u32, 0, 1),
        instruction(BPF_RET | BPF_K, SECCOMP_RET_ERRNO | ENOSYS as u32, 0, 0),
        instruction(EQUAL, SYS_clone as u32, 0, 6),
        instruction(LOAD, args + 4, 0, 0),
        instruction(EQUAL, 0, 0, 2),
        instruction(LOAD, args, 0, 0),
        instruction(EQUAL, THREAD as u32, 1, 0),
        instruction(BPF_RET | BPF_K, DENY, 0, 0),
        instruction(BPF_RET | BPF_K, SECCOMP_RET_ALLOW, 0, 0),
    ]);
}

fn shell_calls(code: &mut Vec<libc::sock_filter>, args: u32) {
    use libc::*;
    const LOAD: u32 = BPF_LD | BPF_W | BPF_ABS;
    const EQUAL: u32 = BPF_JMP | BPF_JEQ | BPF_K;
    const DENY: u32 = SECCOMP_RET_ERRNO | EPERM as u32;
    code.extend([
        // A producer may use a local pair to wake its rendering and
        // shutdown threads. Apply the same stream-only argument checks.
        instruction(EQUAL, SYS_socketpair as u32, 1, 0),
        instruction(EQUAL, SYS_socket as u32, 0, 9),
        instruction(LOAD, args, 0, 0),
        instruction(EQUAL, AF_UNIX as u32, 0, 5),
        instruction(LOAD, args + 8, 0, 0),
        instruction(EQUAL, (SOCK_STREAM | SOCK_CLOEXEC) as u32, 1, 0),
        instruction(
            EQUAL,
            (SOCK_STREAM | SOCK_CLOEXEC | SOCK_NONBLOCK) as u32,
            0,
            2,
        ),
        instruction(LOAD, args + 16, 0, 0),
        instruction(EQUAL, 0, 1, 0),
        instruction(BPF_RET | BPF_K, DENY, 0, 0),
        instruction(BPF_RET | BPF_K, SECCOMP_RET_ALLOW, 0, 0),
        instruction(EQUAL, SYS_getsockopt as u32, 0, 9),
        instruction(LOAD, args + 8, 0, 0),
        instruction(EQUAL, SOL_SOCKET as u32, 0, 5),
        instruction(LOAD, args + 16, 0, 0),
        instruction(EQUAL, SO_TYPE as u32, 4, 0),
        instruction(EQUAL, SO_ERROR as u32, 3, 0),
        instruction(EQUAL, SO_PEERCRED as u32, 2, 0),
        instruction(EQUAL, SO_PEERPIDFD as u32, 1, 0),
        instruction(BPF_RET | BPF_K, DENY, 0, 0),
        instruction(BPF_RET | BPF_K, SECCOMP_RET_ALLOW, 0, 0),
    ]);
}
