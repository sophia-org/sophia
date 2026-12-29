//! The owner resolves both sides. A driver never chooses its namespace,
//! its target window, or whether a previous approval should be reused.
use super::*;
use crate::namespace_launch::native_windows::NativeWindows;
use sophia_9p_authority::driver::{DriverFence, DriverService, Grant, Target, Window};
use sophia_9p_authority::semantics::{Scope, SemanticService};
use sophia_portal::{
    coordinator::PortalPolicy, execution_fence::PortalExecutionFence, paste::Paste,
};
use sophia_protocol::{
    ClientAdmissionContext, ClientAdmissionId, NamespaceId, NamespaceProfile, SeatId,
};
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
    /// The application, for `WindowAccess::Demo` and for nothing else.
    pub demo: Option<ClientAdmissionId>,
}

impl WindowInput {
    pub(super) const BYTES: usize = 6 * 8 + 16;

    /// The facts of one use, from Session to the signer and to the agent.
    pub(super) fn encode(self) -> [u8; Self::BYTES] {
        let mut bytes = [0; Self::BYTES];
        let numbers = [
            self.application_session.get(),
            self.seat.raw(),
            self.namespace.raw(),
            self.driver.raw(),
            self.driver_namespace.raw(),
            self.demo.map_or(0, ClientAdmissionId::raw),
        ];
        for (to, number) in bytes.as_chunks_mut::<8>().0.iter_mut().zip(numbers) {
            to.copy_from_slice(&number.to_le_bytes());
        }
        bytes[48..].copy_from_slice(self.window.name().as_bytes());
        bytes
    }

    /// Only what `binding` refuses if it is not valid.
    #[cfg(any(test, feature = "assistant-login", feature = "assistant-signer"))]
    pub(super) fn decode(bytes: &[u8]) -> Option<Self> {
        let (numbers, name) = bytes.split_at_checked(48)?;
        let number =
            |i: usize| u64::from_le_bytes(std::array::from_fn(|byte| numbers[8 * i + byte]));
        Some(Self {
            application_session: NonZeroU64::new(number(0))?,
            seat: SeatId::from_raw(number(1)),
            window: Window::parse(name)?,
            namespace: NamespaceId::from_raw(number(2)),
            driver: ClientAdmissionId::from_raw(number(3)),
            driver_namespace: NamespaceId::from_raw(number(4)),
            demo: Some(ClientAdmissionId::from_raw(number(5))),
        })
    }

    /// The same facts in the owner's question.
    pub(super) fn reviewed(facts: &serde_json::Value) -> Option<Self> {
        let number = |name: &str| facts[name].as_u64();
        Some(Self {
            application_session: NonZeroU64::new(number("application_session")?)?,
            seat: SeatId::from_raw(number("seat")?),
            window: Window::parse(facts["target"].as_str()?.as_bytes())?,
            namespace: NamespaceId::from_raw(number("namespace")?),
            driver: ClientAdmissionId::from_raw(number("driver")?),
            driver_namespace: NamespaceId::from_raw(number("driver_namespace")?),
            demo: Some(ClientAdmissionId::from_raw(number("application")?)),
        })
    }

    fn current(
        self,
        windows: &DriverService,
        scene: Option<&DriverScene<'_>>,
        target: Target,
        epoch: u64,
    ) -> bool {
        windows.seat() == self.seat
            && windows.active_target(self.window) == Some((target, epoch))
            && scene.and_then(|s| s.semantic_target(self.seat)) == Some(target)
    }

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

impl WindowGrant {
    /// The steps that the owner approved, for the application that they named, if
    /// Session itself launched it from the approved recipe. `service` belongs to
    /// this grant alone.
    pub fn open_demo(
        self,
        service: &mut DriverService,
        windows: &NativeWindows,
        driver: ClientAdmissionContext,
    ) -> io::Result<(DemoInput, UnixStream)> {
        let scope = self.scope;
        let WindowAccess::Demo(steps) = self.access else {
            return Err(denied());
        };
        if !self.matches(service, driver) {
            return Err(denied());
        }
        let (target, _) = service
            .active_target(scope.window)
            .filter(|(target, _)| Some(target.application.client_id) == scope.demo)
            .filter(|(target, _)| windows.recipe(*target) == Some(steps.recipe.as_str()))
            .ok_or_else(denied)?;
        let (server, client) = UnixStream::pair()?;
        let grant = service.admit_window(
            driver,
            scope.namespace,
            scope.window,
            self.deadline,
            server,
            Box::new(self.fence),
        )?;
        let input = DemoInput::new(grant, scope.window, target, scope.seat, steps);
        Ok((input, client))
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
        let current = self
            .window
            .current(windows, scene, self.scope.target, self.epoch);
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

/// A one-way transfer. Both sockets stay private to their original admissions.
pub struct Clipboard {
    generation: NonZeroU64,
    window: WindowInput,
    target: Target,
    epoch: u64,
    service: Option<Paste>,
    fence: Fence,
}

impl Clipboard {
    pub fn lease(&self) -> u64 {
        self.generation.get()
    }

    /// Loss of focus or coverage closes both streams permanently.
    pub fn turn(
        &mut self,
        windows: &DriverService,
        scene: Option<&DriverScene<'_>>,
    ) -> io::Result<bool> {
        let mut result = Ok(false);
        if self.window.current(windows, scene, self.target, self.epoch)
            && let Some(service) = &mut self.service
        {
            self.fence.with_live(&mut || result = service.turn());
        }
        if !matches!(result, Ok(true)) {
            self.fence.revoke();
            self.service = None;
        }
        result
    }
}

impl WindowGrant {
    /// Session supplies the authenticated application socket, existing portal
    /// policy and its lock fence. Only the returned socket goes to the operator.
    pub fn open_clipboard(
        self,
        windows: &DriverService,
        driver: ClientAdmissionContext,
        scene: &DriverScene<'_>,
        application: UnixStream,
        policy: Arc<dyn PortalPolicy>,
        barrier: PortalExecutionFence,
    ) -> io::Result<(Clipboard, UnixStream)> {
        let (target, epoch) = windows
            .active_target(self.scope.window)
            .ok_or_else(denied)?;
        if !self.matches(windows, driver)
            || !self.scope.current(windows, Some(scene), target, epoch)
            || target.application.namespace.id != self.scope.namespace
            || target.application.namespace.profile != NamespaceProfile::Confined
            || driver.namespace.profile != NamespaceProfile::Confined
        {
            return Err(denied());
        }
        let (server, client) = UnixStream::pair()?;
        let app = (target.application.namespace, application);
        let operator = (driver.namespace, server);
        let peers = match self.access {
            WindowAccess::CopyFromWindow => [app, operator],
            WindowAccess::PasteToWindow => [operator, app],
            _ => return Err(denied()),
        };
        let mut live = false;
        self.fence.with_live(&mut || live = true);
        if !live {
            return Err(denied());
        }
        let service = Paste::start(self.generation.get(), self.deadline, peers, policy, barrier)?;
        Ok((
            Clipboard {
                generation: self.generation,
                window: self.scope,
                target,
                epoch,
                service: Some(service),
                fence: self.fence,
            },
            client,
        ))
    }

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
            || !matches!(
                self.access,
                WindowAccess::ReadToggle | WindowAccess::ActivateToggle
            )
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
