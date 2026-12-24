//! One nonblocking operator admission at a time on Session's existing
//! Factotum ingress. The trusted owner controls launch/relay custody, the
//! approved policy, and the final decision. No IPC client can call these.
use super::*;
use crate::diagnostics::assistant::Stage as AssistantStage;
use crate::launch_authentication::{LaunchCoordinator, WorkerAuthority};
use sophia_factotum::{
    launch::{
        queue::{Ingress, Ticket},
        wire::{Command, Response},
    },
    operator::{CHALLENGE_MSEC, Proof, Purpose},
};
use sophia_runtime::OperatorCustody;
use std::sync::Arc;
use std::{
    os::fd::OwnedFd,
    time::{SystemTime, UNIX_EPOCH},
};

mod binding;
mod checkpoint;
#[path = "../../tests/support/operator_component.rs"]
mod component;
mod desktop;
mod display;
mod owner;
mod presenter;
#[cfg(any(feature = "operator-trial", feature = "remote-login"))]
pub mod remote;
mod window;
pub use binding::*;
#[cfg(any(feature = "assistant-login", feature = "remote-login"))]
pub use checkpoint::RelayProcess;
#[cfg(feature = "remote-login")]
pub(crate) use checkpoint::RemoteStartup;
#[cfg(feature = "operator-trial")]
pub use checkpoint::enrollment;
#[cfg(any(test, feature = "assistant-signer"))]
pub use checkpoint::{AssistantKey, AssistantSigner};
use checkpoint::{AssistantLink, Exchange};
pub use checkpoint::{
    AssistantLogin, AssistantOwner, AssistantRegistration, CheckpointCustodian, CheckpointScope,
    RelayRegistration, SessionHandoff, SignerControl, SignerInstruction, SignerOutcome,
};
pub(crate) use checkpoint::{AssistantProgram, AssistantSelection};
#[cfg(feature = "assistant-login")]
pub use checkpoint::{
    AssistantStartup, AssistantSupervisor, run_assistant_action, run_assistant_client,
    run_assistant_login,
};
#[cfg(feature = "remote-login")]
pub use checkpoint::{run_remote_agent, run_remote_login, run_remote_manager};
#[cfg(feature = "operator-trial")]
pub(crate) use desktop::LaunchControl;
pub use desktop::{DesktopControl, DesktopGrant, DesktopStreams};
pub(crate) use display::OperatorDisplay;
pub use owner::OwnerEvent;
#[cfg(feature = "operator-trial")]
pub(crate) use owner::Reply as TrialDecision;
pub use presenter::{OwnerPresenter, OwnerReview, OwnerStartup};
pub use window::{Clipboard, Toggle, WindowGrant, WindowInput};

const MAX_ENROLLED: usize = 16;
const MAX_RETIRED: usize = 256;
const MAX_TRANSPORTS: usize = 4096;

#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub(crate) enum RequestKey {
    Assistant = 0x247,
    ScrollLock = 70,
    F9 = 67,
}

enum Origin {
    /// Live registration selected by Session, never by the child.
    Protected(WorkerAuthority),
    /// Only the restricted relay can supply these transport facts. Each
    /// authenticated SSH transport can carry a single admission.
    Relay {
        custody: Arc<OperatorCustody>,
        purpose: Option<Purpose>,
        authenticated_key: [u8; 32],
        host_key_sha256: [u8; 32],
        session_id: Vec<u8>,
    },
}

pub struct Peer {
    pidfd: OwnedFd,
    origin: Origin,
}

impl Peer {
    /// Trusted transport observations only. Never populate these from
    /// connection metadata in the operator's request.
    /// The relay closes its end of the idle watch as soon as this SSH
    /// transport or designated channel ends, even if the relay stays up.
    pub fn relay(
        pidfd: OwnedFd,
        watch: UnixStream,
        authenticated_key: [u8; 32],
        host_key_sha256: [u8; 32],
        session_id: Vec<u8>,
    ) -> Self {
        Self::from_relay(
            pidfd,
            watch,
            None,
            authenticated_key,
            host_key_sha256,
            session_id,
        )
    }

