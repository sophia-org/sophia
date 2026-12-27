//! Preserve one launch channel through Command's fork and exec.
//!
//! A parent-side list can miss descriptors opened before fork. The soft
//! descriptor limit can also be below an already open descriptor. Size
//! scratch space in the parent, then inspect the child's own table after
//! fork. Refuse a possibly truncated list. Keep std's exec-error pipe open
//! until exec itself so spawn still reports errors.
//!
//! Darwin sources: XNU libsyscall/wrappers/libproc/libproc.c (proc_pidinfo)
//! and bsd/kern/proc_info.c (proc_pidfdlist and proc_fdlist_internal).
use std::{
    io,
    mem::{MaybeUninit, size_of},
    os::{
        fd::{AsRawFd, OwnedFd},
        unix::process::CommandExt,
    },
    process::Command,
};

const ROW: usize = size_of::<libc::proc_fdinfo>();

pub(super) fn inherit(command: &mut Command, descriptor: OwnedFd) -> io::Result<()> {
    if descriptor.as_raw_fd() < 3 {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    // SAFETY: a null buffer asks for the size in bytes, with spare rows.
    let bytes = unsafe {
        libc::proc_pidinfo(
            libc::getpid(),
            libc::PROC_PIDLISTFDS,
            0,
            std::ptr::null_mut(),
            0,
        )
    };
    if bytes <= 0 || !(bytes as usize).is_multiple_of(ROW) {
        return Err(io::Error::from_raw_os_error(libc::EIO));
    }
    let count = bytes as usize / ROW;
    let mut list = Vec::new();
    list.try_reserve_exact(count)
        .map_err(|_| io::ErrorKind::OutOfMemory)?;
    list.resize_with(count, MaybeUninit::uninit);
    let parent = std::process::id();
    // SAFETY: descriptor and scratch live with the command. In Darwin's
    // libsystem_kernel proc_pidinfo wraps one __proc_info syscall, returning
    // zero on failure. Prepare the storage and call the wrapper before fork.
    // The child uses only that syscall wrapper, getpid, fcntl and errno.
    unsafe {
        command.pre_exec(move || {
            // CommandExt::exec in the original process would share the
            // parent's descriptor table with its other threads.
            if libc::getpid() as u32 == parent {
                return Err(io::Error::from_raw_os_error(libc::ENOSYS));
            }
            mark(&mut list, descriptor.as_raw_fd())
        });
    }
    Ok(())
}

fn mark(list: &mut [MaybeUninit<libc::proc_fdinfo>], keep: i32) -> io::Result<()> {
    let capacity = std::mem::size_of_val(list);
    // SAFETY: the parent obtained this byte count as a positive c_int.
    // The mutable buffer stays live throughout the synchronous call.
    let bytes = unsafe {
        libc::proc_pidinfo(
            libc::getpid(),
            libc::PROC_PIDLISTFDS,
            0,
            list.as_mut_ptr().cast(),
            capacity as i32,
        )
    };
    if bytes <= 0 || bytes as usize >= capacity || !(bytes as usize).is_multiple_of(ROW) {
        return Err(io::Error::from_raw_os_error(libc::EIO));
    }
    let mut found = false;
    for entry in list.iter().take(bytes as usize / ROW) {
        // SAFETY: the kernel returned a whole row for this descriptor.
        let fd = unsafe { entry.assume_init_ref() }.proc_fd;
        if fd < 3 {
            continue;
        }
        // SAFETY: only query and update descriptor flags in the fork child.
        let flags = unsafe { libc::fcntl(fd, libc::F_GETFD) };
        if flags < 0 {
            return Err(io::Error::last_os_error());
        }
        let wanted = if fd == keep {
            found = true;
            flags & !libc::FD_CLOEXEC
        } else {
            flags | libc::FD_CLOEXEC
        };
        // SAFETY: same live descriptor, no ownership changes.
        if flags != wanted && unsafe { libc::fcntl(fd, libc::F_SETFD, wanted) } < 0 {
            return Err(io::Error::last_os_error());
        }
    }
    if !found {
        return Err(io::Error::from_raw_os_error(libc::EBADF));
    }
    Ok(())
}

#[path = "../tests/support/darwin_launch.rs"]
mod tests;
