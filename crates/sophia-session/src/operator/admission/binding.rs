//! Canonical public facts signed by a protected operator. No descriptor,
//! key handle, or caller assertion of successful verification crosses here.
use super::*;
use sha2::{Digest, Sha256};
use sophia_factotum::operator::{message, namespace};
use sophia_protocol::admin_files::encode_admin_catalog;

/// Each window enrollment names exactly one of these scopes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WindowAccess {
    /// Keys, buttons and motion.
    Input,
    /// The state of one toggle. No input and no action.
    ReadToggle,
    /// Read and activate one toggle. No keys and no pointer.
    ActivateToggle,
    /// One UTF-8 clipboard transfer from the reviewed window to the operator.
    CopyFromWindow,
    /// One UTF-8 clipboard transfer from the operator to the reviewed window.
    PasteToWindow,
    /// These fixed steps, once, for a confined agent.
    Demo(DemoSteps),
}

/// Mutually exclusive Operator scopes for the disposable owner fixture.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DesktopAccess {
    /// Keys, buttons, motion and scrolling in ordinary apps. No frames.
    Input,
    /// Ordinary application frames. No input.
    Frames,
    InputAndFrames,
    /// One completed image. No input or continuing stream.
    Capture,
    /// One launch of the fixed, confined launchproof registration.
    LaunchWitness,
}

impl DesktopAccess {
    pub fn input(self) -> bool {
        matches!(self, Self::Input | Self::InputAndFrames)
    }

    pub fn pixels(self) -> bool {
        self == Self::Capture || self.frames()
    }

    pub fn frames(self) -> bool {
        matches!(self, Self::Frames | Self::InputAndFrames)
    }
}

/// Authority ceiling chosen by the trusted owner. A fresh scoped credential
/// proof is needed even when the owner remembers the Assistant preference.
#[derive(Clone, Eq, PartialEq)]
pub struct Policy {
    pub principal: Principal,
    pub key: [u8; 32],
    pub expires_unix: u64,
    pub profile: OperatorProfile,
    pub consent: AssistantConsent,
    pub commands: ControlCatalog,
    pub inspection: Option<NonZeroU64>,
    /// Window-only enrollment. Every invocation needs a named window and review.
    pub window_access: Option<WindowAccess>,
    /// Desktop-only enrollment. It excludes commands, inspection and window access.
    pub desktop_access: Option<DesktopAccess>,
}

impl Policy {
    /// What a personal login may offer to its agent, and nothing wider.
    pub(super) fn offered_by_login(&self) -> bool {
        self.eligible(Desktop::Personal)
            && (self.profile == OperatorProfile::Assistant || self.demo().is_some())
    }

    pub(crate) fn demo(&self) -> Option<DemoSteps> {
        match self.window_access {
            Some(WindowAccess::Demo(steps)) => Some(steps),
            _ => None,
        }
    }

    // A changed service generation always needs a new enrollment. Only the
    // counters come from Session. Even a standing Assistant goes back to asking.
    pub(super) fn refreshed(
        &self,
        catalog: u64,
        inspection: Option<NonZeroU64>,
    ) -> io::Result<Self> {
        if !self.offered_by_login()
            || self.inspection.is_some() != inspection.is_some()
            || (catalog == self.commands.generation && inspection == self.inspection)
        {
            return Err(denied());
        }
        let mut next = self.clone();
        next.commands.generation = catalog;
        next.inspection = inspection;
        next.consent = AssistantConsent::AskEveryTime;
        if !next.eligible(Desktop::Personal) {
            return Err(denied());
        }
        Ok(next)
    }

    pub(super) fn eligible(&self, desktop: Desktop) -> bool {
        if self.desktop_access.is_some() {
            let allowed = match desktop {
                Desktop::Disposable => true,
                Desktop::Personal => false,
                #[cfg(feature = "remote-login")]
                Desktop::RemoteOnly => matches!(
                    (self.principal, self.desktop_access),
                    (
                        Principal::HumanDevice(_),
                        Some(DesktopAccess::InputAndFrames)
                    ) | (Principal::ConfinedAgent(_), Some(DesktopAccess::Frames))
                ),
            };
            return allowed
                && self.profile == OperatorProfile::Operator
                && self.consent == AssistantConsent::AskEveryTime
                && self.commands.commands.is_empty()
                && self.inspection.is_none()
                && self.window_access.is_none()
                && validate_control_catalog(&self.commands).is_ok();
        }
        if let Some(access) = self.window_access {
            let allowed = match access {
                WindowAccess::Demo(steps) => {
                    steps.valid()
                        && matches!(desktop, Desktop::Disposable | Desktop::Personal)
                        && matches!(self.principal, Principal::ConfinedAgent(_))
                }
                _ => desktop == Desktop::Disposable,
            };
            return allowed
                && self.profile == OperatorProfile::Isolated
                && self.consent == AssistantConsent::AskEveryTime
                && self.commands.commands.is_empty()
                && self.inspection.is_none()
                && validate_control_catalog(&self.commands).is_ok();
        }
        eligible(
            desktop,
            self.principal,
            self.profile,
            self.consent,
            &self.commands,
            self.inspection.is_some(),
        )
    }
}