    fn from_relay(
        pidfd: OwnedFd,
        watch: UnixStream,
        purpose: Option<Purpose>,
        authenticated_key: [u8; 32],
        host_key_sha256: [u8; 32],
        session_id: Vec<u8>,
    ) -> Self {
        Self {
            pidfd,
            origin: Origin::Relay {
                custody: Arc::new(OperatorCustody::Relay(watch)),
                purpose,
                authenticated_key,
                host_key_sha256,
                session_id,
            },
        }
    }

    fn custody(&self) -> Arc<OperatorCustody> {
        match &self.origin {
            Origin::Protected(worker) => {
                let (custody, active) = worker.operator_custody();
                Arc::new(OperatorCustody::Protected(custody, active))
            }
            Origin::Relay { custody, .. } => Arc::clone(custody),
        }
    }

    fn live(&self, ingress: &Ingress) -> bool {
        OperatorCommands::check_peer(&self.pidfd).is_ok()
            && match &self.origin {
                Origin::Protected(worker) => worker.operator_launch(ingress).is_some(),
                Origin::Relay { custody, .. } => custody.live(),
            }
    }
}

pub enum Request {
    Enroll(Policy),
    Admit {
        principal: Principal,
        lease_ms: u64,
    },
    Drive {
        principal: Principal,
        lease_ms: u64,
        window: WindowInput,
    },
}

pub enum Progress {
    Challenge(Challenge),
    /// A trusted prompt must display the exact verified statement.
    Verified(Statement),
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub enum Decision {
    ConfirmEnrollment,
    ApproveOnce,
    InvokeStandingAssistant,
}

/// Session-owned request to display the activity indicator. It carries
/// neither a grant nor an endpoint. Retain it until the display retires.
#[must_use]
pub struct Indicator {
    statement: Statement,
    visible: std::sync::OnceLock<sophia_runtime::OperatorVisibility>,
}

impl Indicator {
    pub fn statement(&self) -> &Statement {
        &self.statement
    }

    /// For an out-of-process presenter, bind its idle channel immediately
    /// after presentation and before handing either stream to the client.
    pub fn watch(&self, channel: std::os::unix::net::UnixStream) -> io::Result<()> {
        self.visible.get().ok_or_else(denied)?.watch(channel)
    }
}

struct Record {
    policy: Policy,
    source: EnrollmentSource,
    generation: u64,
    expires: Instant,
}

enum State {
    Beginning(Ticket),
    Challenged,
    Verifying(Ticket),
    Verified,
    AwaitingIndicator,
}

struct Pending {
    exchange: Option<Box<Exchange>>,
    reply: Option<owner::Reply>,
    indicator: Option<Box<Indicator>>,
    state: State,
    notice: Option<sophia_backend_live::LiveSessionNotice>,
    coverage: Option<sophia_backend_live::SessionNoticeCoverage>,
    statement: Statement,
    binding: [u8; 32],
    peer: Peer,
    deadline: Instant,
    expires: Instant,
}

struct Holder {
    peer: Peer,
    lock_epoch: u64,
    expires_unix: u64,
}

pub struct AuthenticatedSeat {
    assistant_principal: Option<Principal>,
    button: Option<owner::Button>,
    signers: Vec<AssistantLink>,
    console: Option<owner::Console>,
    started: bool,
    grants: OperatorSeat,
    pub(crate) command_budget: Option<u8>,
    seat: [u8; 32],
    session: u64,
    ingress: Ingress,
    last: u64,
    records: Vec<Record>,
    retired: Vec<([u8; 32], Principal)>,
    transports: Vec<Vec<u8>>,
    pending: Option<Pending>,
    holder: Option<Holder>,
    #[cfg(feature = "operator-trial")]
    pub(crate) trial_cut: Option<AssistantStage>,
    /// Observation only: why a local review ended without approval.
    #[cfg(feature = "operator-trial")]
    pub(crate) trial_review: Option<AssistantStage>,
    checkpoint: Option<std::fs::File>,
    local_review: bool,
    owner_keyboard_node: Option<std::fs::File>,
    return_receipt: Option<UnixStream>,
}

fn remaining(expires_unix: u64) -> io::Result<Duration> {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| denied())?;
    Duration::from_secs(expires_unix)
        .checked_sub(now)
        .filter(|d| !d.is_zero())
        .ok_or_else(denied)
}

