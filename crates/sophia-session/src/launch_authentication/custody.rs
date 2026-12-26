//! Session retains revocation ownership when handing a launch to a role worker.
use super::*;
use sophia_runtime::LaunchCustody;
#[cfg(feature = "experimental-custody-dispatch")]
use sophia_runtime::{CustodyDispatch, CustodyDispatchLimit};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

/// Current authority for one registered launch, not a cached Factotum verdict.
/// No constructor accepts peer-supplied identity or process handles.
#[derive(Clone)]
pub struct WorkerAuthority {
    session: u64,
    delegation: Delegation,
    audience: u64,
    active: Arc<AtomicBool>,
    ingress: Ingress,
    #[cfg(target_os = "macos")]
    pub(super) darwin_child: Arc<sophia_linux_peer::DarwinChild>,
    custody: LaunchCustody,
    #[cfg(not(target_os = "macos"))]
    confined_pid: Option<u32>,
    #[cfg(not(target_os = "macos"))]
    grant: Option<Arc<super::grants::Life>>,
}

impl WorkerAuthority {
    #[cfg(target_os = "macos")]
    pub(super) fn darwin_registration(&self) -> &Arc<AtomicBool> {
        &self.active
    }

    /// Neither host clients nor independent observation grants are confined
    /// operator launches, even if they use the same authentication service.
    #[cfg(not(target_os = "macos"))]
    pub(crate) fn operator_launch(&self, ingress: &Ingress) -> Option<(Identity, u64)> {
        (self.confined_pid.is_some()
            && self.ingress.same_connection(ingress)
            && self.live().ok()?)
        .then(|| (self.identity(), self.audience))
    }

    /// Compare the connector while the original launch is still pinned.
    #[cfg(not(target_os = "macos"))]
    pub(crate) fn operator_connector(&self, wire: &std::os::unix::net::UnixStream) -> bool {
        rustix::net::sockopt::socket_peercred(wire).is_ok_and(|peer| {
            peer.uid == rustix::process::geteuid()
                && self.confined_pid == Some(peer.pid.as_raw_pid() as u32)
                && self.live().unwrap_or(false)
        })
    }

    #[cfg(not(target_os = "macos"))]
    pub(crate) fn operator_custody(&self) -> (LaunchCustody, Arc<AtomicBool>) {
        (self.custody.clone(), self.active.clone())
    }
    #[cfg(not(target_os = "macos"))]
    pub(super) fn for_grant(
        session: u64,
        delegation: Delegation,
        audience: u64,
        ingress: Ingress,
        life: Arc<super::grants::Life>,
    ) -> Option<Self> {
        Some(Self {
            session,
            delegation,
            audience,
            ingress,
            custody: life.issuer_custody()?,
            confined_pid: None,
            grant: Some(life),
            active: Arc::new(AtomicBool::new(true)),
        })
    }
    #[cfg(not(target_os = "macos"))]
    pub(super) fn independent(&self) -> bool {
        self.grant.is_some()
    }
    #[cfg(target_os = "macos")]
    pub(super) fn independent(&self) -> bool {
        false
    }
    #[cfg(target_os = "macos")]
    pub(crate) fn live(&self) -> Result<bool, Error> {
        Ok(self.active.load(Ordering::Acquire)
            && self.ingress.is_open()
            && self.custody.is_live()?
            && self.active.load(Ordering::Acquire)
            && self.ingress.is_open())
    }
    pub(super) fn method(&self) -> sophia_protocol::ClientAuthenticationMethod {
        use sophia_protocol::ClientAuthenticationMethod as Method;
        let id = self.identity();
        if self.independent() {
            Method::FactotumGrant {
                principal: id.principal,
                grant_generation: id.launch,
            }
        } else {
            Method::FactotumLaunch {
                principal: id.principal,
                launch_generation: id.launch,
            }
        }
    }
    pub(super) fn identity(&self) -> Identity {
        self.delegation.identity
    }
    pub(super) fn session(&self) -> u64 {
        self.session
    }
    pub(super) fn audience(&self) -> u64 {
        self.audience
    }
    pub(super) fn ingress(&self) -> Ingress {
        self.ingress.clone()
    }
    pub(super) fn visit_wait_fds<'a>(&'a self, visit: &mut dyn FnMut(rustix::event::PollFd<'a>)) {
        if self.active.load(Ordering::Acquire) && self.ingress.is_open() {
            self.custody.visit_poll_fds(visit);
        }
    }
    #[cfg(not(target_os = "macos"))]
    pub(crate) fn live(&self) -> Result<bool, Error> {
        Ok(self.active.load(Ordering::Acquire)
            && self.ingress.is_open()
            // A grant observes the very same issuer custody on every live check.
            && match &self.grant {
                Some(grant) => grant.live(),
                None => self.custody.is_live()?,
            }
            && self.active.load(Ordering::Acquire)
            && self.ingress.is_open())
    }
    #[cfg(feature = "experimental-custody-dispatch")]
    pub(super) fn observe_dispatch(&self) -> std::io::Result<CustodyDispatch<'static>> {
        // Experimental admission bounds, not an execution-time guarantee.
        // One control turn; rendering and independently scheduled workers
        // cannot inherit this observation. Limits fall back to caller-fresh.
        CustodyDispatch::observe(
            std::slice::from_ref(&self.custody),
            std::time::Duration::from_millis(1),
            64,
        )
        .map(CustodyDispatch::into_owned)
    }
    #[cfg(feature = "experimental-custody-dispatch")]
    pub(super) fn live_in_dispatch(
        &self,
        dispatch: &mut CustodyDispatch<'_>,
    ) -> Result<bool, Error> {
        if !self.active.load(Ordering::Acquire) || !self.ingress.is_open() {
            return Ok(false);
        }
        if self.independent() {
            return self.live();
        }
        let live = match dispatch.check(&self.custody) {
            Ok(live) => live,
            Err(CustodyDispatchLimit::Expired | CustodyDispatchLimit::Exhausted) => {
                return self.live();
            }
            Err(CustodyDispatchLimit::Unregistered) => return Err(Error::Stale),
        };
        Ok(live && self.active.load(Ordering::Acquire) && self.ingress.is_open())
    }
    fn authorize(&self, verdict: Verdict) -> Result<Identity, Error> {
        self.authorize_with(verdict, || self.live())
    }
    #[cfg(feature = "experimental-custody-dispatch")]
    pub(super) fn authorize_in_dispatch(
        &self,
        verdict: Verdict,
        dispatch: &mut CustodyDispatch<'_>,
    ) -> Result<Identity, Error> {
        self.authorize_with(verdict, || self.live_in_dispatch(dispatch))
    }
    fn authorize_with(
        &self,
        verdict: Verdict,
        live: impl FnOnce() -> Result<bool, Error>,
    ) -> Result<Identity, Error> {
        if verdict.attempt.session != self.session
            || verdict.identity != self.delegation.identity
            || verdict.attempt.audience != self.audience
            || !live()?
        {
            return Err(Error::Stale);
        }
        Ok(self.delegation.identity)
    }
}

