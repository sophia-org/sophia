//! Supervised children's exit descriptors in the owner's two polling waits.
//!
//! A wait that polls anyway also polls each steady child's exit descriptor
//! and hands the result to its supervisor, which lets one quiet result stand
//! in for one reap visit. This is process lifetime only: launch custody
//! keeps its own fresh check before every guarded action.
use rustix::event::PollFd;
use sophia_runtime::ProcessSupervisor;

pub(super) struct ExitWaits<'a> {
    start: usize,
    waits: smallvec::SmallVec<[(&'a ProcessSupervisor, sophia_runtime::ExitWait<'a>); 8]>,
}

/// Append one descriptor for each supervisor that offers one.
pub(super) fn subscribe<'a>(
    supervisors: impl Iterator<Item = &'a ProcessSupervisor>,
    fds: &mut smallvec::SmallVec<[PollFd<'a>; 64]>,
) -> ExitWaits<'a> {
    let start = fds.len();
    let waits = supervisors
        .filter_map(|supervisor| Some((supervisor, supervisor.exit_wait()?)))
        .inspect(|(_, wait)| fds.push(wait.fd.clone()))
        .collect();
    ExitWaits { start, waits }
}

impl ExitWaits<'_> {
    /// Call only with the descriptors of a poll that completed.
    pub(super) fn observe(self, fds: &[PollFd<'_>]) {
        let polled = fds.get(self.start..).unwrap_or_default();
        for ((supervisor, wait), fd) in self.waits.iter().zip(polled) {
            supervisor.observe_exit_wait(wait, fd);
        }
    }
}

mod tests;