#[derive(Clone, Eq, PartialEq)]
pub enum Channel {
    Launch {
        principal: u64,
        namespace: u64,
        launch: u64,
        audience: u64,
    },
    Ssh {
        host_key_sha256: [u8; 32],
        session_id: Vec<u8>,
    },
}

/// Keep the stable part of the approved channel with the enrollment.
/// The launch generation or SSH session ID must still be proven afresh.
#[derive(Clone, Copy, Eq, PartialEq)]
pub enum EnrollmentSource {
    Launch {
        principal: u64,
        namespace: u64,
        audience: u64,
    },
    Ssh([u8; 32]),
}

impl EnrollmentSource {
    pub(super) fn available_to(self, principal: Principal, records: &[Record]) -> bool {
        self.supports(principal)
            && (matches!(self, Self::Ssh(_))
                || !records
                    .iter()
                    .any(|r| r.policy.principal != principal && r.source == self))
    }

    pub(super) fn supports(self, principal: Principal) -> bool {
        match self {
            Self::Ssh(host) => host != [0; 32],
            Self::Launch {
                principal: app,
                namespace,
                audience,
            } => {
                matches!(principal, Principal::ConfinedAgent(_))
                    && app != 0
                    && namespace != 0
                    && audience != 0
            }
        }
    }
}

impl Channel {
    pub(super) fn valid_ssh_id(id: &[u8]) -> bool {
        matches!(id.len(), 32 | 48 | 64) && id.iter().any(|b| *b != 0)
    }

    pub(super) fn source(&self) -> EnrollmentSource {
        match *self {
            Self::Launch {
                principal,
                namespace,
                audience,
                ..
            } => EnrollmentSource::Launch {
                principal,
                namespace,
                audience,
            },
            Self::Ssh {
                host_key_sha256, ..
            } => EnrollmentSource::Ssh(host_key_sha256),
        }
    }
}

#[derive(Clone, Eq, PartialEq)]
pub struct Statement {
    pub purpose: Purpose,
    pub seat: [u8; 32],
    pub session: u64,
    pub attempt: u64,
    pub credential: u64,
    pub lock_epoch: u64,
    pub desktop: Desktop,
    pub policy: Policy,
    pub channel: Channel,
    pub lease_ms: u64,
    pub window: Option<WindowInput>,
}

impl Statement {
    /// The signer and the presenter independently construct their intent.
    /// Neither accepts an invalid credential, launch or lease.
    pub(super) fn valid_personal_request(&self) -> bool {
        self.desktop == Desktop::Personal
            && self.seat != [0; 32]
            && self.session != 0
            && self.credential != 0
            && self.policy.key != [0; 32]
            && self.policy.eligible(Desktop::Personal)
            && self.channel.source().supports(self.policy.principal)
            && !matches!(self.channel, Channel::Launch { launch: 0, .. })
            && match self.purpose {
                Purpose::Enroll => self.credential == self.attempt && self.lease_ms == 0,
                Purpose::Admit => {
                    self.credential < self.attempt
                        && self.lease_ms != 0
                        && Duration::from_millis(self.lease_ms) <= MAX_LEASE
                }
            }
    }