/// The same final check runs on the Session owner or on its bounded worker.
/// Both paths join current registration, Factotum connection and own-spawn
/// custody. Only the owner path may initiate remote retirement here.
pub enum Authority<'a> {
    Owner {
        book: &'a mut LaunchBook,
        supervisor: &'a mut ProcessSupervisor,
    },
    Worker(&'a WorkerAuthority),
}
impl Authority<'_> {
    pub(super) fn authorize(&mut self, verdict: Verdict, now: Instant) -> Result<Identity, Error> {
        match self {
            Self::Owner { book, supervisor } => book.authorize(verdict, supervisor, now),
            Self::Worker(authority) => authority.authorize(verdict),
        }
    }
}

impl LaunchBook {
    /// Publish only after Factotum activation and this reservation's protected
    /// spawn. Revocation and connection loss invalidate every clone immediately,
    /// independently of worker command queues or remote Retire progress.
    pub fn worker_authority(
        &mut self,
        id: LaunchId,
        supervisor: &mut ProcessSupervisor,
        now: Instant,
    ) -> Result<WorkerAuthority, Error> {
        let audience = self.record(id)?.delegation.audience;
        self.worker_authority_for_audience(id, audience, supervisor, now)
    }

    /// Narrow each endpoint worker to one approved audience. A worker cannot
    /// use a verdict from another endpoint even within the same launch set.
    pub fn worker_authority_for_audience(
        &mut self,
        id: LaunchId,
        audience: u64,
        supervisor: &mut ProcessSupervisor,
        now: Instant,
    ) -> Result<WorkerAuthority, Error> {
        if !self.ready() {
            return Err(Error::Closed);
        }
        let session = self.session;
        let ingress = self.ingress.clone();
        let record = self.record(id)?;
        if record.phase != Phase::Active {
            return Err(Error::NotReady);
        }
        if !record.audiences.contains(audience) {
            return Err(Error::Invalid);
        }
        let custody = match supervisor.launch_custody(&record.reservation, record.role)? {
            Some(custody) => custody,
            None => {
                self.revoke(id, now)?;
                return Err(Error::Stale);
            }
        };
        Ok(WorkerAuthority {
            session,
            delegation: record.delegation,
            audience,
            #[cfg(target_os = "macos")]
            darwin_child: record.darwin_child.clone().ok_or(Error::Stale)?,
            active: record.worker_active.clone(),
            ingress,
            custody,
            #[cfg(not(target_os = "macos"))]
            confined_pid: supervisor.protection_evidence().and_then(|e| {
                (record.role == ProtectionDomainRole::NamespaceClient
                    && e.roles.len() == 1
                    && e.roles.contains(&ProtectionDomainRole::NamespaceClient))
                .then_some(e.peer_pid)
            }),
            #[cfg(not(target_os = "macos"))]
            grant: None,
        })
    }
}
