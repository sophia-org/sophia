//! Low-level grant owner. The native control path admits clients through
//! AuthenticatedSeat. No export can call admission or change policy.
#[cfg(feature = "native-session")]
mod admission;
#[cfg(feature = "native-session")]
pub use crate::live_session::window_driver::{DriverRepeat, DriverScene, register_x_window};
use crate::session_lock::SessionLockState;
#[cfg(feature = "native-session")]
pub use admission::*;
use sophia_protocol::{ControlCatalog, ControlOwner, validate_control_catalog};
use sophia_runtime::inspection::{OperatorInspection, OperatorInspectionSource};
use sophia_runtime::{ControlTicket, OperatorCommands, OperatorIdentity, OperatorProfile};
use std::{
    io,
    num::NonZeroU64,
    os::unix::net::UnixStream,
    time::{Duration, Instant},
};

const MAX_LEASE: Duration = Duration::from_secs(300);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Desktop {
    Disposable,
    Personal,
    /// Separate protected registration. Never admits an unlocked controller.
    #[cfg(feature = "remote-login")]
    RemoteOnly,
}

pub use sophia_runtime::OperatorPrincipal as Principal;

/// Private focus client exit conventions. These are failure reports only.
#[cfg(feature = "native-session")]
#[doc(hidden)]
pub mod assistant_exit {
    pub const COMMAND: u8 = 40;
    pub const INSPECTION: u8 = 41;
    pub const FOCUS: u8 = 42;
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum AssistantConsent {
    #[default]
    AskEveryTime,
    AlwaysAllowWhileUnlocked,
}

pub struct Enrollment {
    pub principal: Principal,
    /// The trusted owner supplies the verified process lifetime for this enrollment.
    pub peer: std::os::fd::OwnedFd,
    pub profile: OperatorProfile,
    pub assistant_consent: AssistantConsent,
    /// Exact registered WM action names, bound to this catalog generation.
    pub commands: ControlCatalog,
    pub inspection: Option<OperatorInspectionSource>,
}

pub struct OperatorStreams {
    pub commands: Option<UnixStream>,
    pub inspection: Option<UnixStream>,
    #[cfg(feature = "native-session")]
    pub input: Option<WindowGrant>,
    #[cfg(feature = "native-session")]
    pub desktop: Option<DesktopGrant>,
}

struct Active {
    identity: OperatorIdentity,
    input: Option<std::sync::Arc<sophia_runtime::OperatorInput>>,
    commands: Option<OperatorCommands>,
    inspection: Option<OperatorInspection>,
    catalog_generation: u64,
}

impl Active {
    fn check(&self) -> io::Result<()> {
        if let Some(input) = &self.input {
            input.check_active()?;
        }
        if self.commands.as_ref().is_some_and(|c| !c.active())
            || self.inspection.as_ref().is_some_and(|i| !i.active())
        {
            return Err(denied());
        }
        Ok(())
    }
}

/// One control writer per seat. Enrollment belongs to the owner and is
/// replaced only across a fence. The client never chooses a profile.
pub struct OperatorSeat {
    desktop: Desktop,
    enrolled: Vec<Enrollment>,
    last: u64,
    active: Option<Active>,
}

fn denied() -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, "operator admission denied")
}

fn eligible(
    desktop: Desktop,
    principal: Principal,
    profile: OperatorProfile,
    consent: AssistantConsent,
    commands: &ControlCatalog,
    inspection: bool,
) -> bool {
    matches!(desktop, Desktop::Disposable | Desktop::Personal)
        && (desktop == Desktop::Disposable) == (profile == OperatorProfile::Isolated)
        && (consent == AssistantConsent::AskEveryTime
            || (profile == OperatorProfile::Assistant
                && matches!(principal, Principal::ConfinedAgent(_))))
        && (inspection || !commands.commands.is_empty())
        && validate_control_catalog(commands).is_ok()
        && commands
            .commands
            .iter()
            .all(|c| c.owner == ControlOwner::Policy)
}

fn current(commands: &ControlCatalog, catalog: &ControlCatalog) -> bool {
    commands.generation == catalog.generation
        && commands
            .commands
            .iter()
            .all(|action| catalog.commands.binary_search(action).is_ok())
}

impl OperatorSeat {
    pub fn new(desktop: Desktop) -> Self {
        Self {
            desktop,
            enrolled: Vec::new(),
            last: 0,
            active: None,
        }
    }

    pub fn replace_policy(&mut self, policy: Vec<Enrollment>) -> io::Result<()> {
        self.interrupt();
        self.enrolled.clear();
        if policy.len() > 16 {
            return Err(denied());
        }
        for (i, entry) in policy.iter().enumerate() {
            if !eligible(
                self.desktop,
                entry.principal,
                entry.profile,
                entry.assistant_consent,
                &entry.commands,
                entry.inspection.is_some(),
            ) || policy[..i]
                .iter()
                .any(|other| other.principal == entry.principal)
            {
                return Err(denied());
            }
        }
        self.enrolled = policy;
        Ok(())
    }

    /// An authenticated device or a confined disposable-session client.
    pub fn connect(
        &mut self,
        principal: Principal,
        lock: &SessionLockState,
        catalog: &ControlCatalog,
        lifetime: Duration,
    ) -> io::Result<OperatorStreams> {
        if self.desktop == Desktop::Personal && matches!(principal, Principal::ConfinedAgent(_)) {
            return Err(denied());
        }
        self.issue(principal, lock, catalog, lifetime, None, None)
    }

