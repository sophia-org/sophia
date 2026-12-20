#![cfg(target_os = "linux")]
use sophia_protocol::{ControlCatalog, ControlCommand, ControlOutcome, ControlOwner};
use sophia_runtime::{AdminClient, OperatorProfile};
use sophia_session::{operator::*, session_lock::*};
use std::time::{Duration, Instant};

const AGENT: Principal = Principal::ConfinedAgent(std::num::NonZeroU64::MIN);
const HUMAN: Principal = Principal::HumanDevice(std::num::NonZeroU64::MIN);
const TTL: Duration = Duration::from_secs(10);

fn catalog() -> ControlCatalog {
    ControlCatalog {
        generation: 7,
        commands: ["focus next", "other"]
            .map(|name| ControlCommand {
                owner: ControlOwner::Policy,
                name: name.into(),
            })
            .to_vec(),
    }
}
fn enrollment(principal: Principal, profile: OperatorProfile) -> Enrollment {
    let mut commands = catalog();
    commands.commands.truncate(1);
    Enrollment {
        principal,
        profile,
        assistant_consent: AssistantConsent::default(),
        peer: rustix::process::pidfd_open(
            rustix::process::getpid(),
            rustix::process::PidfdFlags::empty(),
        )
        .unwrap(),
        commands,
        inspection: None,
    }
}

#[test]
fn private_owner_requires_matching_enrollment_and_one_shot_consent() {
    let mut seat = OperatorSeat::new(Desktop::Personal);
    let lock = SessionLockState::new();
    let agent = std::num::NonZeroU64::MIN;
    assert!(seat.connect(HUMAN, &lock, &catalog(), TTL).is_err());
    assert!(
        seat.replace_policy(vec![enrollment(AGENT, OperatorProfile::Isolated)])
            .is_err()
    );
    for profile in [OperatorProfile::Assistant, OperatorProfile::Operator] {
        seat.replace_policy(vec![enrollment(AGENT, profile)])
            .unwrap();
        assert!(seat.connect(AGENT, &lock, &catalog(), TTL).is_err());
        assert!(
            seat.invoke_assistant(agent, &lock, &catalog(), TTL)
                .is_err()
        );
        assert!(seat.connect(HUMAN, &lock, &catalog(), TTL).is_err());
        assert!(
            seat.enable_agent(agent, OperatorProfile::Isolated, &lock, &catalog(), TTL)
                .is_err()
        );
        let stream = seat
            .enable_agent(agent, profile, &lock, &catalog(), TTL)
            .unwrap();
        assert!(
            seat.enable_agent(agent, profile, &lock, &catalog(), TTL)
                .is_err()
        );
        let mut client = AdminClient::over(stream.commands.unwrap()).unwrap();
        assert_eq!(
            client.commands().unwrap(),
            enrollment(AGENT, profile).commands
        );
        assert_eq!(seat.controller().unwrap().profile, profile);
        seat.revoke();
        assert!(client.commands().is_err());
        assert!(seat.connect(AGENT, &lock, &catalog(), TTL).is_err());
    }
}

#[test]
fn standing_consent_requires_an_individual_personal_assistant() {
    for (desktop, principal, profile) in [
        (Desktop::Personal, HUMAN, OperatorProfile::Assistant),
        (Desktop::Personal, AGENT, OperatorProfile::Operator),
        (Desktop::Disposable, AGENT, OperatorProfile::Isolated),
    ] {
        let mut entry = enrollment(principal, profile);
        entry.assistant_consent = AssistantConsent::AlwaysAllowWhileUnlocked;
        assert!(
            OperatorSeat::new(desktop)
                .replace_policy(vec![entry])
                .is_err()
        );
    }
}

