//! The pixel rings of one connection: their numbers, and the memory that its
//! windows gave back. Any of its windows may use that memory again, one at a
//! time. It is never credited here, and ends with the grant.
use sophia_protocol::pixel_ring::RingRef;

use super::pixels::RingWork;

/// Claimed ones included.
const MAX_RETURNED: usize = 32;

#[derive(Clone, Copy)]
pub(super) struct Returned {
    /// The ring that the memory was, and the window that it came from.
    pub work: RingWork,
    /// The last one offered in each slot. They go on in the next ring.
    pub generations: [u64; 4],
    /// From an accepted request until its ring is ready or refused.
    pub claimed: bool,
}

pub(super) struct Rings {
    next: u32,
    returned: Vec<Returned>,
}

impl Default for Rings {
    fn default() -> Self {
        Self {
            next: 1,
            returned: Vec::new(),
        }
    }
}

impl Rings {
    /// Never given twice in a connection. None once they are used up.
    pub fn number(&mut self) -> Option<u64> {
        let after = self.next.checked_add(1)?;
        Some(u64::from(std::mem::replace(&mut self.next, after)))
    }

    pub fn returned(&mut self, ring: RingRef) -> Option<&mut Returned> {
        self.returned
            .iter_mut()
            .find(|memory| memory.work.ring == ring)
    }

    /// False if there is no place: the memory is revoked.
    pub fn keep(&mut self, work: RingWork, generations: [u64; 4]) -> bool {
        let room = self.returned.len() < MAX_RETURNED;
        if room {
            self.returned.push(Returned {
                work,
                generations,
                claimed: false,
            });
        }
        room
    }

    /// From now on nothing names the memory by this ring.
    pub fn forget(&mut self, ring: RingRef) {
        self.returned.retain(|memory| memory.work.ring != ring);
    }

    pub fn revoke(&mut self) -> impl Iterator<Item = RingWork> {
        std::mem::take(&mut self.returned)
            .into_iter()
            .map(|memory| memory.work)
    }
}