impl AuthenticatedSeat {
    pub(crate) fn admission_pending(&self) -> bool {
        self.pending.is_some()
    }

    pub(crate) fn is_disposable(&self) -> bool {
        self.grants.desktop == Desktop::Disposable
    }

    pub fn new(desktop: Desktop, launches: &LaunchCoordinator) -> io::Result<Self> {
        let (session, ingress) = launches.operator_connection().ok_or_else(denied)?;
        let mut seat = [0; 32];
        if rustix::rand::getrandom(&mut seat, rustix::rand::GetRandomFlags::NONBLOCK)? != seat.len()
        {
            return Err(denied());
        }
        Ok(Self {
            assistant_principal: None,
            button: None,
            signers: Vec::new(),
            console: None,
            started: false,
            grants: OperatorSeat::new(desktop),
            command_budget: None,
            seat,
            session,
            ingress,
            last: 0,
            records: Vec::new(),
            retired: Vec::new(),
            transports: Vec::new(),
            pending: None,
            holder: None,
            #[cfg(feature = "operator-trial")]
            trial_cut: None,
            #[cfg(feature = "operator-trial")]
            trial_review: None,
            checkpoint: None,
            local_review: desktop == Desktop::Personal,
            owner_keyboard_node: None,
            return_receipt: None,
        })
    }

    pub fn protected_peer(&self, worker: WorkerAuthority) -> io::Result<Peer> {
        worker.operator_launch(&self.ingress).ok_or_else(denied)?;
        Ok(Peer {
            pidfd: worker.operator_custody().0.try_clone_peer()?,
            origin: Origin::Protected(worker),
        })
    }

    fn record(&self, principal: Principal) -> Option<&Record> {
        self.records
            .iter()
            .find(|r| r.policy.principal == principal)
    }

    fn launch_channel(&self, worker: &WorkerAuthority) -> io::Result<Channel> {
        let (id, audience) = worker.operator_launch(&self.ingress).ok_or_else(denied)?;
        Ok(Channel::Launch {
            principal: id.principal,
            namespace: id.namespace,
            launch: id.launch,
            audience,
        })
    }

    fn channel(&mut self, peer: &Peer, key: [u8; 32], purpose: Purpose) -> io::Result<Channel> {
        match &peer.origin {
            Origin::Protected(worker) => self.launch_channel(worker),
            Origin::Relay {
                purpose: requested,
                authenticated_key,
                host_key_sha256,
                session_id,
                ..
            } => {
                if requested.is_some_and(|p| p != purpose)
                    || key != *authenticated_key
                    || !Channel::valid_ssh_id(session_id)
                    || self.transports.len() >= MAX_TRANSPORTS
                    || self.transports.contains(session_id)
                {
                    return Err(denied());
                }
                self.transports.push(session_id.clone());
                Ok(Channel::Ssh {
                    host_key_sha256: *host_key_sha256,
                    session_id: session_id.clone(),
                })
            }
        }
    }