#[test]
fn standing_consent_survives_lock_but_grants_do_not() {
    let mut seat = OperatorSeat::new(Desktop::Personal);
    let mut lock = SessionLockState::new();
    let agent = std::num::NonZeroU64::MIN;
    let other = agent.checked_add(1).unwrap();
    let mut entry = enrollment(AGENT, OperatorProfile::Assistant);
    entry.assistant_consent = AssistantConsent::AlwaysAllowWhileUnlocked;
    seat.replace_policy(vec![
        entry,
        enrollment(Principal::ConfinedAgent(other), OperatorProfile::Assistant),
    ])
    .unwrap();
    let invoke = |seat: &mut OperatorSeat, lock: &SessionLockState| {
        seat.invoke_assistant(agent, lock, &catalog(), TTL)
    };
    assert!(
        seat.invoke_assistant(other, &lock, &catalog(), TTL)
            .is_err()
    );
    assert!(
        seat.invoke_assistant(agent, &lock, &catalog(), Duration::from_secs(301))
            .is_err()
    );
    let streams = invoke(&mut seat, &lock).unwrap();
    let id = seat.controller().unwrap();
    let mut client = AdminClient::over(streams.commands.unwrap()).unwrap();
    assert_eq!(
        client.commands().unwrap(),
        enrollment(AGENT, OperatorProfile::Assistant).commands
    );
    lock.lock().unwrap();
    seat.observe(&lock, 7);
    assert!(client.commands().is_err());
    assert!(invoke(&mut seat, &lock).is_err());
    let attempt = lock.begin_attempt().unwrap();
    lock.settle(attempt, SessionUnlockVerdict::Accepted);
    assert!(invoke(&mut seat, &lock).is_err());
    assert!(lock.observe_unlocked(true));
    seat.observe(&lock, 7);
    assert!(seat.controller().is_none());
    assert!(seat.connect(AGENT, &lock, &catalog(), TTL).is_err());
    let _fresh = invoke(&mut seat, &lock).unwrap();
    assert_ne!(id, seat.controller().unwrap());
    seat.revoke();
    assert!(seat.controller().is_none());
    assert!(invoke(&mut seat, &lock).is_err());
}

#[test]
fn lock_cancels_pending_command_and_unlock_does_not_restore_any_grant() {
    let mut seat = OperatorSeat::new(Desktop::Personal);
    let mut lock = SessionLockState::new();
    seat.replace_policy(vec![enrollment(HUMAN, OperatorProfile::Operator)])
        .unwrap();
    let stream = seat.connect(HUMAN, &lock, &catalog(), TTL).unwrap();
    let id = seat.controller().unwrap();
    let child = std::thread::spawn(move || {
        let mut client = AdminClient::over(stream.commands.unwrap()).unwrap();
        let outcome = client.invoke(catalog().commands[0].clone());
        assert!(outcome.is_err() || outcome.unwrap().1 == ControlOutcome::Denied);
    });
    let deadline = Instant::now() + Duration::from_secs(3);
    let ticket = loop {
        if let Some(ticket) = seat.try_request(&lock, 7) {
            break ticket;
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(1));
    };
    assert_eq!(ticket.operator(), Some(id));
    lock.lock().unwrap();
    seat.observe(&lock, 7);
    assert!(!ticket.claim());
    child.join().unwrap();
    assert!(seat.connect(HUMAN, &lock, &catalog(), TTL).is_err());
    let attempt = lock.begin_attempt().unwrap();
    lock.settle(attempt, SessionUnlockVerdict::Accepted);
    assert!(lock.observe_unlocked(true));
    assert!(seat.controller().is_none());
    let _fresh = seat.connect(HUMAN, &lock, &catalog(), TTL).unwrap();
    assert_ne!(id, seat.controller().unwrap());
    seat.observe(&lock, 8);
    assert!(seat.controller().is_none());
}

#[test]
fn disposable_policy_replacement_fails_closed() {
    let mut seat = OperatorSeat::new(Desktop::Disposable);
    let lock = SessionLockState::new();
    seat.replace_policy(vec![enrollment(AGENT, OperatorProfile::Isolated)])
        .unwrap();
    assert!(
        seat.connect(AGENT, &lock, &catalog(), Duration::from_secs(301))
            .is_err()
    );
    let _client = seat.connect(AGENT, &lock, &catalog(), TTL).unwrap();
    assert!(
        seat.replace_policy(vec![enrollment(AGENT, OperatorProfile::Operator)])
            .is_err()
    );
    assert!(seat.controller().is_none());
    assert!(seat.connect(AGENT, &lock, &catalog(), TTL).is_err());
}
