//! What a checkpoint keeps of the demo permission.
#![cfg(test)]
use super::*;

#[test]
fn a_saved_demo_enrollment_returns_as_the_demo_and_nothing_wider() {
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
        window_access: Some(WindowAccess::Demo),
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
    // The byte before consent, inspection and the empty catalog.
    let catalog = encode_admin_catalog(&policy.commands).unwrap().len();
    let tag = bytes.len() - catalog - 4 - 8 - 1 - 1;
    assert_eq!(bytes[tag], 14);
    for other in (0..=u8::MAX).filter(|tag| *tag != 14) {
        let mut changed = bytes.clone();
        changed[tag] = other;
        assert!(restore(&changed).is_err(), "tag {other}");
    }
}