    /// Reserve one invocation. A failed rotation never changes an enrollment.
    pub fn begin(
        &mut self,
        request: Request,
        peer: Peer,
        lock: &SessionLockState,
        catalog: &ControlCatalog,
    ) -> io::Result<()> {
        #[cfg(feature = "remote-login")]
        if self.grants.desktop == Desktop::RemoteOnly {
            return Err(denied());
        }
        if self.grants.desktop == Desktop::Personal
            && self.return_receipt.is_some()
            && matches!(peer.origin, Origin::Protected(_))
        {
            return Err(denied());
        }
        self.reserve(request, peer, lock, catalog, None)
    }

    /// Use only the private rendezvous accepted from the supervised agent.
    /// poll drives both ends without exporting the challenge to the host.
    pub fn begin_assistant(
        &mut self,
        request: Request,
        worker: WorkerAuthority,
        wire: &UnixStream,
        lock: &SessionLockState,
        catalog: &ControlCatalog,
    ) -> io::Result<()> {
        if self.grants.desktop != Desktop::Personal
            || self.return_receipt.is_none()
            || !worker.operator_connector(wire)
        {
            return Err(denied());
        }
        self.reserve(
            request,
            self.protected_peer(worker)?,
            lock,
            catalog,
            Some(wire),
        )
    }

    fn reserve(
        &mut self,
        request: Request,
        peer: Peer,
        lock: &SessionLockState,
        catalog: &ControlCatalog,
        wire: Option<&UnixStream>,
    ) -> io::Result<()> {
        self.observe(lock, catalog.generation);
        if lock.holds_input()
            || self.console.as_mut().is_some_and(|c| {
                !c.ready_for_attempt() || (self.local_review && c.keyboards.is_empty())
            })
            || self.pending.is_some()
            || self.holder.is_some()
            || !peer.live(&self.ingress)
            || validate_control_catalog(catalog).is_err()
        {
            return Err(denied());
        }
        let now = Instant::now();
        let attempt = self.last.checked_add(1).ok_or_else(denied)?;
        let window = match &request {
            Request::Drive { window, .. } => Some(*window),
            _ => None,
        };
        let (purpose, policy, credential, expires, lease_ms) = match request {
            Request::Enroll(p) => {
                let existing = self.record(p.principal);
                if p.key == [0; 32]
                    || (existing.is_none() && self.records.len() == MAX_ENROLLED)
                    || self.retired.iter().any(|(key, id)| {
                        *key == p.key || (*id == p.principal && existing.is_none())
                    })
                    || !p.eligible(self.grants.desktop)
                {
                    return Err(denied());
                }
                let lifetime = remaining(p.expires_unix)?;
                let expires = if let Some(r) = self.records.iter().find(|r| r.policy.key == p.key) {
                    // Reapproving scope never transfers or renews the key.
                    if r.policy.principal != p.principal
                        || r.policy.expires_unix != p.expires_unix
                        || now >= r.expires
                    {
                        return Err(denied());
                    }
                    r.expires
                } else {
                    // Reserve room to revoke every live key even when full.
                    if self.retired.len() + self.records.len() >= MAX_RETIRED {
                        return Err(denied());
                    }
                    now.checked_add(lifetime).ok_or_else(denied)?
                };
                (Purpose::Enroll, p, attempt, expires, 0)
            }
            Request::Admit {
                principal,
                lease_ms,
            }
            | Request::Drive {
                principal,
                lease_ms,
                ..
            } => {
                let r = self.record(principal).ok_or_else(denied)?;
                if r.policy.window_access.is_some() != window.is_some()
                    || lease_ms == 0
                    || Duration::from_millis(lease_ms) > MAX_LEASE
                    || now >= r.expires
                    || remaining(r.policy.expires_unix).is_err()
                {
                    return Err(denied());
                }
                (
                    Purpose::Admit,
                    r.policy.clone(),
                    r.generation,
                    r.expires,
                    lease_ms,
                )
            }
        };
        if !current(&policy.commands, catalog) {
            return Err(denied());
        }
        let channel = self.channel(&peer, policy.key, purpose)?;
        let source = channel.source();
        // A new source needs explicit enrollment with a replacement key.
        // The same key cannot carry approval to a different host or launch.
        if !source.available_to(policy.principal, &self.records)
            || self
                .record(policy.principal)
                .is_some_and(|r| r.policy.key == policy.key && r.source != source)
        {
            return Err(denied());
        }
        let statement = Statement {
            window,
            purpose,
            seat: self.seat,
            session: self.session,
            attempt,
            credential,
            lock_epoch: lock.last_lock_epoch(),
            desktop: self.grants.desktop,
            policy,
            channel,
            lease_ms,
        };
        let binding = statement.binding()?;
        let exchange = wire
            .map(|wire| Exchange::new(&mut self.signers, wire, &statement))
            .transpose()?;
        let deadline = expires.min(now + Duration::from_millis(CHALLENGE_MSEC));
        let Ok(ticket) = self.ingress.submit(
            Command::OperatorBegin {
                purpose,
                binding,
                key: statement.policy.key,
            },
            now,
            deadline,
        ) else {
            if let Some(exchange) = exchange {
                self.signers.push(exchange.signer);
            }
            return Err(denied());
        };
        self.started = true;
        self.last = attempt;
        self.pending = Some(Pending {
            exchange,
            reply: None,
            indicator: None,
            state: State::Beginning(ticket),
            notice: None,
            coverage: None,
            statement,
            binding,
            peer,
            deadline,
            expires,
        });
        Ok(())
    }

