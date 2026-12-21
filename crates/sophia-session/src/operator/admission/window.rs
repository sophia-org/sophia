//! The owner resolves both sides. A driver never chooses its namespace,
//! its target window, or whether a previous approval should be reused.
use super::*;
use sophia_9p_authority::driver::{DriverFence, DriverService, Grant, Target, Window};
use sophia_9p_authority::semantics::{Scope, SemanticService};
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
    access: WindowAccess,
    generation: NonZeroU64,
    scope: WindowInput,
    deadline: Instant,
    fence: Fence,
}

pub(super) struct Fence(Weak<OperatorInput>);

impl WindowGrant {
    pub fn open(
        self,
        service: &mut DriverService,
        driver: ClientAdmissionContext,
    ) -> io::Result<(Grant, UnixStream)> {
        let scope = self.scope;
        if self.access != WindowAccess::Input || !self.matches(service, driver) {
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
        self.revoke();
    }
}

impl Fence {
    pub(super) fn revoke(&self) {
        if let Some(lease) = self.0.upgrade() {
            lease.revoke();
        }
    }
}

/// The owner transfers the producer stream to the authenticated application
/// and the other stream only to the operator bound to this permission.
pub struct Toggle {
    window: WindowInput,
    scope: Scope,
    epoch: u64,
    service: SemanticService,
    fence: Fence,
}

impl Toggle {
    pub fn lease(&self) -> u64 {
        self.scope.lease
    }

    /// Supply no scene on lock, trusted content, custody loss or uncertain focus.
    /// A false result is final. No input grant is created.
    pub fn turn(
        &mut self,
        windows: &DriverService,
        scene: Option<&DriverScene<'_>>,
    ) -> io::Result<bool> {
        let current = windows.seat() == self.window.seat
            && windows.active_target(self.window.window) == Some((self.scope.target, self.epoch))
            && scene.and_then(|s| s.semantic_target(self.window.seat)) == Some(self.scope.target);
        let mut result = None;
        if current {
            self.fence.with_live(&mut || {
                result = Some(self.service.turn(Some(self.scope)));
            });
        }
        if matches!(result, Some(Ok(true))) {
            return Ok(true);
        }
        self.fence.revoke();
        self.service.turn(None)?;
        result.unwrap_or(Ok(false))
    }
}

impl WindowGrant {
    fn matches(&self, service: &DriverService, driver: ClientAdmissionContext) -> bool {
        service.seat() == self.scope.seat
            && driver.client_id == self.scope.driver
            && driver.namespace.id == self.scope.driver_namespace
            && driver.auth_provenance.session_generation == self.scope.application_session.get()
    }

    /// Use only with the original authenticated producer. Pass the
    /// returned socket only to this grant's recipient.
    pub fn open_toggle(
        self,
        windows: &DriverService,
        recipient: ClientAdmissionContext,
        target: Target,
        producer: UnixStream,
    ) -> io::Result<(Toggle, UnixStream)> {
        let (bound, epoch) = windows
            .active_target(self.scope.window)
            .ok_or_else(denied)?;
        if !self.matches(windows, recipient)
            || self.access == WindowAccess::Input
            || target.application.namespace.id != self.scope.namespace
            || bound != target
        {
            return Err(denied());
        }
        let scope = Scope {
            lease: self.generation.get(),
            target,
            recipient,
            activate: self.access == WindowAccess::ActivateToggle,
            expires: self.deadline,
        };
        let (consumer, client) = UnixStream::pair()?;
        let service = SemanticService::start(scope, producer, consumer)?;
        let mut live = false;
        self.fence.with_live(&mut || live = true);
        if !live {
            return Err(denied());
        }
        Ok((
            Toggle {
                window: self.scope,
                scope,
                epoch,
                service,
                fence: self.fence,
            },
            client,
        ))
    }
}

impl AuthenticatedSeat {
    pub(super) fn issue_control(
        &mut self,
        indicator: &Indicator,
        peer: &Peer,
        custody: Arc<OperatorCustody>,
        deadline: Instant,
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
        let fence = Fence(Arc::downgrade(&lease));
        let (input, desktop) = match (s.window, s.policy.window_access, s.policy.desktop_access) {
            (Some(scope), Some(access), None) => (
                Some(WindowGrant {
                    scope,
                    access,
                    generation,
                    deadline,
                    fence,
                }),
                None,
            ),
            (None, None, Some(access)) => (
                None,
                Some(DesktopGrant {
                    access,
                    generation,
                    deadline,
                    fence,
                }),
            ),
            _ => return Err(denied()),
        };
        self.grants.last = generation.get();
        self.grants.active = Some(Active {
            identity,
            input: Some(lease),
            commands: None,
            inspection: None,
            catalog_generation: s.policy.commands.generation,
        });
        tracing::info!(?identity, window=?s.policy.window_access, desktop=?s.policy.desktop_access,"operator grant issued");
        Ok(OperatorStreams {
            commands: None,
            inspection: None,
            input,
            desktop,
        })
    }
}
