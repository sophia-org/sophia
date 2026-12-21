//! The owner resolves both sides. A driver never chooses its namespace,
//! its target window, or whether a previous approval should be reused.
use super::*;
use sophia_9p_authority::driver::{DriverFence, DriverService, Grant, Window};
use sophia_protocol::{ClientAdmissionContext, ClientAdmissionId, NamespaceId, SeatId};
use sophia_runtime::OperatorInput;
use std::sync::Weak;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WindowInput {
    pub application_session: NonZeroU64,
    pub seat: SeatId,
    pub window: Window,
    pub namespace: NamespaceId,
    pub driver: ClientAdmissionId,
    pub driver_namespace: NamespaceId,
}

impl WindowInput {
    pub(super) fn valid(self, channel: &Channel) -> bool {
        self.seat.is_valid()
            && self.namespace.is_valid()
            && self.driver.is_valid()
            && self.driver_namespace.is_valid()
            && self.driver_namespace != self.namespace
            && match channel {
                Channel::Launch { namespace, .. } => *namespace == self.driver_namespace.raw(),
                Channel::Ssh { .. } => true,
            }
    }
}

/// One use by the Session owner, after continuous presentation. Only
/// the returned socket travels to the authenticated driver.
#[must_use]
pub struct WindowGrant {
    scope: WindowInput,
    deadline: Instant,
    fence: Fence,
}

struct Fence(Weak<OperatorInput>);

impl WindowGrant {
    pub fn open(
        self,
        service: &mut DriverService,
        driver: ClientAdmissionContext,
    ) -> io::Result<(Grant, UnixStream)> {
        let scope = self.scope;
        if service.seat() != scope.seat
            || driver.client_id != scope.driver
            || driver.namespace.id != scope.driver_namespace
            || driver.auth_provenance.session_generation != scope.application_session.get()
        {
            return Err(denied());
        }
        let (server, client) = UnixStream::pair()?;
        let grant = service.admit_window(
            driver,
            scope.namespace,
            scope.window,
            self.deadline,
            server,
            Box::new(self.fence),
        )?;
        Ok((grant, client))
    }
}

impl DriverFence for Fence {
    fn with_live(&self, action: &mut dyn FnMut()) {
        if let Some(lease) = self.0.upgrade() {
            lease.with_live(action);
        }
    }
}

impl Drop for Fence {
    fn drop(&mut self) {
        if let Some(lease) = self.0.upgrade() {
            lease.revoke();
        }
    }
}

impl AuthenticatedSeat {
    pub(super) fn issue_window(
        &mut self,
        indicator: &Indicator,
        peer: &Peer,
        custody: Arc<OperatorCustody>,
        deadline: Instant,
        scope: WindowInput,
    ) -> io::Result<OperatorStreams> {
        let s = indicator.statement();
        let generation = self
            .grants
            .last
            .checked_add(1)
            .and_then(NonZeroU64::new)
            .ok_or_else(denied)?;
        let identity = OperatorIdentity {
            principal: s.policy.principal,
            profile: s.policy.profile,
            generation,
        };
        let lease = Arc::new(OperatorInput::bound(
            identity,
            deadline,
            peer.pidfd.try_clone()?,
            custody,
        )?);
        indicator
            .visible
            .set(lease.visibility())
            .map_err(|_| denied())?;
        let input = WindowGrant {
            scope,
            deadline,
            fence: Fence(Arc::downgrade(&lease)),
        };
        self.grants.last = generation.get();
        self.grants.active = Some(Active {
            identity,
            input: Some(lease),
            commands: None,
            inspection: None,
            catalog_generation: s.policy.commands.generation,
        });
        tracing::info!(?identity, ?scope, "window input grant issued");
        Ok(OperatorStreams {
            commands: None,
            inspection: None,
            input: Some(input),
        })
    }
}