    /// Every challenge and prompt result names the exact attempt it answers.
    pub fn submit_proof(&mut self, attempt: u64, armor: &[u8]) -> io::Result<()> {
        let p = self.pending.as_mut().ok_or_else(denied)?;
        if p.exchange.is_some()
            || p.statement.attempt != attempt
            || !matches!(p.state, State::Challenged)
        {
            return Err(denied());
        }
        self.verify_proof(Proof::new(armor))
    }

    fn verify_proof(&mut self, proof: Option<Proof>) -> io::Result<()> {
        let p = self.pending.as_mut().ok_or_else(denied)?;
        let ticket = proof.and_then(|proof| {
            self.ingress
                .submit(
                    Command::OperatorVerify {
                        binding: p.binding,
                        proof,
                    },
                    Instant::now(),
                    p.deadline,
                )
                .ok()
        });
        let Some(ticket) = ticket else {
            self.cancel();
            return Err(denied());
        };
        p.state = State::Verifying(ticket);
        Ok(())
    }

    pub fn poll(
        &mut self,
        lock: &SessionLockState,
        catalog: &ControlCatalog,
    ) -> io::Result<Option<Progress>> {
        self.observe(lock, catalog.generation);
        let p = self.pending.as_mut().ok_or_else(denied)?;
        let result = match &mut p.state {
            State::Beginning(t) | State::Verifying(t) => t.take(Instant::now()),
            State::Challenged => {
                let Some(exchange) = &mut p.exchange else {
                    return Ok(None);
                };
                match exchange.poll() {
                    Ok(None) => return Ok(None),
                    Ok(Some(proof)) => self.verify_proof(Some(proof))?,
                    Err(error) => {
                        self.cancel();
                        return Err(error);
                    }
                }
                return Ok(None);
            }
            _ => return Ok(None),
        };
        match result {
            Ok(None) => Ok(None),
            Ok(Some(Response::Challenge(nonce))) if matches!(p.state, State::Beginning(_)) => {
                p.state = State::Challenged;
                if let Some(exchange) = &mut p.exchange {
                    if let Err(error) = exchange.start(&p.statement, p.binding, nonce.0) {
                        self.cancel();
                        return Err(error);
                    }
                    return Ok(None);
                }
                Ok(Some(Progress::Challenge(Challenge {
                    statement: p.statement.clone(),
                    nonce: nonce.0,
                })))
            }
            Ok(Some(Response::Done)) if matches!(p.state, State::Verifying(_)) => {
                if p.statement.purpose == Purpose::Admit
                    && let Some(exchange) = p.exchange.take()
                {
                    self.signers.push(exchange.signer);
                }
                p.state = State::Verified;
                Ok(Some(Progress::Verified(p.statement.clone())))
            }
            _ => {
                self.cancel();
                Err(denied())
            }
        }
    }

