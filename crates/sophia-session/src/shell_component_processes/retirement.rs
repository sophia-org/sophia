//! The supervisor wait and the final cgroup departure can arrive on
//! different visits. Neither event returns exposed source credit.
use super::{ComponentConnectionError, ComponentConnectionKey, ComponentProcessEvent, ProcessSlot};
use sophia_linux_peer::launch_limit::LaunchLimit;
use std::io;
use std::time::{Duration, Instant};

pub(super) struct Drain {
    key: ComponentConnectionKey,
    closed: Result<(), ComponentConnectionError>,
    limit: LaunchLimit,
    deadline: Instant,
}

impl Drain {
    pub(super) fn new(
        key: ComponentConnectionKey,
        closed: Result<(), ComponentConnectionError>,
        limit: LaunchLimit,
    ) -> Self {
        Self {
            key,
            closed,
            limit,
            deadline: Instant::now() + Duration::from_secs(2),
        }
    }
}

fn check(
    deadline: Instant,
    now: Instant,
    retire: impl FnOnce() -> io::Result<()>,
) -> Option<io::Result<()>> {
    if now >= deadline {
        return Some(Err(io::ErrorKind::TimedOut.into()));
    }
    match retire() {
        Err(e) if e.kind() == io::ErrorKind::WouldBlock => None,
        result => Some(result),
    }
}

impl ProcessSlot {
    pub(super) fn poll_drain(&mut self) -> Option<ComponentProcessEvent> {
        let pending = self.drain.as_mut()?;
        let result = check(pending.deadline, Instant::now(), || pending.limit.retire())?;
        let done = self.drain.take().expect("polled component drain");
        Some(match result {
            Ok(()) => ComponentProcessEvent::ProcessRetired(done.key, done.closed),
            Err(error) => ComponentProcessEvent::Failed(
                done.key,
                format!(
                    "shell launch capacity withheld after reap: {error}, endpoint={:?}",
                    done.closed
                ),
            ),
        })
    }
}

#[cfg(test)]
#[path = "../../tests/support/shell_limit_drain.rs"]
mod tests;
