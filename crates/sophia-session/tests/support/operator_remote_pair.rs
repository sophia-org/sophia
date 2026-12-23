//! The installed Go device builds the same pair from its own pins.
#![cfg(test)]
use super::*;

pub(crate) fn pins() -> pair::Intent {
    pair::Intent {
        resume: true,
        selection: Selection {
            device: NonZeroU64::new(71).unwrap(),
            device_key: [0x31; 32],
            host_key_sha256: [0x33; 32],
            expires_unix: 4102444800,
            lease_ms: NonZeroU64::new(20000).unwrap(),
            agent: Some(Agent {
                id: NonZeroU64::new(19).unwrap(),
                key: [0x32; 32],
                app: NonZeroU64::new(77).unwrap(),
                namespace: NonZeroU64::new(2).unwrap(),
                audience: NonZeroU64::new(9).unwrap(),
                sha256: [8; 32],
            }),
        },
    }
}

pub(crate) fn human() -> Statement {
    Statement {
        purpose: Purpose::Admit,
        seat: [0x11; 32],
        session: 3,
        attempt: 4,
        credential: 1,
        lock_epoch: 6,
        desktop: Desktop::RemoteOnly,
        policy: Policy {
            principal: Principal::HumanDevice(71u64.try_into().unwrap()),
            key: [0x31; 32],
            expires_unix: 4102444800,
            profile: OperatorProfile::Operator,
            consent: AssistantConsent::AskEveryTime,
            commands: ControlCatalog {
                generation: 5,
                commands: vec![],
            },
            inspection: None,
            window_access: None,
            desktop_access: Some(DesktopAccess::InputAndFrames),
        },
        channel: Channel::Ssh {
            host_key_sha256: [0x33; 32],
            session_id: vec![0x44; 32],
        },
        lease_ms: 20000,
        window: None,
    }
}

pub(crate) fn agent() -> Statement {
    let mut s = human();
    s.credential = 2;
    s.policy.principal = Principal::ConfinedAgent(19u64.try_into().unwrap());
    s.policy.key = [0x32; 32];
    s.policy.desktop_access = Some(DesktopAccess::Frames);
    s.channel = Channel::Launch {
        principal: 77,
        namespace: 2,
        launch: 7,
        audience: 9,
    };
    s
}

fn hex(d: [u8; 32]) -> String {
    d.iter().map(|b| format!("{b:02x}")).collect()
}

#[test]
fn remote_pair_matches_the_registered_device() {
    let (h, a) = (human(), agent());
    assert_eq!(
        hex(h.binding().unwrap()),
        "43bcd563e6b2cbed68aa3749a99d3dd9a94e4926733a648b7fbbe77e66a94420"
    );
    assert_eq!(
        hex(a.binding().unwrap()),
        "baae7fae2a96e7ecea90787cf5cb33debf69636bab3ca00720acde35e14a0053"
    );
    let intent = pins();
    let facts = intent.facts(Some(&h), &a).unwrap();
    let rebuilt = intent.rebuild(&facts).unwrap();
    let enable = binding(
        rebuilt.human.as_ref().unwrap(),
        Some(&rebuilt.agent),
        Signer::Human,
    )
    .unwrap();
    assert_eq!(
        rebuilt.digest().unwrap(),
        binding(&h, Some(&a), Signer::Agent).unwrap()
    );
    assert_eq!(
        hex(enable),
        "af75d85dc7869736ec5e884c254ca878b930c6e708ad52a01007ad2e02f8291e"
    );
    assert_ne!(enable, binding(&h, Some(&a), Signer::Agent).unwrap());
    assert_ne!(enable, binding(&h, None, Signer::Human).unwrap());
}

#[test]
fn remote_pair_never_grants_input_to_the_agent() {
    let mut a = agent();
    for access in [
        DesktopAccess::Input,
        DesktopAccess::InputAndFrames,
        DesktopAccess::Capture,
        DesktopAccess::LaunchWitness,
    ] {
        a.policy.desktop_access = Some(access);
        assert!(a.binding().is_err());
    }
    let mut a = agent();
    a.desktop = Desktop::Personal;
    assert!(a.binding().is_err());
    let mut h = human();
    h.policy.desktop_access = Some(DesktopAccess::Frames);
    assert!(h.binding().is_err());
}

