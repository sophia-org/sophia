//! Sophia's golden records, and one-byte changes that must be refused.
use sophia_service_protocol::*;
use std::collections::HashMap;

const EPOCH: u64 = 7;
const GIB: u64 = 1 << 30;

fn golden() -> HashMap<&'static str, Vec<u8>> {
    include_str!("../../../spec/golden/sophia-service-files-v1.records")
        .lines()
        .filter(|line| !line.starts_with('#'))
        .map(|line| {
            let (name, hex) = line.split_once('|').unwrap();
            let bytes = (0..hex.len())
                .step_by(2)
                .map(|at| u8::from_str_radix(&hex[at..at + 2], 16).unwrap())
                .collect();
            (name, bytes)
        })
        .collect()
}

fn full() -> SystemFacts {
    SystemFacts {
        cpu_busy_permille: Some(375),
        logical_cpus: Some(12),
        memory: Some(Usage {
            total_bytes: 24 * GIB,
            used_bytes: 16 * GIB,
        }),
        swap: Some(Usage {
            total_bytes: 2 * GIB,
            used_bytes: 1 << 20,
        }),
    }
}

fn accepted(name: &str, bytes: &[u8]) -> bool {
    match name {
        "limits" => decode_limits(bytes, EPOCH).is_ok(),
        name if name.starts_with("system_") => decode_system(bytes, EPOCH).is_ok(),
        _ => decode_event(bytes, EPOCH).is_ok(),
    }
}

#[test]
fn golden_records_match() {
    let golden = golden();
    assert_eq!(golden.len(), 18, "a new record needs a check here");
    assert_eq!(
        decode_limits(&golden["limits"], EPOCH),
        Ok(Limits {
            assembly_timeout_ms: 12_000,
            ack_progress_timeout_ms: 2000
        })
    );
    for (name, state) in [
        ("system_available", State::Available(full())),
        ("system_waiting", State::Waiting),
        ("system_unsupported", State::Unsupported),
    ] {
        assert_eq!(decode_system(&golden[name], EPOCH), Ok((6, state)));
    }
    for (name, event) in [
        (
            "negotiated_provider",
            Event::Negotiated(Profile::Provider(Service::System)),
        ),
        ("negotiated_reader", Event::Negotiated(Profile::Reader)),
        ("refused", Event::Refused),
        (
            "submitted",
            Event::Submitted {
                submission: 11,
                candidate_kind: 257,
            },
        ),
        (
            "object_published",
            Event::SystemPublished {
                generation: 6,
                qid_path: 90,
            },
        ),
        (
            "demand_active",
            Event::Demand {
                generation: 3,
                active: true,
            },
        ),
        (
            "demand_inactive",
            Event::Demand {
                generation: 4,
                active: false,
            },
        ),
    ] {
        assert_eq!(decode_event(&golden[name], EPOCH), Ok((13, event)));
    }
    assert_eq!(
        encode_negotiate(EPOCH, 11).unwrap()[..],
        golden["negotiate"]
    );
    let first = SystemFacts {
        cpu_busy_permille: None,
        swap: Some(Usage {
            total_bytes: 0,
            used_bytes: 0,
        }),
        ..full()
    };
    for (name, state) in [
        ("snapshot_full", State::Available(full())),
        ("snapshot_first", State::Available(first)),
        ("snapshot_waiting", State::Waiting),
        ("snapshot_unsupported", State::Unsupported),
    ] {
        assert_eq!(
            encode_snapshot(EPOCH, 11, 3, state).unwrap()[..],
            golden[name]
        );
    }
    assert_eq!(encode_submit(EPOCH, 11, 88).unwrap()[..], golden["submit"]);
    assert_eq!(encode_ack(EPOCH, 13).unwrap()[..], golden["ack"]);
}

#[test]
fn changed_and_shortened_records_are_refused() {
    let golden = golden();
    let mut cases = 0;
    for line in include_str!("refusals.tsv")
        .lines()
        .filter(|line| !line.starts_with('#'))
    {
        let mut fields = line.split('\t');
        let name = fields.next().unwrap();
        let mut hex = || usize::from_str_radix(fields.next().unwrap(), 16).unwrap();
        let (at, value) = (hex(), hex() as u8);
        let mut bytes = golden[name].clone();
        assert!(accepted(name, &bytes));
        assert_ne!(bytes[at], value, "{line} changes nothing");
        bytes[at] = value;
        assert!(!accepted(name, &bytes), "{line}");
        cases += 1;
    }
    assert_eq!(cases, 61);
    for (name, bytes) in &golden {
        for length in 0..bytes.len() {
            assert!(!accepted(name, &bytes[..length]), "{name} at {length}");
        }
    }
}

#[test]
fn values_outside_the_contract_are_not_encoded() {
    let encode = |facts| encode_snapshot(EPOCH, 1, 1, State::Available(facts));
    let usage = |total_bytes, used_bytes| {
        Some(Usage {
            total_bytes,
            used_bytes,
        })
    };
    let none = SystemFacts::default();
    for facts in [
        none,
        SystemFacts {
            cpu_busy_permille: Some(1001),
            ..none
        },
        SystemFacts {
            logical_cpus: Some(0),
            ..none
        },
        SystemFacts {
            memory: usage(0, 0),
            ..none
        },
        SystemFacts {
            memory: usage(1, 2),
            ..none
        },
        SystemFacts {
            swap: usage(1, 2),
            ..none
        },
    ] {
        assert_eq!(encode(facts), Err(Invalid), "{facts:?}");
    }
    assert!(encode_snapshot(EPOCH, 1, 0, State::Waiting).is_err());
    assert!(encode_negotiate(0, 1).is_err() && encode_negotiate(1, 0).is_err());
    assert!(encode_submit(1, 1, 39).is_err() && encode_submit(1, 1, 1025).is_err());
    assert!(encode_ack(1, 0).is_err());
}

#[test]
fn the_api_line_is_exact() {
    let reader = b"sophia-service-files version=1 role=reader epoch=7 fd_transfer=none\n";
    let provider = Profile::Provider(Service::System);
    assert_eq!(decode_api(reader, Profile::Reader), Ok(7));
    assert_eq!(decode_api(reader, provider), Err(Invalid));
    for epoch in ["", "0", "07", "+7", "18446744073709551616"] {
        let line =
            format!("sophia-service-files version=1 role=reader epoch={epoch} fd_transfer=none\n");
        assert_eq!(decode_api(line.as_bytes(), Profile::Reader), Err(Invalid));
    }
    assert!(decode_api(&reader[..reader.len() - 1], Profile::Reader).is_err());
}
