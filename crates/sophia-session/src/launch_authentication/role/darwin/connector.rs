//! The retained endpoint and registration belong to exactly one role
//! transport. The caller supplies the current attempt from that transport.
use sophia_9p::{
    Errno,
    authentication::{Attempt, Identity},
};
use sophia_linux_peer::DarwinChild;
use std::{
    os::unix::net::UnixStream,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

pub(crate) struct Connector {
    wire: UnixStream,
    child: Arc<DarwinChild>,
    active: Arc<AtomicBool>,
    identity: Identity,
    session: u64,
    audience: u64,
}

impl Connector {
    pub(crate) fn bind(
        wire: &UnixStream,
        child: Option<&Arc<DarwinChild>>,
        active: &Arc<AtomicBool>,
        identity: Identity,
        session: u64,
        audience: u64,
    ) -> Result<Self, Errno> {
        let child = child.ok_or(Errno::EACCES)?;
        if !active.load(Ordering::Acquire) {
            return Err(Errno::ESTALE);
        }
        let wire = wire.try_clone().map_err(|_| Errno::EIO)?;
        child.check_connector(&wire).map_err(|_| Errno::EACCES)?;
        Ok(Self {
            wire,
            child: Arc::clone(child),
            active: Arc::clone(active),
            identity,
            session,
            audience,
        })
    }

    pub(crate) fn launch(&self) -> u64 {
        self.identity.launch
    }

    /// Check the live registration by allocation identity. Reusing the
    /// session and generation numbers in another book cannot revive it.
    pub(crate) fn check(
        &self,
        registration: &Arc<AtomicBool>,
        attempt: Attempt,
        verdict: Option<(Attempt, Identity)>,
    ) -> Result<(), Errno> {
        let (verified, identity) = verdict.ok_or(Errno::EACCES)?;
        if verified != attempt
            || attempt.session != self.session
            || attempt.audience != self.audience
            || identity != self.identity
            || !Arc::ptr_eq(registration, &self.active)
            || !self.active.load(Ordering::Acquire)
        {
            return Err(Errno::ESTALE);
        }
        self.child
            .check_connector(&self.wire)
            .map_err(|_| Errno::ESTALE)
    }
}