    /// A fresh invocation by the trusted owner, never a reconnect or unlock event.
    pub fn invoke_assistant(
        &mut self,
        agent: NonZeroU64,
        lock: &SessionLockState,
        catalog: &ControlCatalog,
        lifetime: Duration,
    ) -> io::Result<OperatorStreams> {
        if !self.enrolled.iter().any(|entry| {
            entry.principal == Principal::ConfinedAgent(agent)
                && entry.assistant_consent == AssistantConsent::AlwaysAllowWhileUnlocked
        }) {
            return Err(denied());
        }
        self.enable_agent(agent, OperatorProfile::Assistant, lock, catalog, lifetime)
    }

    /// Trusted human action for this one connection only. Approval must
    /// name the exact displayed profile, including explicit elevation.
    pub fn enable_agent(
        &mut self,
        agent: NonZeroU64,
        approved: OperatorProfile,
        lock: &SessionLockState,
        catalog: &ControlCatalog,
        lifetime: Duration,
    ) -> io::Result<OperatorStreams> {
        if self.desktop != Desktop::Personal {
            return Err(denied());
        }
        self.issue(
            Principal::ConfinedAgent(agent),
            lock,
            catalog,
            lifetime,
            Some(approved),
            None,
        )
    }

    fn issue(
        &mut self,
        principal: Principal,
        lock: &SessionLockState,
        catalog: &ControlCatalog,
        lifetime: Duration,
        approval: Option<OperatorProfile>,
        cutoff: Option<Instant>,
    ) -> io::Result<OperatorStreams> {
        self.observe(lock, catalog.generation);
        if lock.holds_input()
            || self.active.is_some()
            || lifetime.is_zero()
            || lifetime > MAX_LEASE
            || validate_control_catalog(catalog).is_err()
        {
            return Err(denied());
        }
        let entry = self
            .enrolled
            .iter()
            .find(|entry| entry.principal == principal)
            .ok_or_else(denied)?;
        if approval.is_some_and(|approved| approved != entry.profile)
            || !current(&entry.commands, catalog)
        {
            return Err(denied());
        }
        let generation = self
            .last
            .checked_add(1)
            .and_then(NonZeroU64::new)
            .ok_or_else(denied)?;
        let identity = OperatorIdentity {
            principal,
            generation,
            profile: entry.profile,
        };
        let deadline = Instant::now() + lifetime;
        let deadline = cutoff.map_or(deadline, |limit| limit.min(deadline));
        let (commands, command_stream) = if entry.commands.commands.is_empty() {
            (None, None)
        } else {
            let (owner, stream) = OperatorCommands::issue_bound(
                identity,
                deadline,
                entry.commands.clone(),
                entry.peer.try_clone()?,
            )?;
            (Some(owner), Some(stream))
        };
        let (inspection, inspection_stream) = if let Some(source) = &entry.inspection {
            let (owner, stream) = match commands.as_ref() {
                Some(commands) => source.issue(identity, deadline, Some(commands))?,
                None => source.issue_bound(identity, deadline, entry.peer.try_clone()?)?,
            };
            (Some(owner), Some(stream))
        } else {
            (None, None)
        };
        self.last = generation.get();
        self.active = Some(Active {
            identity,
            input: None,
            commands,
            inspection,
            catalog_generation: catalog.generation,
        });
        tracing::info!(?principal, ?identity, "operator command grant issued");
        Ok(OperatorStreams {
            #[cfg(feature = "native-session")]
            input: None,
            #[cfg(feature = "native-session")]
            desktop: None,
            commands: command_stream,
            inspection: inspection_stream,
        })
    }

    /// The owner calls this on every security or catalog transition,
    /// before processing any further desktop work.
    pub fn observe(&mut self, lock: &SessionLockState, generation: u64) {
        if self.active.as_ref().is_some_and(|a| {
            lock.holds_input() || a.catalog_generation != generation || a.check().is_err()
        }) {
            self.interrupt();
        }
    }

    pub fn try_request(
        &mut self,
        lock: &SessionLockState,
        generation: u64,
    ) -> Option<ControlTicket> {
        self.observe(lock, generation);
        self.active.as_ref()?.commands.as_ref()?.try_request()
    }

    pub fn set_owner_wake(&self, notifier: sophia_wake::Notifier) {
        if let Some(commands) = self.active.as_ref().and_then(|a| a.commands.as_ref()) {
            commands.set_owner_wake(notifier);
        }
    }

    pub fn controller(&self) -> Option<OperatorIdentity> {
        self.check_controller().ok()
    }

    fn check_controller(&self) -> io::Result<OperatorIdentity> {
        let active = self.active.as_ref().ok_or_else(denied)?;
        active.check()?;
        Ok(active.identity)
    }

    /// An explicit stop also withdraws standing consent for this controller.
    pub fn revoke(&mut self) {
        if let Some(active) = &self.active
            && let Some(entry) = self
                .enrolled
                .iter_mut()
                .find(|entry| entry.principal == active.identity.principal)
        {
            entry.assistant_consent = AssistantConsent::AskEveryTime;
        }
        self.interrupt();
    }

    /// Local input cancels current work. Any later invocation needs a fresh grant.
    pub fn interrupt(&mut self) {
        if let Some(active) = self.active.take() {
            if let Some(input) = &active.input {
                input.revoke()
            }
            if let Some(commands) = &active.commands {
                commands.revoke()
            }
            if let Some(view) = &active.inspection {
                view.revoke()
            }
            tracing::info!(identity=?active.identity,"operator command grant ended");
        }
    }
}
