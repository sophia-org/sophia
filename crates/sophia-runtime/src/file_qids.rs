//! File identities shared by every connection of a record file role.
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

use sophia_9p::Errno;

/// Share this allocator across reconnects. Neither fid reuse nor a fresh
/// connection epoch can cause a published Qid to name different bytes.
#[derive(Clone)]
pub struct FileQids(Arc<AtomicU64>);

impl Default for FileQids {
    fn default() -> Self {
        Self(Arc::new(AtomicU64::new(1)))
    }
}

impl FileQids {
    pub(crate) fn allocate(&self, count: u64) -> Result<u64, Errno> {
        self.0
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |next| {
                next.checked_add(count)
            })
            .map_err(|_| Errno::ENOSPC)
    }
}
