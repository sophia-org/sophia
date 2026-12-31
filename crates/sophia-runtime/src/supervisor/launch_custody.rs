//! Cross-worker observation of one supervisor-owned launch.
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use std::{
    io,
    os::fd::OwnedFd,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

/// A custody check, not an authentication verdict. Only the supervisor can
/// create it, after matching the exact reservation and authorized custody role. Kernel
/// handles prevent PID reuse; the owner flag withdraws custody before signals.
/// Clones cannot extend the launch lifetime or reactivate a retired launch.
/// Host namespace clients have no containment evidence; both handles name the
/// directly spawned child. Protected roles retain wrapper and peer handles.
#[derive(Clone, Debug)]
pub struct LaunchCustody {
    inner: Arc<Observation>,
}

#[derive(Debug)]
struct Observation {
    active: Arc<AtomicBool>,
    wrapper: OwnedFd,
    peer: OwnedFd,
}

impl LaunchCustody {
    /// Copy the exact peer handle held since activation, without a PID lookup.
    pub fn try_clone_peer(&self) -> io::Result<OwnedFd> {
        self.inner.peer.try_clone()
    }

    pub(super) fn new(active: Arc<AtomicBool>, wrapper: OwnedFd, peer: OwnedFd) -> Self {
        Self {
            inner: Arc::new(Observation {
                active,
                wrapper,
                peer,
            }),
        }
    }

    /// Supplied custody of this test process. It never exits under the test.
    #[cfg(all(
        test,
        feature = "native-pixel-pull",
        target_os = "linux",
        target_arch = "x86_64"
    ))]
    pub(crate) fn of_this_process() -> Self {
        let handle = || {
            let me = rustix::process::getpid();
            rustix::process::pidfd_open(me, rustix::process::PidfdFlags::empty()).unwrap()
        };
        Self::new(Arc::new(AtomicBool::new(true)), handle(), handle())
    }

    fn process_fds(&self) -> [PollFd<'_>; 2] {
        [
            PollFd::new(&self.inner.wrapper, PollFlags::IN),
            PollFd::new(&self.inner.peer, PollFlags::IN),
        ]
    }

    /// Wake an owner waiting for either exact process identity to exit.
    /// Readiness is only a wake reason; callers must still use `is_live`.
    pub fn visit_poll_fds<'a>(&'a self, visit: impl FnMut(PollFd<'a>)) {
        if self.inner.active.load(Ordering::Acquire) {
            self.process_fds().into_iter().for_each(visit);
        }
    }

    /// Zero-time poll of both kernel identities. An exit is observed without
    /// waiting for Session to reap it. Any poll error refuses custody.
    pub fn is_live(&self) -> io::Result<bool> {
        if !self.inner.active.load(Ordering::Acquire) {
            return Ok(false);
        }
        let quiet = poll(&mut self.process_fds(), Some(&Timespec::default()))? == 0;
        Ok(quiet && self.inner.active.load(Ordering::Acquire))
    }

    /// Observe the issuer and recipient together. Withdrawal or either
    /// issuer exit takes precedence over the recipient's end reason.
    pub(crate) fn poll_recipient<'a>(
        &'a self,
        opener: PollFd<'a>,
        channel: PollFd<'a>,
    ) -> io::Result<Option<[PollFlags; 2]>> {
        if !self.inner.active.load(Ordering::Acquire) {
            return Ok(None);
        }
        let [wrapper, peer] = self.process_fds();
        let mut fds = [wrapper, peer, opener, channel];
        poll(&mut fds, Some(&Timespec::default()))?;
        if !self.inner.active.load(Ordering::Acquire)
            || !fds[0].revents().is_empty()
            || !fds[1].revents().is_empty()
        {
            return Ok(None);
        }
        Ok(Some([fds[2].revents(), fds[3].revents()]))
    }
}

#[cfg(feature = "experimental-custody-dispatch")]
mod dispatch;
#[cfg(feature = "experimental-custody-dispatch")]
pub use dispatch::{CustodyDispatch, CustodyDispatchLimit};