    /// Only policy actions can appear. The canonical catalog carries both
    /// generation and lengths. A peer must reconstruct this from its own
    /// expected scope and channel before it signs.
    pub fn binding(&self) -> io::Result<[u8; 32]> {
        let mut hash = Sha256::new();
        if let Some(access) = self.policy.desktop_access {
            if self.window.is_some() || !self.policy.eligible(self.desktop) {
                return Err(denied());
            }
            match access {
                DesktopAccess::LaunchWitness => hash.update(
                    b"sophia-operator-launch-v1\0launchproof\0/launch-proof\0proof\0confined-x:2\0",
                ),
                DesktopAccess::Capture => hash.update(b"sophia-operator-capture-v1\0"),
                DesktopAccess::Input => hash.update(b"sophia-operator-desktop-v1\0\x01"),
                DesktopAccess::Frames => hash.update(b"sophia-operator-desktop-v1\0\x02"),
                DesktopAccess::InputAndFrames => hash.update(b"sophia-operator-desktop-v1\0\x03"),
            }
        } else if let Some(access) = self.policy.window_access {
            let demo = matches!(access, WindowAccess::Demo(_));
            if !self.policy.eligible(self.desktop)
                || (demo && !matches!(self.channel, Channel::Launch { .. }))
            {
                return Err(denied());
            }
            match access {
                WindowAccess::Demo(steps) => {
                    hash.update(b"sophia-operator-demo-v1\0");
                    hash.update(steps.recipe.bytes());
                    hash.update(steps.size.0.to_le_bytes());
                    hash.update(steps.size.1.to_le_bytes());
                    hash.update(steps.records().as_flattened());
                }
                WindowAccess::CopyFromWindow => hash.update(b"sophia-operator-clipboard-v1\0\x01"),
                WindowAccess::PasteToWindow => hash.update(b"sophia-operator-clipboard-v1\0\x02"),
                WindowAccess::Input => hash.update(b"sophia-operator-window-v1\0"),
                WindowAccess::ReadToggle => hash.update(b"sophia-operator-toggle-v1\0\x01"),
                WindowAccess::ActivateToggle => hash.update(b"sophia-operator-toggle-v1\0\x02"),
            }
            match (self.purpose, self.window) {
                (Purpose::Enroll, None) => (),
                (Purpose::Admit, Some(w)) if w.valid(&self.channel) && w.demo.is_some() == demo => {
                    for n in [
                        w.application_session.get(),
                        w.seat.raw(),
                        w.namespace.raw(),
                        w.driver.raw(),
                        w.driver_namespace.raw(),
                    ] {
                        hash.update(n.to_le_bytes());
                    }
                    hash.update(w.window.name().as_bytes());
                    if let Some(application) = w.demo {
                        if !application.is_valid()
                            || Duration::from_millis(self.lease_ms) > MAX_DEMO_LEASE
                        {
                            return Err(denied());
                        }
                        hash.update(application.raw().to_le_bytes());
                    }
                }
                _ => return Err(denied()),
            }
        } else if self.window.is_some() {
            return Err(denied());
        } else {
            hash.update(b"sophia-operator-v1\0");
        }
        hash.update([match self.purpose {
            Purpose::Enroll => 1,
            Purpose::Admit => 2,
        }]);
        hash.update(self.seat);
        for value in [self.session, self.attempt, self.credential, self.lock_epoch] {
            hash.update(value.to_le_bytes());
        }
        hash.update([match self.desktop {
            Desktop::Disposable => 1,
            Desktop::Personal => 2,
            #[cfg(feature = "remote-login")]
            Desktop::RemoteOnly => 3,
        }]);
        let p = &self.policy;
        let (kind, id) = match p.principal {
            Principal::HumanDevice(id) => (1u8, id),
            Principal::ConfinedAgent(id) => (2, id),
        };
        hash.update([kind]);
        hash.update(id.get().to_le_bytes());
        hash.update(p.key);
        hash.update(p.expires_unix.to_le_bytes());
        hash.update([match p.profile {
            OperatorProfile::Isolated => 1,
            OperatorProfile::Assistant => 2,
            OperatorProfile::Operator => 3,
        }]);
        hash.update([u8::from(
            p.consent == AssistantConsent::AlwaysAllowWhileUnlocked,
        )]);
        hash.update(self.lease_ms.to_le_bytes());
        hash.update(p.inspection.map_or(0, NonZeroU64::get).to_le_bytes());
        match &self.channel {
            Channel::Launch {
                principal,
                namespace,
                launch,
                audience,
            } => {
                hash.update([1]);
                for value in [principal, namespace, launch, audience] {
                    hash.update(value.to_le_bytes());
                }
            }
            Channel::Ssh {
                host_key_sha256,
                session_id,
            } => {
                if !Channel::valid_ssh_id(session_id) || *host_key_sha256 == [0; 32] {
                    return Err(denied());
                }
                hash.update([2]);
                hash.update(host_key_sha256);
                hash.update([session_id.len() as u8]);
                hash.update(session_id);
            }
        }
        hash.update(encode_admin_catalog(&p.commands).map_err(|_| denied())?);
        Ok(hash.finalize().into())
    }
}

pub struct Challenge {
    pub statement: Statement,
    pub nonce: [u8; 32],
}

impl Challenge {
    /// For an independent signer that has checked the destination, channel
    /// and operation against its own request. No private key enters Session.
    pub fn signing_input(&self, expected: &Statement) -> io::Result<(&'static str, Vec<u8>)> {
        if self.statement != *expected {
            return Err(denied());
        }
        Ok((
            namespace(expected.purpose),
            message(expected.purpose, expected.binding()?, self.nonce),
        ))
    }
}
