//! Process-local measurements for the trusted Darwin diagnostic.
use std::io;
use std::mem::MaybeUninit;

/// Current resident bytes and process-lifetime resident high water mark.
/// Shared pages can be counted by more than one process.
#[allow(deprecated)]
pub fn resident_bytes() -> io::Result<(u64, u64)> {
    let mut info = MaybeUninit::<libc::mach_task_basic_info>::uninit();
    let mut count = libc::MACH_TASK_BASIC_INFO_COUNT;
    // SAFETY: request our own task's basic information. The supplied count
    // is the size of the output in natural_t words, as required by XNU.
    let status = unsafe {
        libc::task_info(
            libc::mach_task_self_,
            libc::MACH_TASK_BASIC_INFO,
            info.as_mut_ptr().cast(),
            &mut count,
        )
    };
    if status != libc::KERN_SUCCESS || count != libc::MACH_TASK_BASIC_INFO_COUNT {
        return Err(io::Error::other(format!(
            "task_info failed ({status}, {count})"
        )));
    }
    // SAFETY: a successful complete reply initialized the packed fields.
    let info = unsafe { info.assume_init() };
    Ok((info.resident_size, info.resident_size_max))
}