    /// The trusted owner returns the exact review it approved. Enrollment
    /// finishes here. Even a standing invocation must first show activity.
    fn finish_review(
        &mut self,
        approved: &Statement,
        decision: Decision,
        lock: &SessionLockState,
        catalog: &ControlCatalog,
    ) -> io::Result<Option<Indicator>> {
        self.observe(lock, catalog.generation);
        let p = self.pending.as_ref().ok_or_else(denied)?;
        if !matches!(p.state, State::Verified) || p.statement != *approved {
            return Err(denied());
        }
        let policy = &p.statement.policy;
        if !current(&policy.commands, catalog) || validate_control_catalog(catalog).is_err() {
            self.cancel();
            return Err(denied());
        }
        if approved.purpose == Purpose::Enroll {
            if decision != Decision::ConfirmEnrollment {
                self.cancel();
                return Err(denied());
            }
            if let Some(exchange) = &p.exchange {
                exchange.settle(approved.attempt, true)?;
            }
            let p = self.pending.take().ok_or_else(denied)?;
            if let Some(exchange) = p.exchange {
                self.signers.push(exchange.signer);
            }
            let policy = &p.statement.policy;
            self.clear_record(policy.principal, Some(policy.key));
            self.records.push(Record {
                policy: p.statement.policy,
                source: p.statement.channel.source(),
                generation: approved.credential,
                expires: p.expires,
            });
            return Ok(None);
        }
        let mut p = self.pending.take().ok_or_else(denied)?;
        let policy = &p.statement.policy;
        let record = self.record(policy.principal).ok_or_else(denied)?;
        if decision == Decision::ConfirmEnrollment
            || record.generation != approved.credential
            || record.policy != *policy
            || (decision == Decision::InvokeStandingAssistant
                && policy.consent != AssistantConsent::AlwaysAllowWhileUnlocked)
        {
            return Err(denied());
        }
        p.state = State::AwaitingIndicator;
        p.reply = None;
        p.notice = None;
        p.coverage = None;
        self.pending = Some(p);
        Ok(Some(Indicator {
            statement: approved.clone(),
            visible: std::sync::OnceLock::new(),
        }))
    }

