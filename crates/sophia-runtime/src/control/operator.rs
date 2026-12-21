//! One preassigned command channel. Session retains the revoker and hands
//! the other end only to its admitted client. There is no listener.
use super::*;
use std::num::NonZeroU64;
use std::os::fd::{AsFd, OwnedFd};
use std::sync::MutexGuard;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OperatorPrincipal {
    HumanDevice(NonZeroU64),
    ConfinedAgent(NonZeroU64),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OperatorProfile {
    Isolated,
    Assistant,
    Operator,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct OperatorIdentity {
    pub principal: OperatorPrincipal,
    pub generation: NonZeroU64,
    pub profile: OperatorProfile,
}

/// Retiring a display ends this exact lease under the commit fence, even
/// when the Session owner has not yet observed the display transition.
#[must_use]
pub struct OperatorVisibility(pub(crate) std::sync::Weak<Lease>);

impl OperatorVisibility {
    /// Attach the trusted presenter's idle channel before releasing streams.
    /// EOF, unexpected data or a poll failure retires the display.
    pub fn watch(&self, channel: std::os::unix::net::UnixStream) -> io::Result<()> {
        let lost = || io::Error::other("operator display lost");
        let lease = self.0.upgrade().ok_or_else(lost)?;
        lease
            .displays
            .iter()
            .find(|slot| slot.get().is_none())
            .ok_or_else(|| io::Error::other("display capacity exceeded"))?
            .set(channel.into())
            .map_err(|_| io::Error::other("display already bound"))?;
        lease.live().map(drop).ok_or_else(lost)
    }
}

impl Drop for OperatorVisibility {
    fn drop(&mut self) {
        if let Some(lease) = self.0.upgrade() {
            lease.end();
        }
    }
}

pub(crate) struct Lease {
    pub identity: OperatorIdentity,
    pub deadline: Instant,
    pub active: Mutex<bool>,
    /// Pidfd of the admitted child this grant was issued to. Fixtures have
    /// none. The descriptor outlives the process, so a retained stream in
    /// another process cannot keep the grant alive.
    pub(crate) child: Option<OwnedFd>,
    // Compositor coverage and, when present, the external owner console.
    displays: [std::sync::OnceLock<OwnedFd>; 2],
    launch: std::sync::OnceLock<(crate::LaunchCustody, Arc<std::sync::atomic::AtomicBool>)>,
}

impl Lease {
    /// Fixture and combined-grant form: no process lifetime.
    pub fn unbound(identity: OperatorIdentity, deadline: Instant) -> Self {
        Self {
            identity,
            deadline,
            active: Mutex::new(true),
            child: None,
            displays: Default::default(),
            launch: std::sync::OnceLock::new(),
        }
    }

    /// Refuses anything that is not a pidfd of a process still running.
    pub fn bound(
        identity: OperatorIdentity,
        deadline: Instant,
        child: OwnedFd,
    ) -> io::Result<Self> {
        OperatorCommands::check_peer(&child)?;
        Ok(Self {
            child: Some(child),
            ..Self::unbound(identity, deadline)
        })
    }

    pub(crate) fn bind_launch(
        &self,
        custody: crate::LaunchCustody,
        active: Arc<std::sync::atomic::AtomicBool>,
    ) -> io::Result<()> {
        self.launch
            .set((custody, active))
            .map_err(|_| io::Error::other("launch already bound"))?;
        self.live()
            .map(drop)
            .ok_or_else(|| io::Error::other("expired operator launch"))
    }

    /// Process exit and display loss latch like an explicit revocation.
    pub fn live(&self) -> Option<MutexGuard<'_, bool>> {
        let mut active = self.active.lock().ok()?;
        if *active
            && (self.child.as_ref().is_some_and(signalled)
                || self
                    .displays
                    .iter()
                    .filter_map(|slot| slot.get())
                    .any(signalled)
                || self.launch.get().is_some_and(|(custody, registered)| {
                    !registered.load(std::sync::atomic::Ordering::Acquire)
                        || !custody.is_live().unwrap_or(false)
                }))
        {
            *active = false;
        }
        (*active && Instant::now() < self.deadline).then_some(active)
    }

    pub fn end(&self) {
        if let Ok(mut active) = self.active.lock() {
            *active = false;
        }
    }
}

/// Both a live pidfd and an idle display channel must stay quiet.
fn signalled(fd: &OwnedFd) -> bool {
    use rustix::event::{PollFd, PollFlags, Timespec, poll};
    let now = Timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    loop {
        let mut fds = [PollFd::new(fd, PollFlags::IN)];
        match poll(&mut fds, Some(&now)) {
            Ok(0) => return false,
            Err(rustix::io::Errno::INTR) => (),
            Ok(_) | Err(_) => return true,
        }
    }
}

pub struct OperatorCommands {
    pub(crate) lease: Arc<Lease>,
    requests: Receiver<ControlTicket>,
    owner_wake: sophia_wake::WakeSlot,
    wake: Arc<UnixStream>,
    worker: Option<JoinHandle<()>>,
}

impl OperatorCommands {
    pub fn visibility(&self) -> OperatorVisibility {
        OperatorVisibility(Arc::downgrade(&self.lease))
    }

    pub fn bind_launch(
        &self,
        custody: crate::LaunchCustody,
        active: Arc<std::sync::atomic::AtomicBool>,
    ) -> io::Result<()> {
        self.lease.bind_launch(custody, active)
    }

    /// Check before challenging a signer and again when installing its grant.
    pub fn check_peer(child: &OwnedFd) -> io::Result<()> {
        use rustix::process::{WaitId, WaitIdOptions, waitid};
        // Only a pidfd reaches the child lookup; a supervised grandchild
        // answers ECHILD. NOWAIT leaves any status for the supervisor.
        let options = WaitIdOptions::EXITED | WaitIdOptions::NOHANG | WaitIdOptions::NOWAIT;
        match waitid(WaitId::PidFd(child.as_fd()), options) {
            Ok(_) | Err(rustix::io::Errno::CHILD) => (),
            Err(_) => return Err(io::Error::other("operator binding is not a pidfd")),
        }
        if signalled(child) {
            return Err(io::Error::other("operator child already exited"));
        }
        Ok(())
    }

    /// Trusted owner only. The policy subset and generation are immutable.
    /// A catalog or security change requires revocation and a new connection.
    pub fn issue(
        identity: OperatorIdentity,
        deadline: Instant,
        catalog: ControlCatalog,
    ) -> io::Result<(Self, UnixStream)> {
        Self::start(Lease::unbound(identity, deadline), catalog)
    }

    /// Trusted owner only. `child` is a pidfd of the already admitted,
    /// supervised child that receives the stream. The grant ends when that
    /// process exits, whoever still holds the stream.
    pub fn issue_bound(
        identity: OperatorIdentity,
        deadline: Instant,
        catalog: ControlCatalog,
        child: OwnedFd,
    ) -> io::Result<(Self, UnixStream)> {
        Self::start(Lease::bound(identity, deadline, child)?, catalog)
    }

    fn start(lease: Lease, catalog: ControlCatalog) -> io::Result<(Self, UnixStream)> {
        if lease.deadline <= Instant::now()
            || catalog.commands.is_empty()
            || sophia_protocol::validate_control_catalog(&catalog).is_err()
            || catalog
                .commands
                .iter()
                .any(|c| c.owner != sophia_protocol::ControlOwner::Policy)
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid operator grant",
            ));
        }
        let (server, client) = UnixStream::pair()?;
        let (tx, rx) = UnixStream::pair()?;
        tx.set_nonblocking(true)?;
        rx.set_nonblocking(true)?;
        let wake = Arc::new(tx);
        let owner_wake = sophia_wake::WakeSlot::default();
        let (send, requests) = sync_channel(1);
        let sender = sophia_wake::SignalSender::new(send, owner_wake.clone());
        let lease = Arc::new(lease);
        let worker_lease = lease.clone();
        let worker_wake = wake.clone();
        let notifier = owner_wake.clone();
        let worker = std::thread::Builder::new()
            .name("sophia-operator".into())
            .spawn(move || {
                files::serve_operator(
                    server,
                    rx,
                    worker_wake,
                    worker_lease.clone(),
                    catalog,
                    sender,
                    notifier.clone(),
                );
                worker_lease.end();
                notifier.notify();
            })?;
        Ok((
            Self {
                lease,
                requests,
                owner_wake,
                wake,
                worker: Some(worker),
            },
            client,
        ))
    }

    pub fn set_owner_wake(&self, notifier: sophia_wake::Notifier) {
        self.owner_wake.set(notifier);
    }

    pub fn try_request(&self) -> Option<ControlTicket> {
        self.requests.try_recv().ok()
    }

    pub fn active(&self) -> bool {
        self.lease.live().is_some()
            && self
                .worker
                .as_ref()
                .is_some_and(|worker| !worker.is_finished())
    }

    pub fn revoke(&self) {
        self.lease.end();
        wake(&self.wake);
    }
}

impl Drop for OperatorCommands {
    fn drop(&mut self) {
        self.revoke();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
