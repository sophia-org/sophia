//! Signal a supervised process while retaining the wait handle.
use super::*;

impl ProcessSupervisor {
    /// Signal once without sleeping or transferring the child out of custody.
    pub fn request_termination(&mut self) -> Result<(), ProcessSupervisorError> {
        // Terminating a namespace monitor first makes its child an orphan
        // even if the pidfd then reports exit.
        // Keep the monitor alive to collect its child. Without an inner pidfd
        // request_end uses the existing direct child or process group path.
        let inner_first = matches!(
            self.process,
            SupervisedProcessKind::NamespaceClient
                | SupervisedProcessKind::MetadataBroker
                | SupervisedProcessKind::ServiceProvider
                | SupervisedProcessKind::LockProvider
        );
        self.request_end(inner_first)
    }

    /// After revoking a confined role, stop its pinned inner process and
    /// leave the wrapper available to reap it. The ordinary deadline still
    /// applies to a wrapper which fails to exit.
    #[cfg(all(
        feature = "native-pixel-pull",
        target_os = "linux",
        target_arch = "x86_64"
    ))]
    pub fn request_confined_termination(&mut self) -> Result<(), ProcessSupervisorError> {
        self.request_end(true)
    }

    /// Logout only. Give the pinned program the existing termination interval
    /// to finish normally. Keep the wrapper and its wait status in custody.
    #[cfg(all(
        feature = "native-pixel-pull",
        target_os = "linux",
        target_arch = "x86_64"
    ))]
    pub fn request_confined_shutdown(&mut self) -> Result<(), ProcessSupervisorError> {
        if self.termination_deadline.is_some() {
            return Ok(());
        }
        let Some(managed) = self.child.as_ref() else {
            return Ok(());
        };
        let Some(inside) = &managed.inside else {
            return self.request_termination();
        };
        managed.custody_active.store(false, Ordering::Release);
        if let Err(error) = inside.request_shutdown() {
            self.request_confined_termination()?;
            return Err(ProcessSupervisorError::WaitFailed {
                process: self.process,
                message: error.to_string(),
            });
        }
        self.termination_deadline = Some(Instant::now() + TERMINATION_LIMIT);
        self.awaiting_inner_exit = true;
        Ok(())
    }

    fn request_end(&mut self, inner_first: bool) -> Result<(), ProcessSupervisorError> {
        if self.termination_deadline.is_some() || self.child.is_none() {
            return Ok(());
        }
        self.termination_deadline = Some(Instant::now() + TERMINATION_LIMIT);
        let managed = self.child.as_mut().expect("checked child");
        managed.custody_active.store(false, Ordering::Release);
        if managed
            .child
            .try_wait()
            .map_err(|error| ProcessSupervisorError::WaitFailed {
                process: self.process,
                message: error.to_string(),
            })?
            .is_some()
        {
            return Ok(());
        }
        if inner_first && let Some(inside) = &managed.inside {
            return inside
                .end()
                .map(|_| ())
                .map_err(|error| ProcessSupervisorError::WaitFailed {
                    process: self.process,
                    message: error.to_string(),
                });
        }
        // A pull producer is its own peer. Faults end it immediately.
        // Logout gives it the same TERM interval as a wrapped producer.
        #[cfg(all(
            target_os = "linux",
            target_arch = "x86_64",
            feature = "experimental-linux-shell"
        ))]
        if self.process == SupervisedProcessKind::Shell
            && let ProcessHandle::LinuxDirect(_, pidfd) = &managed.child
        {
            use rustix::process::{Signal, pidfd_send_signal};
            let signal = if inner_first {
                Signal::KILL
            } else {
                Signal::TERM
            };
            return match pidfd_send_signal(pidfd, signal) {
                Ok(()) | Err(rustix::io::Errno::SRCH) => Ok(()),
                Err(error) => Err(ProcessSupervisorError::WaitFailed {
                    process: self.process,
                    message: error.to_string(),
                }),
            };
        }
        if self.spec.process_group {
            let pid =
                rustix::process::Pid::from_raw(managed.child.id() as i32).ok_or_else(|| {
                    ProcessSupervisorError::WaitFailed {
                        process: self.process,
                        message: "supervised process PID is invalid".into(),
                    }
                })?;
            let _ = rustix::process::kill_process_group(pid, rustix::process::Signal::TERM);
        } else {
            managed
                .child
                .kill()
                .map_err(|error| ProcessSupervisorError::WaitFailed {
                    process: self.process,
                    message: error.to_string(),
                })?;
        }
        Ok(())
    }
}
