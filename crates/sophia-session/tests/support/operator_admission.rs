//! Real shared Factotum control and disposable test signers. Most relay
//! observations are supplied. The SSH and protected relay tests use transports.
use super::lock_provider_factotum::Fixture;
#[path = "operator_agent_io.rs"]
mod agent_io;
#[path = "operator_demo.rs"]
mod demo;
#[cfg(feature = "operator-trial")]
#[path = "operator_enrollment.rs"]
mod enrollment;
#[path = "operator_inspection.rs"]
mod inspection;
#[path = "operator_owner.rs"]
mod owner;
#[path = "operator_presentation.rs"]
mod presentation;
#[path = "operator_presenter.rs"]
mod presenter;
#[path = "operator_presenter_wire.rs"]
mod presenter_wire;
use crate::live_session::operator_trial_display::TrialDisplay;
#[cfg(feature = "operator-trial")]
#[path = "operator_remote_agent.rs"]
mod remote_agent;
#[cfg(feature = "operator-trial")]
#[path = "operator_remote.rs"]
mod remote_holder;
#[path = "operator_restart.rs"]
mod restart;
#[path = "operator_scope.rs"]
mod scope;
#[path = "operator_selection.rs"]
mod selection;
#[path = "operator_signer.rs"]
mod signer;
#[path = "operator_signer_storage.rs"]
mod signer_storage;
#[path = "operator_ssh.rs"]
mod ssh;
#[path = "operator_status.rs"]
mod status;
use crate::launch_authentication::LaunchPolicy;
use crate::{operator::*, session_lock::*};
use sophia_protocol::{ControlCatalog, ControlCommand, ControlOwner};
use sophia_runtime::{AdminClient, OperatorProfile, inspection::OperatorInspectionSource};
use ssh_key::{
    HashAlg, LineEnding, PrivateKey, SshSig,
    private::{Ed25519Keypair, KeypairData},
};
use std::{
    cell::Cell,
    io,
    num::NonZeroU64,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

pub(super) struct Signer {
    seed: u8,
    visible: Cell<Option<Indicator>>,
    enrolled: Cell<bool>,
    connection: Cell<u64>,
    relays: std::cell::RefCell<Vec<std::os::unix::net::UnixStream>>,
}

impl Signer {
    pub(super) fn new(seed: u8) -> Self {
        Self {
            seed,
            visible: Cell::new(None),
            enrolled: Cell::new(false),
            connection: Cell::new(0),
            relays: Default::default(),
        }
    }

    pub(super) fn principal(&self) -> Principal {
        Principal::ConfinedAgent(NonZeroU64::new(u64::from(self.seed)).unwrap())
    }

    pub(super) fn key(&self) -> Ed25519Keypair {
        Ed25519Keypair::from_seed(&[self.seed; 32])
    }

    pub(super) fn sign(&self, challenge: &Challenge) -> Vec<u8> {
        let key = PrivateKey::new(KeypairData::Ed25519(self.key()), "").unwrap();
        let (name, bytes) = challenge.signing_input(&challenge.statement).unwrap();
        SshSig::sign(&key, name, HashAlg::Sha512, &bytes)
            .unwrap()
            .to_pem(LineEnding::LF)
            .unwrap()
            .into_bytes()
    }

    pub(super) fn peer(&self) -> Peer {
        self.relay_on([3; 32])
    }

    fn disconnect(&self) {
        // A parallel test can fork with a copy of the descriptor before exec.
        let relay = self.relays.borrow_mut().pop().unwrap();
        relay.shutdown(std::net::Shutdown::Both).unwrap();
    }

    fn relay_on(&self, host: [u8; 32]) -> Peer {
        let serial = self.connection.get() + 1;
        self.connection.set(serial);
        let mut session_id = vec![self.seed; 32];
        session_id[..8].copy_from_slice(&serial.to_le_bytes());
        let (relay, watch) = std::os::unix::net::UnixStream::pair().unwrap();
        self.relays.borrow_mut().push(relay);
        Peer::relay(
            rustix::process::pidfd_open(
                rustix::process::getpid(),
                rustix::process::PidfdFlags::empty(),
            )
            .unwrap(),
            watch,
            self.key().public.0,
            host,
            session_id,
        )
    }

    pub(super) fn policy(&self, commands: ControlCatalog) -> Policy {
        Policy {
            principal: self.principal(),
            key: self.key().public.0,
            expires_unix: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_secs()
                + 3600,
            profile: OperatorProfile::Assistant,
            consent: AssistantConsent::AlwaysAllowWhileUnlocked,
            commands,
            inspection: None,
            window_access: None,
            desktop_access: None,
        }
    }

    pub(super) fn prove(
        &self,
        seat: &mut AuthenticatedSeat,
        request: Request,
        lock: &SessionLockState,
        catalog: &ControlCatalog,
    ) -> Statement {
        seat.begin(request, self.peer(), lock, catalog).unwrap();
        let challenge = challenge(seat, lock, catalog);
        assert!(challenge.statement.policy.key == self.key().public.0);
        seat.submit_proof(challenge.statement.attempt, &self.sign(&challenge))
            .unwrap();
        let Progress::Verified(s) = progress(seat, lock, catalog).unwrap() else {
            panic!("missing verdict")
        };
        assert!(s == challenge.statement);
        s
    }

    fn enroll(
        &self,
        seat: &mut AuthenticatedSeat,
        policy: Policy,
        lock: &SessionLockState,
        catalog: &ControlCatalog,
    ) {
        let s = self.prove(seat, Request::Enroll(policy), lock, catalog);
        assert!(
            seat.settle(&s, Decision::ConfirmEnrollment, lock, catalog)
                .unwrap()
                .is_none()
        );
        assert!(
            seat.settle(&s, Decision::ConfirmEnrollment, lock, catalog)
                .is_err()
        );
    }

    pub(super) fn request(&self) -> Request {
        Request::Admit {
            principal: self.principal(),
            lease_ms: 10_000,
        }
    }

    pub(super) fn isolated_grant(
        &self,
        seat: &mut AuthenticatedSeat,
        lock: &SessionLockState,
        catalog: &ControlCatalog,
        scope: ControlCatalog,
        inspection: Option<OperatorInspectionSource>,
    ) -> OperatorStreams {
        if !self.enrolled.replace(true) {
            let mut p = self.policy(scope);
            p.profile = OperatorProfile::Isolated;
            p.consent = AssistantConsent::AskEveryTime;
            p.inspection = inspection
                .as_ref()
                .and_then(|src| NonZeroU64::new(src.generation()));
            self.enroll(seat, p, lock, catalog);
        }
        let s = self.prove(seat, self.request(), lock, catalog);
        let indicator = seat
            .settle(&s, Decision::ApproveOnce, lock, catalog)
            .unwrap()
            .unwrap();
        let streams = seat
            .presented(&indicator, inspection, lock, catalog)
            .unwrap();
        self.visible.set(Some(indicator));
        streams
    }
}

fn progress(
    seat: &mut AuthenticatedSeat,
    lock: &SessionLockState,
    catalog: &ControlCatalog,
) -> io::Result<Progress> {
    let deadline = Instant::now() + Duration::from_secs(4);
    loop {
        if let Some(p) = seat.poll(lock, catalog)? {
            return Ok(p);
        }
        assert!(Instant::now() < deadline, "Factotum admission deadline");
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn challenge(
    seat: &mut AuthenticatedSeat,
    lock: &SessionLockState,
    catalog: &ControlCatalog,
) -> Challenge {
    let Progress::Challenge(c) = progress(seat, lock, catalog).unwrap() else {
        panic!("missing challenge")
    };
    c
}

fn fixture() -> (Fixture, AuthenticatedSeat, SessionLockState, ControlCatalog) {
    let f = Fixture::new();
    let seat = AuthenticatedSeat::new(Desktop::Personal, &f.coordinator).unwrap();
    let catalog = ControlCatalog {
        generation: 5,
        commands: vec![ControlCommand {
            owner: ControlOwner::Policy,
            name: "focus next".into(),
        }],
    };
    (f, seat, SessionLockState::new(), catalog)
}

#[cfg(feature = "operator-trial")]
#[test]
fn disposable_command_budget_stops_the_first_unapproved_request() {
    use sophia_protocol::ControlOutcome;
    for budget in [0, 1, 8] {
        let f = Fixture::new();
        let mut seat = AuthenticatedSeat::new(Desktop::Disposable, &f.coordinator).unwrap();
        seat.command_budget = Some(budget);
        let lock = SessionLockState::new();
        let catalog = restart::catalog();
        let signer = Signer::new(42);
        let streams = signer.isolated_grant(&mut seat, &lock, &catalog, catalog.clone(), None);
        assert!(streams.inspection.is_none());
        let mut client = AdminClient::over(streams.commands.unwrap()).unwrap();
        assert_eq!(client.commands().unwrap(), catalog);
        let command = catalog.commands[0].clone();
        let child = std::thread::spawn(move || {
            for _ in 0..budget {
                assert_eq!(
                    client.invoke(command.clone()).unwrap().1,
                    ControlOutcome::Committed
                );
            }
            let extra = client.invoke(command);
            assert!(extra.is_err() || extra.unwrap().1 == ControlOutcome::Denied);
            assert!(client.commands().is_err());
        });
        let deadline = Instant::now() + Duration::from_secs(4);
        let mut submitted = 0;
        while !child.is_finished() {
            assert!(Instant::now() < deadline);
            if let Some(ticket) = seat.try_request(&lock, catalog.generation) {
                assert!(submitted < budget);
                while !ticket.claim() {
                    assert!(Instant::now() < deadline);
                    std::thread::sleep(Duration::from_millis(1));
                }
                assert!(ticket.commit_operator(catalog.generation, || ControlOutcome::Committed));
                submitted += 1;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        child.join().unwrap();
        assert_eq!(submitted, budget);
        assert!(!seat.needs_notice());
    }
}

#[test]
fn disjoint_principals_fresh_proof_and_withdrawal_even_while_idle() {
    let (_f, mut seat, lock, c) = fixture();
    let a = Signer::new(1);
    let b = Signer::new(2);
    for s in [&a, &b] {
        assert!(seat.begin(s.request(), s.peer(), &lock, &c).is_err());
        s.enroll(&mut seat, s.policy(c.clone()), &lock, &c);
    }
    let mut duplicate = a.policy(c.clone());
    duplicate.principal = b.principal();
    assert!(
        seat.begin(Request::Enroll(duplicate), a.peer(), &lock, &c)
            .is_err()
    );
    assert!(seat.begin(a.request(), b.peer(), &lock, &c).is_err());
    let s = a.prove(&mut seat, a.request(), &lock, &c);
    let indicator = seat
        .settle(&s, Decision::InvokeStandingAssistant, &lock, &c)
        .unwrap()
        .unwrap();
    let streams = seat.presented(&indicator, None, &lock, &c).unwrap();
    let mut client = AdminClient::over(streams.commands.unwrap()).unwrap();
    assert_eq!(client.commands().unwrap(), c);
    seat.remove(b.principal());
    assert_eq!(client.commands().unwrap(), c);
    seat.interrupt();
    assert!(client.commands().is_err());
    assert!(seat.begin(b.request(), b.peer(), &lock, &c).is_err());
    assert!(
        seat.begin(Request::Enroll(b.policy(c.clone())), b.peer(), &lock, &c)
            .is_err()
    );
    seat.stop(a.principal());
    let s = a.prove(&mut seat, a.request(), &lock, &c);
    assert!(
        seat.settle(&s, Decision::InvokeStandingAssistant, &lock, &c)
            .is_err()
    );
    let s = a.prove(&mut seat, a.request(), &lock, &c);
    let indicator = seat
        .settle(&s, Decision::ApproveOnce, &lock, &c)
        .unwrap()
        .unwrap();
    let streams = seat.presented(&indicator, None, &lock, &c).unwrap();
    let mut client = AdminClient::over(streams.commands.unwrap()).unwrap();
    seat.remove(a.principal());
    assert!(client.commands().is_err());
}

#[test]
fn reapproval_changes_scope_without_renewing_the_key() {
    let (_f, mut seat, lock, mut c) = fixture();
    let a = Signer::new(1);
    let mut policy = a.policy(c.clone());
    a.enroll(&mut seat, policy.clone(), &lock, &c);
    let old = a.prove(&mut seat, a.request(), &lock, &c);
    seat.stop(a.principal());
    c.generation += 1;
    c.commands[0].name = "focus previous".into();
    assert!(seat.begin(a.request(), a.peer(), &lock, &c).is_err());
    policy.commands = c.clone();
    let mut extended = policy.clone();
    extended.expires_unix += 1;
    assert!(
        seat.begin(Request::Enroll(extended), a.peer(), &lock, &c)
            .is_err()
    );
    a.enroll(&mut seat, policy.clone(), &lock, &c);
    let next = a.prove(&mut seat, a.request(), &lock, &c);
    assert_ne!(next.credential, old.credential);
    assert!(
        seat.settle(&old, Decision::InvokeStandingAssistant, &lock, &c)
            .is_err()
    );
    let indicator = seat
        .settle(&next, Decision::InvokeStandingAssistant, &lock, &c)
        .unwrap()
        .unwrap();
    let streams = seat.presented(&indicator, None, &lock, &c).unwrap();
    let mut client = AdminClient::over(streams.commands.unwrap()).unwrap();
    assert_eq!(client.commands().unwrap(), c);
    seat.remove(a.principal());
    assert!(
        seat.begin(Request::Enroll(policy), a.peer(), &lock, &c)
            .is_err()
    );
}

#[test]
#[cfg(feature = "remote-login")]
fn remote_only_refuses_ordinary_enrollment_and_has_a_distinct_signature() {
    use sophia_factotum::operator::Purpose;

    let f = Fixture::new();
    let who = Signer::new(4);
    let catalog = restart::catalog();
    let lock = SessionLockState::new();
    let mut seat = AuthenticatedSeat::new(Desktop::RemoteOnly, &f.coordinator).unwrap();
    let mut p = who.policy(catalog.clone());
    p.principal = Principal::HumanDevice(NonZeroU64::MIN);
    p.profile = OperatorProfile::Operator;
    p.desktop_access = Some(DesktopAccess::InputAndFrames);
    p.consent = AssistantConsent::AskEveryTime;
    p.commands.commands.clear();
    assert!(
        seat.begin(Request::Enroll(p.clone()), who.peer(), &lock, &catalog)
            .is_err()
    );
    assert!(
        seat.begin(
            Request::Admit {
                principal: p.principal,
                lease_ms: 50
            },
            who.peer(),
            &lock,
            &catalog
        )
        .is_err()
    );
    assert!(
        seat.bind_owner(std::os::unix::net::UnixStream::pair().unwrap().0)
            .is_err()
    );
    let mut statement = Statement {
        purpose: Purpose::Enroll,
        seat: [7; 32],
        session: 1,
        attempt: 1,
        credential: 1,
        lock_epoch: 0,
        desktop: Desktop::RemoteOnly,
        policy: p,
        window: None,
        lease_ms: 0,
        channel: Channel::Ssh {
            host_key_sha256: [42; 32],
            session_id: vec![8; 32],
        },
    };
    let binding = statement.binding().unwrap();
    statement.desktop = Desktop::Personal;
    assert!(statement.binding().is_err());
    statement.desktop = Desktop::Disposable;
    assert_ne!(statement.binding().unwrap(), binding);
    statement.desktop = Desktop::RemoteOnly;
    for access in [
        DesktopAccess::Input,
        DesktopAccess::Capture,
        DesktopAccess::LaunchWitness,
    ] {
        statement.policy.desktop_access = Some(access);
        assert!(statement.binding().is_err());
    }
}

#[test]
fn window_permission_requires_separate_enrollment_and_exact_signed_target() {
    use sophia_9p_authority::driver::Window;
    use sophia_factotum::operator::Purpose;
    use sophia_protocol::{ClientAdmissionId, NamespaceId, SeatId};
    let (f, mut personal, lock, catalog) = fixture();
    let mut seat = AuthenticatedSeat::new(Desktop::Disposable, &f.coordinator).unwrap();
    let who = Signer::new(31);
    let mut policy = who.policy(catalog.clone());
    policy.profile = OperatorProfile::Isolated;
    policy.consent = AssistantConsent::AskEveryTime;
    let target = WindowInput {
        application_session: NonZeroU64::MIN,
        seat: SeatId::from_raw(1),
        driver: ClientAdmissionId::from_raw(7),
        driver_namespace: NamespaceId::from_raw(2),
        namespace: NamespaceId::from_raw(4),
        window: Window::parse(b"0000000000000001").unwrap(),
        demo: None,
    };
    let drive = || Request::Drive {
        principal: who.principal(),
        lease_ms: 5000,
        window: target,
    };
    who.enroll(&mut seat, policy.clone(), &lock, &catalog);
    assert!(seat.begin(drive(), who.peer(), &lock, &catalog).is_err());
    policy.window_access = Some(WindowAccess::Input);
    assert!(
        seat.begin(Request::Enroll(policy.clone()), who.peer(), &lock, &catalog)
            .is_err()
    );
    policy.commands.commands.clear();
    assert!(
        personal
            .begin(Request::Enroll(policy.clone()), who.peer(), &lock, &catalog)
            .is_err()
    );
    who.enroll(&mut seat, policy, &lock, &catalog);
    assert!(
        seat.begin(who.request(), who.peer(), &lock, &catalog)
            .is_err()
    );
    for change in 0..8 {
        seat.begin(drive(), who.peer(), &lock, &catalog).unwrap();
        let mut ch = challenge(&mut seat, &lock, &catalog);
        let original = ch.statement.clone();
        let w = ch.statement.window.as_mut().unwrap();
        match change {
            0 => w.window = Window::parse(b"0000000000000002").unwrap(),
            1 => w.namespace = NamespaceId::from_raw(8),
            2 => w.driver_namespace = NamespaceId::from_raw(9),
            3 => w.driver = ClientAdmissionId::from_raw(8),
            4 => w.seat = SeatId::from_raw(2),
            5 => w.application_session = NonZeroU64::new(2).unwrap(),
            6 => ch.statement.policy.window_access = Some(WindowAccess::ReadToggle),
            _ => ch.statement.policy.window_access = Some(WindowAccess::ActivateToggle),
        }
        assert!(ch.signing_input(&original).is_err());
        seat.submit_proof(original.attempt, &who.sign(&ch)).unwrap();
        assert!(progress(&mut seat, &lock, &catalog).is_err());
    }
    let s = who.prove(&mut seat, drive(), &lock, &catalog);
    for purpose in [Purpose::Enroll, Purpose::Admit] {
        let mut statement = s.clone();
        statement.purpose = purpose;
        if purpose == Purpose::Enroll {
            statement.window = None;
            statement.lease_ms = 0;
        }
        let mut bindings = std::collections::HashSet::new();
        for access in [
            WindowAccess::Input,
            WindowAccess::ReadToggle,
            WindowAccess::ActivateToggle,
        ] {
            statement.policy.window_access = Some(access);
            assert!(bindings.insert(statement.binding().unwrap()));
        }
    }
    assert!(
        seat.settle(&s, Decision::InvokeStandingAssistant, &lock, &catalog)
            .is_err()
    );
}

#[test]
fn substituted_key_channel_scope_and_reused_signatures_are_refused() {
    let (_f, mut seat, lock, c) = fixture();
    let a = Signer::new(1);
    let b = Signer::new(2);
    let policy = a.policy(c.clone());
    a.enroll(&mut seat, policy.clone(), &lock, &c);
    for request in [a.request(), Request::Enroll(policy)] {
        assert!(seat.begin(request, a.relay_on([4; 32]), &lock, &c).is_err());
    }
    let mut old = None;
    for i in 0..5 {
        seat.begin(a.request(), a.peer(), &lock, &c).unwrap();
        let mut ch = challenge(&mut seat, &lock, &c);
        let id = ch.statement.attempt;
        let proof = match i {
            0 => b.sign(&ch),
            1 => {
                old = Some(a.sign(&ch));
                let expected = ch.statement.clone();
                let Channel::Ssh { session_id, .. } = &mut ch.statement.channel else {
                    panic!()
                };
                session_id[0] ^= 1;
                assert!(ch.signing_input(&expected).is_err());
                a.sign(&ch)
            }
            2 => old.take().unwrap(),
            3 => {
                ch.statement.policy.profile = OperatorProfile::Operator;
                a.sign(&ch)
            }
            _ => {
                ch.statement.purpose = sophia_factotum::operator::Purpose::Enroll;
                a.sign(&ch)
            }
        };
        seat.submit_proof(id, &proof).unwrap();
        assert!(seat.submit_proof(id, &proof).is_err());
        assert!(progress(&mut seat, &lock, &c).is_err());
    }
    a.connection.set(0);
    assert!(seat.begin(a.request(), a.peer(), &lock, &c).is_err());
}

#[test]
fn lock_round_trip_takeover_and_stale_prompt_retire_proof() {
    let (_f, mut seat, mut lock, c) = fixture();
    let a = Signer::new(1);
    a.enroll(&mut seat, a.policy(c.clone()), &lock, &c);
    let s = a.prove(&mut seat, a.request(), &lock, &c);
    lock.lock().unwrap();
    let attempt = lock.begin_attempt().unwrap();
    lock.settle(attempt, SessionUnlockVerdict::Accepted);
    assert!(lock.observe_unlocked(true));
    assert!(seat.settle(&s, Decision::ApproveOnce, &lock, &c).is_err());
    let next = a.prove(&mut seat, a.request(), &lock, &c);
    assert!(seat.settle(&s, Decision::ApproveOnce, &lock, &c).is_err());
    seat.interrupt();
    assert!(
        seat.settle(&next, Decision::ApproveOnce, &lock, &c)
            .is_err()
    );
    let s = a.prove(&mut seat, a.request(), &lock, &c);
    seat.observe(&lock, c.generation + 1);
    assert!(seat.settle(&s, Decision::ApproveOnce, &lock, &c).is_err());
    lock.lock().unwrap();
    assert!(seat.begin(a.request(), a.peer(), &lock, &c).is_err());
}

#[test]
fn replacement_retires_old_key_and_expired_credential_cannot_enroll() {
    let (_f, mut seat, lock, c) = fixture();
    let old = Signer::new(1);
    let new = Signer::new(2);
    let mut p = old.policy(c.clone());
    p.expires_unix = 1;
    assert!(
        seat.begin(Request::Enroll(p), old.peer(), &lock, &c)
            .is_err()
    );
    old.enroll(&mut seat, old.policy(c.clone()), &lock, &c);
    let mut replacement = new.policy(c.clone());
    replacement.principal = old.principal();
    new.enroll(&mut seat, replacement, &lock, &c);
    assert!(seat.begin(old.request(), old.peer(), &lock, &c).is_err());
    assert!(
        seat.begin(
            Request::Enroll(old.policy(c.clone())),
            old.peer(),
            &lock,
            &c
        )
        .is_err()
    );
    let s = new.prove(&mut seat, old.request(), &lock, &c);
    assert!(
        seat.settle(&s, Decision::ApproveOnce, &lock, &c)
            .unwrap()
            .is_some_and(|shown| seat.presented(&shown, None, &lock, &c).is_ok())
    );
}

fn fixture_policy(principal: u64) -> LaunchPolicy {
    LaunchPolicy {
        principal,
        namespace: 2,
        audience: 2,
        role: sophia_runtime::ProtectionDomainRole::NamespaceClient,
    }
}

use crate::live_session::operator_launch::protected_process;

#[test]
fn protected_registration_ends_access_before_child_exit() {
    use sophia_runtime::{ProcessLaunchSpec, ProtectionDomainRole, ProtectionDomainSpec};
    let (mut f, mut seat, lock, c) = fixture();
    let a = Signer::new(1);
    let sleeper = || {
        ProcessLaunchSpec::new("/usr/bin/sleep")
            .arg("20")
            .protection_domain(
                ProtectionDomainSpec::linux_namespace([ProtectionDomainRole::NamespaceClient])
                    .unwrap(),
            )
    };
    let (r, mut child, worker) =
        protected_process(&mut f.coordinator, fixture_policy(77), sleeper()).unwrap();
    let (other, mut sibling, unrelated) =
        protected_process(&mut f.coordinator, fixture_policy(78), sleeper()).unwrap();
    let deadline = Instant::now() + Duration::from_secs(8);
    let (_second, other_seat, _, _) = fixture();
    assert!(other_seat.protected_peer(worker.clone()).is_err());
    let mut human = a.policy(c.clone());
    human.principal = Principal::HumanDevice(NonZeroU64::MIN);
    human.consent = AssistantConsent::AskEveryTime;
    assert!(
        seat.begin(
            Request::Enroll(human),
            seat.protected_peer(worker.clone()).unwrap(),
            &lock,
            &c
        )
        .is_err()
    );
    let mut grant = None;
    for request in [Request::Enroll(a.policy(c.clone())), a.request()] {
        if matches!(request, Request::Admit { .. }) {
            assert!(seat.begin(a.request(), a.peer(), &lock, &c).is_err());
            assert!(
                seat.begin(
                    a.request(),
                    seat.protected_peer(unrelated.clone()).unwrap(),
                    &lock,
                    &c
                )
                .is_err()
            );
            let b = Signer::new(2);
            assert!(
                seat.begin(
                    Request::Enroll(b.policy(c.clone())),
                    seat.protected_peer(worker.clone()).unwrap(),
                    &lock,
                    &c
                )
                .is_err()
            );
        }
        seat.begin(
            request,
            seat.protected_peer(worker.clone()).unwrap(),
            &lock,
            &c,
        )
        .unwrap();
        let ch = challenge(&mut seat, &lock, &c);
        assert!(matches!(
            ch.statement.channel,
            Channel::Launch {
                principal: 77,
                namespace: 2,
                audience: 2,
                ..
            }
        ));
        seat.submit_proof(ch.statement.attempt, &a.sign(&ch))
            .unwrap();
        let Progress::Verified(s) = progress(&mut seat, &lock, &c).unwrap() else {
            panic!()
        };
        let decision = if s.lease_ms == 0 {
            Decision::ConfirmEnrollment
        } else {
            Decision::ApproveOnce
        };
        grant = seat
            .settle(&s, decision, &lock, &c)
            .unwrap()
            .map(|shown| (seat.presented(&shown, None, &lock, &c).unwrap(), shown));
    }
    let (streams, _display) = grant.unwrap();
    let mut client = AdminClient::over(streams.commands.unwrap()).unwrap();
    f.coordinator.revoke(other, Instant::now()).unwrap();
    sibling.request_termination().unwrap();
    while sibling.poll().unwrap().is_none() {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(client.commands().unwrap(), c);
    f.coordinator.revoke(r, Instant::now()).unwrap();
    // No Session poll between withdrawal and the retained read.
    assert!(client.commands().is_err());
    assert!(child.poll().unwrap().is_none());
    assert!(seat.protected_peer(worker).is_err());
    child.request_termination().unwrap();
    while child.poll().unwrap().is_none() {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn protected_checkpoint_across_session_replacement() {
    checkpoint_process(
        "operator_admission::checkpoint_child",
        std::process::Stdio::null(),
    );
}

#[path = "operator_handoff.rs"]
mod handoff;
#[path = "operator_relay.rs"]
mod relay;
use handoff::send_handoff;

fn checkpoint_scope(desktop: Desktop) -> CheckpointScope {
    CheckpointScope {
        owner: NonZeroU64::new(1).unwrap(),
        authority: NonZeroU64::new(1).unwrap(),
        desktop,
    }
}

fn checkpoint_command(test: &str) -> std::process::Command {
    checkpoint_command_with_mounts(test, &[])
}

fn checkpoint_command_with_mounts(test: &str, mounts: &[&str]) -> std::process::Command {
    let mut sandbox = checkpoint_sandbox(test, mounts);
    sandbox
        .arg("--")
        .arg(std::env::current_exe().unwrap())
        .args(["--ignored", test, "--nocapture"]);
    sandbox
}

/// The private namespace command of the test tools. A nested test finds it
/// where its launcher put it.
fn namespace(limit: &str) -> std::process::Command {
    let runner = std::env::var_os("SOPHIA_XTASK").map_or_else(
        || {
            // Cargo has two layouts below the profile directory: deps/TEST and
            // build/PACKAGE/HASH/out/TEST. Examples are always beside them.
            let test = std::env::current_exe().unwrap();
            let depth = match test.parent().unwrap().file_name().unwrap().to_str() {
                Some("deps") => 2,
                Some("out") => 5,
                _ => panic!("set SOPHIA_XTASK for {}", test.display()),
            };
            let profile = test.ancestors().nth(depth).unwrap();
            profile.join("examples/sophia-test-namespace")
        },
        std::path::PathBuf::from,
    );
    assert!(runner.is_file(), "build {} first", runner.display());
    let mut sandbox = std::process::Command::new("/usr/bin/timeout");
    sandbox
        .arg(limit)
        .arg(&runner)
        .arg("namespace")
        .env_clear()
        .env("SOPHIA_XTASK", runner);
    sandbox
}

fn checkpoint_sandbox(test: &str, mounts: &[&str]) -> std::process::Command {
    // Only namespace root writes the disposable file. No host privileges,
    // desktop devices, network or writable host path enter the child. It
    // may map its own uid 0 once more for the writer or signers.
    let mut sandbox = namespace(if test.ends_with("::registered_session") {
        "55s"
    } else {
        "25s"
    });
    sandbox
        .args(["--ro", "/", "/", "--proc", "/proc", "--dev", "/dev"])
        .args(["--tmpfs", "/tmp", "--map-root", "--chdir", "/tmp"])
        .args(mounts);
    sandbox
}

pub(crate) fn checkpoint_process(test: &str, input: std::process::Stdio) {
    let result = checkpoint_command(test).stdin(input).output().unwrap();
    assert!(
        result.status.success() && String::from_utf8_lossy(&result.stdout).contains("1 passed"),
        "{result:?}"
    );
}

#[test]
#[ignore = "called by the private launcher with a policy handoff"]
fn checkpoint_writer() {
    use std::{os::fd::AsFd, os::unix::net::UnixStream};
    assert_eq!(rustix::process::geteuid().as_raw(), 0);
    assert_eq!(
        std::env::current_dir().unwrap(),
        std::path::Path::new("/tmp")
    );
    rustix::io::fcntl_setfd(io::stdin(), rustix::io::FdFlags::CLOEXEC).unwrap();
    assert!(!std::path::Path::new("/tmp/receipts").exists());
    assert!(!std::path::Path::new("/tmp/policies").exists());
    let channel = UnixStream::from(io::stdin().as_fd().try_clone_to_owned().unwrap());
    let f = Fixture::new();
    let handoff = SessionHandoff::receive(channel).unwrap();
    assert!(!handoff.resumed());
    let mut seat = handoff.open(Desktop::Personal, &f.coordinator).unwrap();
    assert!(!std::path::Path::new("/tmp/selection").exists());
    owner::review::pin_handoff(&mut seat);
    seat.finish_session().unwrap();
}

#[test]
#[ignore = "private launcher refuses a valid digest followed by failure"]
fn checkpoint_bad_exit() {
    checkpoint_writer();
    std::process::exit(3);
}

#[test]
#[ignore = "private launcher refuses a valid digest followed by more data"]
fn checkpoint_extra_byte() {
    use std::{io::Write, os::fd::AsFd};
    checkpoint_writer();
    std::fs::File::from(io::stdin().as_fd().try_clone_to_owned().unwrap())
        .write_all(b"!")
        .unwrap();
}

#[test]
#[ignore = "run by protected_checkpoint_across_session_replacement in a fresh user namespace"]
fn checkpoint_child() {
    use std::{
        fs::{DirBuilder, File, Permissions},
        os::unix::fs::{DirBuilderExt, PermissionsExt},
    };
    assert_eq!(rustix::process::geteuid().as_raw(), 0);
    assert_eq!(
        std::env::current_dir().unwrap(),
        std::path::Path::new("/tmp")
    );
    let directory = |name: &str| {
        DirBuilder::new().mode(0o700).create(name).unwrap();
        File::open(name).unwrap()
    };
    let scope = checkpoint_scope(Desktop::Personal);
    let policies = directory("policies");
    let receipts = directory("receipts");
    let path = std::path::Path::new("policies/personal-1-1/policy");
    let resume = || scope.resume(&policies, &receipts);
    assert!(resume().is_err());
    assert!(scope.create(&policies, &policies).is_err());
    let (owner, file) = scope.create(&policies, &receipts).unwrap();
    assert!(owner.expected().is_none());
    assert!(scope.create(&policies, &receipts).is_err());
    assert!(resume().is_err());
    let (console, _presenter) = std::os::unix::net::UnixStream::pair().unwrap();
    let _selection = directory("selection");
    let with_keyboard = |owner: CheckpointCustodian| {
        use rustix::fs::{Mode, OFlags, open};
        let node = open("selection", OFlags::PATH | OFlags::CLOEXEC, Mode::empty()).unwrap();
        owner.with_owner_keyboard(node.into()).unwrap()
    };
    {
        use rustix::fs::{Mode, OFlags, open};
        use std::os::fd::AsFd;
        let node = open("selection", OFlags::PATH | OFlags::CLOEXEC, Mode::empty()).unwrap();
        let fds = [file.as_fd(), console.as_fd(), node.as_fd()];
        let f = Fixture::new();
        for (desktop, tag, count) in [(Desktop::Personal, 0, 2), (Desktop::Disposable, 2, 3)] {
            let handoff = send_handoff(&fds[..count], tag, 33, true, 0).unwrap();
            assert!(handoff.open(desktop, &f.coordinator).is_err());
            assert_eq!(file.metadata().unwrap().len(), 0);
        }
    }
    for test in ["checkpoint_bad_exit", "checkpoint_extra_byte"] {
        let p = directory(&format!("policies-{test}"));
        let r = directory(&format!("receipts-{test}"));
        let (custodian, policy) = scope.create(&p, &r).unwrap();
        let cmd = checkpoint_command(&format!("operator_admission::{test}"));
        assert!(
            with_keyboard(custodian)
                .run_session(policy, &console, cmd)
                .is_err()
        );
        assert!(
            std::fs::read(format!("policies-{test}/personal-1-1/policy"))
                .unwrap()
                .starts_with(b"SOPHOP02")
        );
        assert!(scope.resume(&p, &r).is_err());
    }
    let cmd = checkpoint_command("operator_admission::checkpoint_writer");
    with_keyboard(owner)
        .run_session(file, &console, cmd)
        .unwrap();
    let (owner, file) = resume().unwrap();
    let (f, _, lock, c) = fixture();
    let mut seat = AuthenticatedSeat::open_checkpoint(
        Desktop::Personal,
        &f.coordinator,
        file,
        owner.expected(),
    )
    .unwrap();
    for who in [Signer::new(1), Signer::new(2)] {
        who.enroll(&mut seat, who.policy(c.clone()), &lock, &c);
    }
    let old = seat.close_checkpoint().unwrap();
    owner.commit(old).unwrap();
    let receipt_path = std::path::Path::new("receipts/personal-1-1/receipt");
    let held = File::open(receipt_path).unwrap();
    held.try_lock().unwrap();
    assert!(resume().is_err());
    drop(held);
    let stored = std::fs::read(receipt_path).unwrap();
    std::fs::set_permissions(receipt_path, Permissions::from_mode(0o640)).unwrap();
    assert!(resume().is_err());
    std::fs::set_permissions(receipt_path, Permissions::from_mode(0o600)).unwrap();
    std::fs::write(receipt_path, [stored.as_slice(), &[0]].concat()).unwrap();
    assert!(resume().is_err());
    std::fs::write(receipt_path, old).unwrap();
    assert!(resume().is_err());
    std::fs::write(receipt_path, stored).unwrap();
    let open = || File::options().read(true).write(true).open(path).unwrap();
    let a = Signer::new(1);
    let b = Signer::new(2);
    let stale = std::fs::read(path).unwrap();
    let (owner, policy) = resume().unwrap();
    assert_eq!(owner.expected(), Some(old));
    assert!(std::fs::read(receipt_path).unwrap().is_empty());
    let mut seat = AuthenticatedSeat::open_checkpoint(
        Desktop::Personal,
        &f.coordinator,
        policy,
        owner.expected(),
    )
    .unwrap();
    assert!(
        AuthenticatedSeat::open_checkpoint(Desktop::Personal, &f.coordinator, open(), Some(old))
            .is_err()
    );
    seat.remove(b.principal());
    let s = a.prove(&mut seat, a.request(), &lock, &c);
    let indicator = seat
        .settle(&s, Decision::InvokeStandingAssistant, &lock, &c)
        .unwrap()
        .unwrap();
    let streams = seat.presented(&indicator, None, &lock, &c).unwrap();
    let mut client = AdminClient::over(streams.commands.unwrap()).unwrap();
    assert_eq!(client.commands().unwrap(), c);
    let receipt = seat.close_checkpoint().unwrap();
    owner.commit(receipt).unwrap();
    assert!(client.commands().is_err());
    drop(f);
    let fresh = Fixture::new();
    let restore = |digest| {
        AuthenticatedSeat::open_checkpoint(
            Desktop::Personal,
            &fresh.coordinator,
            open(),
            Some(digest),
        )
    };
    assert!(restore(old).is_err());
    let current = std::fs::read(path).unwrap();
    std::fs::write(path, &stale).unwrap();
    assert!(resume().is_err());
    std::fs::write(path, current).unwrap();
    let (owner, policy) = resume().unwrap();
    let mut seat = AuthenticatedSeat::open_checkpoint(
        Desktop::Personal,
        &fresh.coordinator,
        policy,
        owner.expected(),
    )
    .unwrap();
    assert!(seat.settle(&s, Decision::ApproveOnce, &lock, &c).is_err());
    assert!(seat.begin(b.request(), b.peer(), &lock, &c).is_err());
    assert!(
        seat.begin(Request::Enroll(b.policy(c.clone())), b.peer(), &lock, &c)
            .is_err()
    );
    let s = a.prove(&mut seat, a.request(), &lock, &c);
    assert!(
        seat.settle(&s, Decision::InvokeStandingAssistant, &lock, &c)
            .unwrap()
            .is_some_and(|shown| seat.presented(&shown, None, &lock, &c).is_ok())
    );
    seat.stop(a.principal());
    let committed = seat.close_checkpoint().unwrap();
    owner.commit(committed).unwrap();
    let latest = std::fs::read(path).unwrap();
    let (owner, policy) = resume().unwrap();
    let mut seat = AuthenticatedSeat::open_checkpoint(
        Desktop::Personal,
        &fresh.coordinator,
        policy,
        owner.expected(),
    )
    .unwrap();
    let s = a.prove(&mut seat, a.request(), &lock, &c);
    assert!(
        seat.settle(&s, Decision::InvokeStandingAssistant, &lock, &c)
            .is_err()
    );
    drop(seat); // No clean checkout receipt on crash.
    drop(owner);
    assert!(restore(committed).is_err());
    std::fs::write(path, latest).unwrap();
    assert!(resume().is_err());
    assert!(scope.create(&policies, &receipts).is_err());
    std::fs::write(path, &stale).unwrap();
    assert!(restore(committed).is_err());
    std::fs::set_permissions(path, Permissions::from_mode(0o644)).unwrap();
    assert!(restore(old).is_err());
    let policies = directory("bad-commit");
    let receipts = directory("other");
    let (owner, file) = scope.create(&policies, &receipts).unwrap();
    let seat = AuthenticatedSeat::open_checkpoint(
        Desktop::Personal,
        &fresh.coordinator,
        file,
        owner.expected(),
    )
    .unwrap();
    let mut digest = seat.close_checkpoint().unwrap();
    digest[0] ^= 1;
    assert!(owner.commit(digest).is_err());
    assert!(scope.resume(&policies, &receipts).is_err());
}
