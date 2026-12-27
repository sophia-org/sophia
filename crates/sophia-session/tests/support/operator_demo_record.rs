//! What a checkpoint keeps of the demo permission.
#![cfg(test)]
use super::*;

fn policy() -> Policy {
    let steps = DemoSteps {
        recipe: RecipeName::new("demo").unwrap(),
        size: (540, 352),
        click: (410, 260),
    };
    Policy {
        principal: Principal::ConfinedAgent(NonZeroU64::MIN),
        key: [7; 32],
        expires_unix: u64::from(u32::MAX),
        profile: OperatorProfile::Isolated,
        consent: AssistantConsent::AskEveryTime,
        commands: ControlCatalog {
            generation: 5,
            commands: Vec::new(),
        },
        inspection: None,
        window_access: Some(WindowAccess::Demo(steps)),
        desktop_access: None,
    }
}

#[test]
fn a_saved_demo_enrollment_returns_as_the_demo_and_nothing_wider() {
    let policy = policy();
    let source = EnrollmentSource::Launch {
        principal: 77,
        namespace: 2,
        audience: 2,
    };
    let saved = Snapshot {
        last: 1,
        retired: Vec::new(),
        records: vec![Record {
            policy: policy.clone(),
            source,
            generation: 1,
            expires: Instant::now(),
        }],
    };
    let restore = |bytes: &[u8]| {
        Snapshot::decode(Desktop::Personal, bytes, Sha256::digest(bytes).into())
            .map(|snapshot| snapshot.records)
    };
    let bytes = saved.encode(Desktop::Personal).unwrap();
    let [record] = &restore(&bytes).unwrap()[..] else {
        panic!("one record")
    };
    assert!(record.policy == policy && record.source == source);
    // The byte before the steps, consent, inspection and the empty catalog.
    let catalog = encode_admin_catalog(&policy.commands).unwrap().len();
    let steps = bytes.len() - catalog - 4 - 8 - 1 - DemoSteps::BYTES;
    let tag = steps - 1;
    assert_eq!(bytes[tag], 14);
    for other in (0..=u8::MAX).filter(|tag| *tag != 14) {
        let mut changed = bytes.clone();
        changed[tag] = other;
        assert!(restore(&changed).is_err(), "tag {other}");
    }
    for (what, at, value) in [
        ("a name no recipe has", 0, b'D'),
        ("something after the name", 63, 1),
        ("a click outside the window", 75, 1),
    ] {
        let mut changed = bytes.clone();
        changed[steps + at] = value;
        assert!(restore(&changed).is_err(), "{what}");
    }
    let end = steps + DemoSteps::BYTES;
    for (what, range, put) in [
        ("no steps", steps..end, 0),
        ("a byte less", end - 1..end, 0),
        ("a byte more", end..end, 1),
        ("a byte after the record", bytes.len()..bytes.len(), 1),
    ] {
        let mut changed = bytes.clone();
        changed.splice(range, vec![0; put]);
        assert!(restore(&changed).is_err(), "{what}");
    }
}

#[cfg(feature = "assistant-login")]
#[test]
fn an_agent_goes_on_only_with_the_target_that_it_knows() {
    let first = Statement {
        purpose: Purpose::Enroll,
        seat: [1; 32],
        session: 1,
        attempt: 1,
        credential: 1,
        lock_epoch: 0,
        desktop: Desktop::Personal,
        policy: policy(),
        channel: Channel::Launch {
            principal: 77,
            namespace: 2,
            launch: 1,
            audience: 2,
        },
        lease_ms: 0,
        window: None,
    };
    let mut next = first.clone();
    next.attempt = 2;
    assert!(action::continues(&first, &next));
    let mut steps = next.policy.demo().unwrap();
    steps.click.0 += 1;
    next.policy.window_access = Some(WindowAccess::Demo(steps));
    assert!(!action::continues(&first, &next));
}

#[test]
fn a_login_offers_only_an_assistant_or_the_demo() {
    let mut policy = policy();
    assert!(policy.offered_by_login());
    policy.window_access = None;
    policy.commands.commands = vec![sophia_protocol::ControlCommand {
        owner: sophia_protocol::ControlOwner::Policy,
        name: "focus-next".into(),
    }];
    policy.profile = OperatorProfile::Assistant;
    assert!(policy.offered_by_login());
    policy.profile = OperatorProfile::Operator;
    assert!(policy.eligible(Desktop::Personal) && !policy.offered_by_login());
}
