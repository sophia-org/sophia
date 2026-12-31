//! The program inside a protection domain, held from its launch to its end.
use super::ProtectionDomainLaunchError;
#[cfg(target_os = "linux")]
use super::protection::parse_single_child_pid;
use super::protection::wait_for_namespace_peer;
use std::process::{Child, ExitStatus};
use std::time::{Duration, Instant};

const ABANDON_LIMIT: Duration = Duration::from_secs(2);

/// The program inside a protection domain. Session's child is the launcher, so
/// its end alone does not say that the program has ended.
#[derive(Debug)]
pub(super) struct InsideProcess(std::os::fd::OwnedFd);

impl InsideProcess {
    /// Taken before the launch is reported, so every stop has it. None if the
    /// program has ended already.
    #[cfg(target_os = "linux")]
    pub(super) fn hold(
        launcher: &mut Child,
        pid: u32,
    ) -> Result<Option<Self>, ProtectionDomainLaunchError> {
        use std::os::unix::process::ExitStatusExt as _;
        let failed = |error: std::io::Error| ProtectionDomainLaunchError::Spawn(error.to_string());
        let handle = match sophia_linux_peer::child_exit_handle(pid) {
            Ok(handle) => handle,
            Err(error) if error.raw_os_error() == Some(rustix::io::Errno::SRCH.raw_os_error()) => {
                return Ok(None);
            }
            Err(error) => return Err(failed(error)),
        };
        // Still the launcher's child after the handle was taken: the number was
        // not free in between, and the handle names the program.
        let process = launcher.id();
        let children = std::fs::read_to_string(format!("/proc/{process}/task/{process}/children"));
        if children
            .as_ref()
            .is_ok_and(|children| parse_single_child_pid(children) == Some(pid))
        {
            return Ok(Some(Self(handle)));
        }
        match launcher.try_wait().map_err(failed)? {
            // It runs, so an unreadable list says nothing about the program.
            None => children.map(|_| None).map_err(failed),
            // Killed, it has not waited for the program.
            Some(status) if status.signal().is_some() => {
                Err(ProtectionDomainLaunchError::ExitedBeforeReady { process, status })
            }
            _ => Ok(None),
        }
    }

    /// Only Linux namespace monitor starts a protection domain, and it runs on Linux alone.
    #[cfg(not(target_os = "linux"))]
    pub(super) fn hold(_: &mut Child, _: u32) -> Result<Option<Self>, ProtectionDomainLaunchError> {
        Err(ProtectionDomainLaunchError::Spawn(
            "no protection domain on this host".into(),
        ))
    }

    #[cfg(all(
        feature = "native-pixel-pull",
        target_os = "linux",
        target_arch = "x86_64"
    ))]
    pub(super) fn request_shutdown(&self) -> std::io::Result<()> {
        match rustix::process::pidfd_send_signal(&self.0, rustix::process::Signal::TERM) {
            Ok(()) | Err(rustix::io::Errno::SRCH) => Ok(()),
            Err(error) => Err(error.into()),
        }
    }

    /// Ends the program and says whether it is gone.
    pub(super) fn end(&self) -> std::io::Result<bool> {
        #[cfg(target_os = "linux")]
        match rustix::process::pidfd_send_signal(&self.0, rustix::process::Signal::KILL) {
            Ok(()) | Err(rustix::io::Errno::SRCH) => {}
            Err(error) => return Err(error.into()),
        }
        let mut exit = [rustix::event::PollFd::new(
            &self.0,
            rustix::event::PollFlags::IN,
        )];
        Ok(rustix::event::poll(&mut exit, Some(&rustix::event::Timespec::default()))? == 1)
    }
}

/// The program a new launcher starts: its number and the hold on it. A failure
/// leaves neither the launcher nor the program behind.
pub(super) fn hold_started(
    launcher: &mut Child,
) -> Result<(u32, Option<InsideProcess>), ProtectionDomainLaunchError> {
    let process = launcher.id();
    let started = wait_for_namespace_peer(launcher, process)
        .and_then(|pid| Ok((pid, InsideProcess::hold(launcher, pid)?)));
    if started.is_err() {
        abandon(launcher, InsideProcess::hold);
    }
    started
}

/// A Linux namespace monitor launch without a supervisor. Dropped, it ends the program
/// inside first and then the launcher.
#[derive(Debug)]
pub struct ProtectedChild {
    launcher: Child,
    inside: Option<InsideProcess>,
}

impl ProtectedChild {
    /// Takes a launcher that was just started.
    pub fn hold(mut launcher: Child) -> Result<Self, ProtectionDomainLaunchError> {
        let (_, inside) = hold_started(&mut launcher)?;
        Ok(Self { launcher, inside })
    }

    pub fn wait(&mut self) -> std::io::Result<ExitStatus> {
        self.launcher.wait()
    }
}

impl Drop for ProtectedChild {
    fn drop(&mut self) {
        let until = Instant::now() + ABANDON_LIMIT;
        while let Some(inside) = &self.inside
            && !matches!(inside.end(), Ok(true))
        {
            if Instant::now() >= until {
                tracing::error!("a program outlived its protection domain");
                break;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        let _ = self.launcher.kill();
        let _ = self.launcher.wait();
    }
}

/// Ends a launcher whose launch failed. It stays until the program it may have
/// started is held or gone: ended before that, it could leave one behind.
#[cfg(target_os = "linux")]
pub(super) fn abandon(
    launcher: &mut Child,
    mut hold: impl FnMut(&mut Child, u32) -> Result<Option<InsideProcess>, ProtectionDomainLaunchError>,
) {
    use rustix::process::{Pid, Signal, WaitId, WaitIdOptions, kill_process, waitid};
    if !matches!(launcher.try_wait(), Ok(None)) {
        return;
    }
    // Our child, and not reaped: the number is its own.
    let pid = Pid::from_child(launcher);
    let children = format!("/proc/{0}/task/{0}/children", launcher.id());
    // If no handle can be had, the program is past its start by the end of this
    // and ends with the launcher.
    let until = Instant::now() + ABANDON_LIMIT;
    while Instant::now() < until {
        // Stopped, it starts nothing after this look.
        let _ = kill_process(pid, Signal::STOP);
        let _ = waitid(
            WaitId::Pid(pid),
            WaitIdOptions::STOPPED | WaitIdOptions::EXITED | WaitIdOptions::NOWAIT,
        );
        match std::fs::read_to_string(&children).map(|value| parse_single_child_pid(&value)) {
            Ok(Some(program)) => match hold(launcher, program) {
                Ok(Some(inside)) => {
                    while !matches!(inside.end(), Ok(true)) && Instant::now() < until {
                        std::thread::sleep(Duration::from_millis(1));
                    }
                    break;
                }
                Ok(None) => break,
                // It ended while this looked, and is reaped.
                Err(ProtectionDomainLaunchError::ExitedBeforeReady { .. }) => return,
                Err(_) => {}
            },
            Ok(None) => break,
            Err(_) => {}
        }
        // The program needs it to get through its start.
        let _ = kill_process(pid, Signal::CONT);
        std::thread::sleep(Duration::from_millis(1));
    }
    let _ = launcher.kill();
    let _ = launcher.wait();
}

#[cfg(not(target_os = "linux"))]
pub(super) fn abandon<H>(launcher: &mut Child, _: H) {
    let _ = launcher.kill();
    let _ = launcher.wait();
}

#[cfg(all(test, target_os = "linux"))]
#[path = "../../tests/support/inside_process.rs"]
mod tests;