    /// Only the protected presenter can report visibility. Recheck custody,
    /// policy and time after the display delay, before creating any stream.
    fn issue_streams(
        &mut self,
        indicator: &Indicator,
        inspection: Option<OperatorInspectionSource>,
        lock: &SessionLockState,
        catalog: &ControlCatalog,
    ) -> io::Result<OperatorStreams> {
        self.observe(lock, catalog.generation);
        let approved = indicator.statement();
        let p = self.pending.as_ref().ok_or_else(denied)?;
        if !matches!(p.state, State::AwaitingIndicator) || p.statement != *approved {
            return Err(denied());
        }
        let p = self.pending.take().ok_or_else(denied)?;
        let policy = p.statement.policy;
        let record = self.record(policy.principal).ok_or_else(denied)?;
        if record.generation != approved.credential
            || record.policy != policy
            || !current(&policy.commands, catalog)
            || validate_control_catalog(catalog).is_err()
            || inspection
                .as_ref()
                .map(OperatorInspectionSource::generation)
                != policy.inspection.map(NonZeroU64::get)
        {
            return Err(denied());
        }
        let ttl = Duration::from_millis(approved.lease_ms);
        let cutoff = p
            .expires
            .min(Instant::now() + remaining(policy.expires_unix)?.min(ttl));
        let custody = p.peer.custody();
        let streams = if approved.window.is_some() || policy.desktop_access.is_some() {
            self.issue_control(indicator, &p.peer, custody, cutoff)?
        } else {
            self.grants.replace_policy(vec![Enrollment {
                principal: policy.principal,
                profile: policy.profile,
                assistant_consent: policy.consent,
                commands: policy.commands,
                inspection,
                peer: p.peer.pidfd.try_clone()?,
            }])?;
            let streams = self.grants.issue(
                policy.principal,
                lock,
                catalog,
                ttl,
                Some(policy.profile),
                Some(cutoff),
            )?;
            // A combined view shares the command lease. Install both fences
            // before handing out either descriptor.
            let grant = self.grants.active.as_ref().ok_or_else(denied)?;
            let visibility = match (&grant.commands, &grant.inspection) {
                (Some(commands), _) => commands.visibility(),
                (_, Some(view)) => view.visibility(),
                _ => return Err(denied()),
            };
            indicator.visible.set(visibility).map_err(|_| denied())?;
            let bound = match (&grant.commands, &grant.inspection) {
                (Some(commands), _) => commands.bind_custody(custody),
                (_, Some(view)) => view.bind_custody(custody),
                _ => Err(denied()),
            };
            if let Err(error) = bound {
                self.interrupt();
                return Err(error);
            }
            streams
        };
        #[cfg(feature = "operator-trial")]
        {
            self.trial_cut = None;
        }
        self.holder = Some(Holder {
            peer: p.peer,
            lock_epoch: approved.lock_epoch,
            expires_unix: policy.expires_unix,
        });
        Ok(streams)
    }

    /// A late loss report from an earlier display cannot end its successor.
    pub fn indicator_lost(&mut self, indicator: &Indicator) {
        if indicator.statement.seat == self.seat && indicator.statement.attempt == self.last {
            self.interrupt();
        }
    }

    /// Explicit local stop withdraws the named principal's standing consent
    /// as well as ending pending work. Other enrollments are unchanged.
    pub(crate) fn stop_current(&mut self) -> bool {
        let Some(principal) = self
            .pending
            .as_ref()
            .map(|p| p.statement.policy.principal)
            .or_else(|| self.grants.active.as_ref().map(|g| g.identity.principal))
        else {
            return false;
        };
        self.stop(principal);
        true
    }

    fn clear_record(&mut self, principal: Principal, keep_key: Option<[u8; 32]>) {
        if let Some(i) = self
            .records
            .iter()
            .position(|r| r.policy.principal == principal)
        {
            let old = self.records.swap_remove(i);
            if Some(old.policy.key) != keep_key {
                self.retired.push((old.policy.key, principal));
            }
        }
    }

    /// Withdraw even when idle. Other principals retain their approvals.
    pub fn stop(&mut self, principal: Principal) {
        if let Some(r) = self
            .records
            .iter_mut()
            .find(|r| r.policy.principal == principal)
        {
            let standing = r.policy.consent == AssistantConsent::AlwaysAllowWhileUnlocked;
            r.policy.consent = AssistantConsent::AskEveryTime;
            if standing {
                self.report_assistant(AssistantStage::Withdrawn);
            }
        }
        if self
            .pending
            .as_ref()
            .is_some_and(|p| p.statement.policy.principal == principal)
        {
            self.cancel();
        }
        if self
            .grants
            .active
            .as_ref()
            .is_some_and(|g| g.identity.principal == principal)
        {
            self.interrupt();
        }
    }

    pub fn remove(&mut self, principal: Principal) {
        self.stop(principal);
        self.clear_record(principal, None);
    }

