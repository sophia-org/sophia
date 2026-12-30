//! Linux x86-64 LP64. Deny every syscall outside the private client profile.
use linux_raw_sys::{landlock::*, ptrace::AUDIT_ARCH_X86_64};
use std::fs::File;
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};

pub(super) fn filesystem(program: &File, loader: &File, libraries: &[File]) -> io::Result<OwnedFd> {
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
    Ok(rules)
}

fn instruction(code: u32, k: u32, jt: u8, jf: u8) -> libc::sock_filter {
    libc::sock_filter {
        code: code as u16,
        jt,
        jf,
        k,
    }
}

pub(super) fn syscalls() -> Vec<libc::sock_filter> {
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
    // No socket creation, descriptor passing, fork, threads or signalling
    // another process. The inherited streams need only ordinary byte I/O.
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
    // Restrict open flags as well. O_PATH does not imply a Landlock read.
    // Arguments on this ABI have their low word first.
    let args = std::mem::offset_of!(seccomp_data, args) as u32;
    code.extend([
        instruction(EQUAL, SYS_openat as u32, 0, 4),
        instruction(LOAD, args + 16, 0, 0),
        instruction(BPF_JMP | BPF_JSET | BPF_K, !(O_CLOEXEC as u32), 0, 1),
        instruction(BPF_RET | BPF_K, DENY, 0, 0),
        instruction(BPF_RET | BPF_K, SECCOMP_RET_ALLOW, 0, 0),
        // Some clients set FD_CLOEXEC with ioctl rather than fcntl.
        instruction(EQUAL, SYS_ioctl as u32, 0, 4),
        instruction(LOAD, args + 8, 0, 0),
        instruction(EQUAL, FIOCLEX as u32, 0, 1),
        instruction(BPF_RET | BPF_K, SECCOMP_RET_ALLOW, 0, 0),
        instruction(BPF_RET | BPF_K, DENY, 0, 0),
        instruction(EQUAL, SYS_fcntl as u32, 1, 0),
        instruction(BPF_RET | BPF_K, DENY, 0, 0),
        instruction(LOAD, args + 8, 0, 0),
    ]);
    for op in [F_GETFD, F_SETFD, F_GETFL, F_SETFL, F_DUPFD_CLOEXEC] {
        code.push(instruction(EQUAL, op as u32, 0, 1));
        code.push(instruction(BPF_RET | BPF_K, SECCOMP_RET_ALLOW, 0, 0));
    }
    code.push(instruction(BPF_RET | BPF_K, DENY, 0, 0));
    code
}
