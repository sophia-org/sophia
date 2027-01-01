//! The supervisor wait and the final cgroup departure can arrive on
//! different visits. Neither event returns exposed source credit.
use super::{ComponentConnectionError, ComponentConnectionKey, ComponentProcessEvent, ProcessSlot};
use sophia_linux_peer::launch_limit::LaunchLimit;
use std::io;
use std::time::{Duration, Instant};

/// Keep both revoked sockets silent until wait. A live client treats an
/// ESTALE reply or EOF on either connection as a service failure.
pub(super) struct Shutdown {
    _shell: sophia_runtime::WithdrawnShellWire,
    _reader: Option<Box<sophia_runtime::service_files::ServiceFileTransport>>,
}

impl super::ShellComponentProcesses {
    pub(crate) fn request_logout(&mut self, key: ComponentConnectionKey) -> Result<(), String> {
        let slot = self.slots.get_mut(key.slot).ok_or("unknown component")?;
        if slot.key != Some(key) {
            return Err("stale component process".into());
        }
        if slot.limit.is_some()
            && let Some(process) = &mut slot.process
            && let Ok(Some(wire)) = self
                .connections
                .with_connection(key, |t| t.withdraw_for_shutdown())
        {
            let reader = slot
                .authentication
                .as_mut()
                .and_then(|a| a.withdraw_reader());
            slot.shutdown = Some(Shutdown {
                _shell: wire,
                _reader: reader.map(Box::new),
            });
            let signal = process
                .request_confined_shutdown()
                .map_err(|e| e.to_string());
            // Always retire the grant, including on a signal error. The
            // supervisor keeps its first deadline across repeated stops.
            return self.request_stop(key).and(signal);
        }
        self.request_stop(key)
    }
}

pub(super) struct Drain {
    key: ComponentConnectionKey,
    closed: Result<(), ComponentConnectionError>,
    limit: LaunchLimit,
    successful_exit: bool,
    deadline: Instant,
}

impl Drain {
    pub(super) fn new(
        key: ComponentConnectionKey,
        closed: Result<(), ComponentConnectionError>,
        limit: LaunchLimit,
        status: Option<std::process::ExitStatus>,
    ) -> Self {
        Self {
            key,
            closed,
            limit,
            successful_exit: status.is_some_and(|s| s.success()),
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
        let result = check(pending.deadline, Instant::now(), || {
            if pending.successful_exit && pending.closed.is_ok() {
                let hits = pending.limit.retire_successful_shell()?;
                if hits > 0 {
                    crate::session_println!(
                        "sophia_shell_component schema=1 status=memory_limit_hits slot={} connection_epoch={} memory_max_events={hits}",
                        pending.key.slot,
                        pending.key.grant.connection_epoch
                    );
                }
                Ok(())
            } else {
                pending.limit.retire()
            }
        })?;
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

#[path = "../../tests/support/shell_limit_drain.rs"]
mod tests;
