//! Host custody for one trusted direct launch. No issuer, process-domain
//! isolation, process-tree supervision or arbitrary executable selection.
use sophia_linux_peer::{DarwinChild, DarwinProcess};
use std::{
    io,
    os::fd::OwnedFd,
    process::ExitStatus,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
#[path = "supervisor/policy.rs"]
mod policy;
pub use policy::*;
#[path = "supervisor/launch_channel.rs"]
mod launch_channel;
pub use launch_channel::*;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProtectionDomainRole {
    NamespaceClient,
}

#[derive(Clone)]
pub struct LaunchCustody {
    pin: Arc<DarwinChild>,
    exit: Arc<OwnedFd>,
    active: Arc<AtomicBool>,
}
impl LaunchCustody {
    pub fn is_live(&self) -> io::Result<bool> {
        Ok(self.active.load(Ordering::Acquire)
            && self.pin.check_live().is_ok()
            && self.active.load(Ordering::Acquire))
    }
    pub fn visit_poll_fds<'a>(&'a self, visit: &mut dyn FnMut(rustix::event::PollFd<'a>)) {
        visit(rustix::event::PollFd::new(
            &*self.exit,
            rustix::event::PollFlags::IN,
        ));
    }
    pub fn task(&self) -> Arc<DarwinChild> {
        self.pin.clone()
    }
}

pub struct ProcessSupervisor {
    process: DarwinProcess,
    frames: Option<sophia_linux_peer::FrameInbox>,
    reservation: LaunchReservation,
    custody: LaunchCustody,
}

impl ProcessSupervisor {
    pub fn spawn_diagnostic(
        channel: LaunchChannel,
        path: &str,
        mode: &str,
        companion: Option<std::fs::File>,
    ) -> io::Result<Self> {
        if channel.issuer.is_some() || channel.generation != channel.reservation.generation() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let frames = (matches!(mode, "frames" | "app") || mode.starts_with("stream-"))
            .then(sophia_linux_peer::FrameInbox::new)
            .transpose()?;
        let mut process = match (mode, companion, frames.as_ref()) {
            ("app", Some(file), Some(inbox)) => {
                DarwinProcess::spawn_companion(path, channel.child, inbox, file)?
            }
            ("app", _, _) | (_, Some(_), _) => return Err(io::ErrorKind::InvalidInput.into()),
            (_, None, inbox) => DarwinProcess::spawn_with_inbox(path, mode, channel.child, inbox)?,
        };
        let (pin, exit) = process.watch()?;
        Ok(Self {
            process,
            frames,
            reservation: channel.reservation,
            custody: LaunchCustody {
                pin,
                exit: Arc::new(exit),
                active: Arc::new(AtomicBool::new(true)),
            },
        })
    }
    /// Delivery is scoped to this child's private receive right and task.
    /// Session must separately authorize consumption of the offer.
    pub fn receive_frame(&self, sequence: i32) -> io::Result<sophia_linux_peer::FrameOffer> {
        self.frames
            .as_ref()
            .ok_or(io::ErrorKind::Unsupported)?
            .receive(&self.custody.pin, sequence)
    }

    pub fn has_live_launch(
        &mut self,
        reservation: &LaunchReservation,
        role: ProtectionDomainRole,
    ) -> io::Result<bool> {
        Ok(role == ProtectionDomainRole::NamespaceClient
            && reservation == &self.reservation
            && self.custody.is_live()?)
    }
    pub fn launch_custody(
        &mut self,
        reservation: &LaunchReservation,
        role: ProtectionDomainRole,
    ) -> io::Result<Option<LaunchCustody>> {
        Ok(self
            .has_live_launch(reservation, role)?
            .then(|| self.custody.clone()))
    }
    pub fn exit_event(&self) -> &OwnedFd {
        &self.custody.exit
    }
    pub fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        let status = self.process.try_wait()?;
        if status.is_some() {
            self.custody.active.store(false, Ordering::Release);
        }
        Ok(status)
    }
}
impl Drop for ProcessSupervisor {
    fn drop(&mut self) {
        self.custody.active.store(false, Ordering::Release);
    }
}