#[test]
fn remote_pair_requires_the_exact_registered_parties_and_order() {
    let mut intent = pins();
    let h = human();
    let a = agent();
    let check = |h: &Statement, a: &Statement| assert!(intent.facts(Some(h), a).is_err());
    let mut other = h.clone();
    other.channel = Channel::Ssh {
        host_key_sha256: [3; 32],
        session_id: vec![0x44; 32],
    };
    check(&other, &a);
    let mut other = a.clone();
    other.policy.key[3] ^= 1;
    check(&h, &other);
    other = a.clone();
    other.credential = 1;
    check(&h, &other);
    other = a.clone();
    other.policy.desktop_access = Some(DesktopAccess::InputAndFrames);
    check(&h, &other);
    other = a.clone();
    other.channel = intent.selection.agent.unwrap().channel(0);
    check(&h, &other);
    let mut enrolled = a.clone();
    enrolled.purpose = Purpose::Enroll;
    enrolled.lock_epoch = 0;
    enrolled.attempt = 2;
    enrolled.lease_ms = 0;
    assert!(intent.facts(None, &enrolled).is_err());
    let facts = intent.facts(Some(&h), &a).unwrap();
    intent.resume = false;
    assert!(intent.rebuild(&facts).is_err());
    let facts = intent.facts(None, &enrolled).unwrap();
    assert_eq!(
        intent.rebuild(&facts).unwrap().digest().unwrap(),
        enrolled.binding().unwrap()
    );
    intent.selection.agent.as_mut().unwrap().key = intent.selection.device_key;
    assert!(intent.rebuild(&facts).is_err());
    intent.selection.agent = None;
    assert!(intent.rebuild(&facts).is_err());
}

#[test]
fn remote_pair_checkpoint_needs_both_reviews_and_a_device_receipt() {
    crate::live_session::tests::checkpoint_process(
        "::remote_pair_checkpoint_child",
        std::process::Stdio::null(),
    );
}

#[test]
#[ignore = "spawned in a private namespace by remote_pair_checkpoint_needs_both_reviews_and_a_device_receipt"]
fn remote_pair_checkpoint_child() {
    use crate::live_session::tests::lock_provider_factotum::Fixture;
    use rustix::process::{PidfdFlags, getpid, getuid, pidfd_open};
    use std::{fs::OpenOptions, os::unix::fs::OpenOptionsExt};
    assert!(getuid().is_root());
    let fixture = Fixture::new();
    let lock = SessionLockState::new();
    let catalog = human().policy.commands;
    let pair = pins().selection;
    let single = Selection {
        agent: None,
        ..pair
    };
    for case in ["partial", "lost", "no_receipt", "one", "two"] {
        let selected = if case == "one" { single } else { pair };
        let open = |digest: Option<[u8; 32]>| {
            let file = OpenOptions::new()
                .read(true)
                .write(true)
                .create_new(digest.is_none())
                .mode(0o600)
                .open(case)
                .unwrap();
            let mut seat = AuthenticatedSeat::open_checkpoint(
                Desktop::RemoteOnly,
                &fixture.coordinator,
                file,
                digest,
            )
            .unwrap();
            seat.return_receipt = Some(UnixStream::pair().unwrap().0);
            Registration::new(seat).unwrap()
        };
        let (mut reg, returned) = open(None);
        let (relay, watch) = UnixStream::pair().unwrap();
        let peer = Peer::from_relay(
            pidfd_open(getpid(), PidfdFlags::empty()).unwrap(),
            watch,
            Some(Purpose::Enroll),
            pair.device_key,
            pair.host_key_sha256,
            vec![7; 32],
        );
        reg.enroll(selected, peer, &lock, &catalog).unwrap();
        // Supply only the records produced by the local decisions. The
        // diskless guest exercises both actual signatures and both holds.
        reg.cancel();
        reg.check_device().unwrap();
        for s in
            [human(), agent()]
                .into_iter()
                .take(if matches!(case, "one" | "partial" | "lost") {
                    1
                } else {
                    2
                })
        {
            reg.last = s.credential;
            reg.records.push(Record {
                policy: s.policy,
                generation: s.credential,
                source: s.channel.source(),
                expires: Instant::now() + Duration::from_secs(30),
            });
        }
        match case {
            "lost" => {
                relay.shutdown(std::net::Shutdown::Both).unwrap();
                assert!(reg.check_device().is_err());
                drop(reg);
            }
            "partial" => assert!(reg.acknowledge(selected).is_err()),
            "no_receipt" => drop(reg),
            _ => reg.acknowledge(selected).unwrap(),
        }
        let digest = returned.try_recv().unwrap().close_checkpoint().unwrap();
        let (restored, _) = open(Some(digest));
        assert_eq!(restored.registered(pair).is_ok(), case == "two", "{case}");
        assert_eq!(restored.registered(single).is_ok(), case == "one", "{case}");
        if !matches!(case, "one" | "two") {
            assert!(restored.records.is_empty());
        }
    }
}
