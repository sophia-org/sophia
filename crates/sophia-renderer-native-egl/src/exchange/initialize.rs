//! One write-only initialization before lending. Never called on a returned,
//! producer-owned, pooled, previously exposed or routinely updated buffer.
use super::{Layout, Uncertain};
use rustix::mm::{Advice, MapFlags, ProtFlags, madvise, mmap, munmap};
use std::os::fd::BorrowedFd;

/// SAFETY: caller owns a fresh, dedicated linear object with the exact immutable
/// length in layout, no concurrent use, and no handle outside this process.
pub(crate) unsafe fn whole(
    fd: BorrowedFd<'_>,
    layout: Layout,
    sync: impl Fn(bool) -> std::io::Result<()>,
) -> Result<u64, Uncertain> {
    if !layout.fits(layout.bytes)
        || rustix::fs::seek(fd, rustix::fs::SeekFrom::End(0)).ok() != Some(layout.bytes)
    {
        return Err(Uncertain);
    }
    let len = usize::try_from(layout.bytes).map_err(|_| Uncertain)?;
    // SAFETY: dedicated object as above. No reference survives this call.
    let address = unsafe {
        mmap(
            std::ptr::null_mut(),
            len,
            ProtFlags::WRITE,
            MapFlags::SHARED,
            fd,
            0,
        )
    }
    .map_err(|_| Uncertain)?;
    // SAFETY: full range of the just-created mapping. A null success is never
    // passed to write_bytes, but still needs munmap.
    let result = if !address.is_null()
        && unsafe { madvise(address, len, Advice::LinuxDontFork) }.is_ok()
        && sync(false).is_ok()
    {
        // SAFETY: exclusive initial CPU write bracketed by exporter sync.
        unsafe { address.cast::<u8>().write_bytes(0, len) };
        sync(true).map_err(|_| Uncertain)
    } else {
        Err(Uncertain)
    };
    // SAFETY: pair this one mapping exactly once even on a sync error.
    unsafe { munmap(address, len) }.map_err(|_| Uncertain)?;
    result.map(|()| layout.bytes)
}

#[cfg(test)]
#[path = "../../tests/support/exchange_initialize.rs"]
mod tests;

pub(crate) fn entirely_visible(total: u64, visible: u64) -> bool {
    total > 0 && total == visible
}