    pub fn cancel(&mut self) {
        let Some(p) = self.pending.take() else { return };
        #[cfg(feature = "operator-trial")]
        if Instant::now() >= p.deadline {
            self.trial_review.get_or_insert(AssistantStage::Expired);
        }
        self.report_assistant(if Instant::now() >= p.deadline {
            AssistantStage::Expired
        } else {
            AssistantStage::Cancelled
        });
        if let Some(exchange) = p.exchange {
            if matches!(p.state, State::Beginning(_))
                || (matches!(p.state, State::Verified)
                    && exchange.settle(p.statement.attempt, false).is_ok())
            {
                self.signers.push(exchange.signer);
            } else {
                exchange.cancel();
            }
        }
        if p.statement.desktop == Desktop::Personal
            && let Some(console) = &mut self.console
            && let Some(reply) = p.reply
        {
            // The button presenter answers immediately, before the local
            // gesture. Drain only the exact reply it could have sent.
            let expected = if self.button.is_none() {
                b'D'
            } else if matches!(p.state, State::AwaitingIndicator) {
                b'V'
            } else if p.statement.purpose == Purpose::Enroll {
                b'E'
            } else if p.statement.policy.consent == AssistantConsent::AlwaysAllowWhileUnlocked {
                b'S'
            } else {
                b'A'
            };
            console.abandon(reply, expected);
        }
        if matches!(p.state, State::Challenged | State::Verifying(_)) {
            // A discarded result cannot authorize anything. Factotum expires
            // the challenge even if the bounded cancellation queue is full.
            let now = Instant::now();
            let _ = self.ingress.submit(
                Command::OperatorCancel { binding: p.binding },
                now,
                now + Duration::from_secs(1),
            );
        }
    }

    pub fn interrupt(&mut self) {
        self.interrupt_with(AssistantStage::Cancelled);
    }

    pub(crate) fn interrupt_with(&mut self, reason: AssistantStage) {
        #[cfg(feature = "operator-trial")]
        if self.holder.is_some() && matches!(reason, AssistantStage::SeatChanged) {
            self.trial_cut = Some(AssistantStage::SeatChanged);
        }
        self.cancel_button(reason);
        self.interrupt_access();
    }

    fn interrupt_access(&mut self) {
        self.cancel();
        let held = self.holder.take().is_some();
        self.grants.interrupt();
        self.grants.enrolled.clear();
        if held {
            self.report_assistant(AssistantStage::GrantEnded);
        }
    }

    pub fn observe(&mut self, lock: &SessionLockState, generation: u64) {
        self.grants.observe(lock, generation);
        let epoch = lock.last_lock_epoch();
        if !self.ingress.is_open() {
            self.interrupt_with(AssistantStage::AuthorityUnavailable);
        } else if lock.holds_input() {
            self.interrupt_with(AssistantStage::SeatChanged);
        } else if self.pending.as_ref().is_some_and(|p| {
            p.statement.lock_epoch != epoch
                || self
                    .console
                    .as_ref()
                    .is_some_and(|c| !c.live() || (p.reply.is_none() && !owner::quiet(&c.channel)))
                || p.coverage.as_ref().is_some_and(|c| c.lost())
                || p.statement.policy.commands.generation != generation
                || Instant::now() >= p.deadline
                || !p.peer.live(&self.ingress)
                || remaining(p.statement.policy.expires_unix).is_err()
        }) || self.holder.as_ref().is_some_and(|h| {
            h.lock_epoch != epoch
                || self.grants.active.is_none()
                || !h.peer.live(&self.ingress)
                || remaining(h.expires_unix).is_err()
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
        let ticket = self.grants.try_request(lock, generation)?;
        self.report_assistant(AssistantStage::CommandReceived);
        if let Some(left) = &mut self.command_budget {
            // Spend before dispatch. An uncertain outcome cannot authorize a retry.
            let Some(next) = left.checked_sub(1) else {
                self.interrupt();
                return None;
            };
            *left = next;
        }
        Some(ticket)
    }

    pub fn set_owner_wake(&self, notifier: sophia_wake::Notifier) {
        self.grants.set_owner_wake(notifier);
    }
}

impl Drop for AuthenticatedSeat {
    fn drop(&mut self) {
        self.interrupt();
    }
}
