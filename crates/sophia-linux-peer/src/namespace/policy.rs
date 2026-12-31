//! No new user namespaces or privilege reacquisition by a protected tree.
use super::check;
use libc::*;
use std::io;

pub(super) fn filter() -> Vec<sock_filter> {
    #[cfg(target_arch = "x86_64")]
    const ARCH: u32 = 0xc000_003e;
    #[cfg(target_arch = "aarch64")]
    const ARCH: u32 = 0xc000_00b7;
    let load = BPF_LD | BPF_W | BPF_ABS;
    let eq = BPF_JMP | BPF_JEQ | BPF_K;
    let ret = BPF_RET | BPF_K;
    let deny = SECCOMP_RET_ERRNO | EPERM as u32;
    let op = |code: u32, k, jt, jf| sock_filter {
        code: code as u16,
        k,
        jt,
        jf,
    };
    vec![
        op(load, std::mem::offset_of!(seccomp_data, arch) as u32, 0, 0),
        op(eq, ARCH, 1, 0),
        op(ret, SECCOMP_RET_KILL_PROCESS, 0, 0),
        op(load, std::mem::offset_of!(seccomp_data, nr) as u32, 0, 0),
        op(BPF_JMP | BPF_JSET | BPF_K, 0x4000_0000, 0, 1),
        op(ret, deny, 0, 0),
        op(eq, SYS_unshare as u32, 0, 1),
        op(ret, deny, 0, 0),
        op(eq, SYS_setns as u32, 0, 1),
        op(ret, deny, 0, 0),
        // The kernel cannot inspect clone3's pointer in classic BPF.
        // libc retries with clone, whose flags are scalar.
        op(eq, SYS_clone3 as u32, 0, 1),
        op(ret, SECCOMP_RET_ERRNO | ENOSYS as u32, 0, 0),
        op(eq, SYS_clone as u32, 0, 3),
        op(load, std::mem::offset_of!(seccomp_data, args) as u32, 0, 0),
        op(BPF_JMP | BPF_JSET | BPF_K, CLONE_NEWUSER as u32, 0, 1),
        op(ret, deny, 0, 0),
        op(ret, SECCOMP_RET_ALLOW, 0, 0),
    ]
}

pub(super) fn restrict(filter: &[sock_filter]) -> io::Result<()> {
    // SAFETY: fixed Linux v3 capability ABI and a prebuilt filter. The
    // kernel copies the filter synchronously. No pointers outlive this call.
    unsafe {
        let header = [0x2008_0522_u32, 0];
        let empty = [0u32; 6];
        // Disable root's implicit capability set, even for a UID 0 signer.
        check(prctl(PR_SET_SECUREBITS, 3, 0, 0, 0))?;
        check(syscall(SYS_capset, header.as_ptr(), empty.as_ptr()) as i32)?;
        let spec = sock_fprog {
            len: filter.len() as u16,
            filter: filter.as_ptr().cast_mut(),
        };
        check(prctl(PR_SET_SECCOMP, SECCOMP_MODE_FILTER, &spec, 0, 0))
    }
}

/// Only the test driver's own init needs to mount after exec. One that already
/// is UID 0 also needs SETFCAP to map it again. Do not let UID 0 recover other
/// capabilities across the helper exec.
pub(super) fn mount_capability(root: bool) -> io::Result<()> {
    const SYS_ADMIN: u32 = 21;
    const SETFCAP: u32 = 31;
    let bits = 1u32 << SYS_ADMIN | u32::from(root) << SETFCAP;
    let header = [0x2008_0522_u32, 0];
    let sets = [bits, bits, bits, 0u32, 0, 0];
    // SAFETY: fixed Linux capability v3 header and two 32-bit sets.
    unsafe {
        check(prctl(PR_SET_SECUREBITS, 3, 0, 0, 0))?;
        check(syscall(SYS_capset, header.as_ptr(), sets.as_ptr()) as i32)?;
        check(prctl(PR_CAP_AMBIENT, PR_CAP_AMBIENT_RAISE, SYS_ADMIN, 0, 0))?;
        if root {
            check(prctl(PR_CAP_AMBIENT, PR_CAP_AMBIENT_RAISE, SETFCAP, 0, 0))?;
        }
        Ok(())
    }
}
