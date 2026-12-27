//! What a checkpoint keeps of the demo permission.
#![cfg(test)]
use super::*;

#[test]
fn a_saved_demo_enrollment_returns_as_the_demo_and_nothing_wider() {
    let steps = DemoSteps {
        recipe: RecipeName::new("demo").unwrap(),
        size: (540, 352),
        click: (410, 260),
    };
    let policy = Policy {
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
    };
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
