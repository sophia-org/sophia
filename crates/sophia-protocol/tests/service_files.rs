//! Binds the service codec to its KDL, its golden records and its value rules.
//! Regenerate the golden file with SOPHIA_SERVICE_GOLDEN_WRITE=1. A change to
//! it is a change to the contract, and the SDKs copy both files.
#[path = "support/file_schema.rs"]
#[allow(dead_code)] // This fixed-size schema has no tails or surfaces.
mod file_schema;

use file_schema::*;
use sophia_protocol::service_files::*;

const SCHEMA: &str = include_str!("../../../protocol/sophia-service-files-v1.kdl");
const GOLDEN: &str = "../../protocol/golden/sophia-service-files-v1.records";
const EPOCH: u64 = 7;
const SUBMISSION: u64 = 11;
const SEQUENCE: u64 = 13;

fn full() -> SystemFacts {
    SystemFacts {
        cpu_busy_permille: Some(375),
        logical_cpus: Some(12),
        memory: Some(ServiceUsage {
            total_bytes: 25_769_803_776,
            used_bytes: 17_179_869_184,
        }),
        swap: Some(ServiceUsage {
            total_bytes: 2_147_483_648,
            used_bytes: 1_048_576,
        }),
    }
}

/// Two outputs with a level and mute, and one input that has neither.
fn sound() -> VolumeFacts {
    let device = |id, name| {
        Some(VolumeDevice {
            id,
            name: VolumeName::new(name).unwrap(),
        })
    };
    let mut output = VolumeEndpoint {
        default_device: Some(5),
        level_permille: Some(420),
        muted: Some(false),
        can_set_level: true,
        can_set_muted: true,
        can_set_default: true,
        ..Default::default()
    };
    output.devices[0] = device(4, "Speakers");
    output.devices[1] = device(5, "Écouteurs");
    let mut input = VolumeEndpoint {
        default_device: Some(5),
        ..Default::default()
    };
    input.devices[0] = device(5, "Microphone");
    VolumeFacts {
        linked: false,
        output,
        input,
    }
}

/// The name of a golden record, the KDL block of its body and its bytes.
fn records() -> Vec<(&'static str, &'static str, Vec<u8>)> {
    use ServiceState::{Available, Unsupported, Waiting};
    let object = |value| encode_service_file_object(EPOCH, value).unwrap();
    let event = |value| encode_service_file_event(EPOCH, SEQUENCE, value).unwrap();
    let candidate = |value| encode_service_file_candidate(EPOCH, SUBMISSION, value).unwrap();
    let system = |state| {
        object(ServiceFileObject::System {
            generation: 6,
            state,
        })
    };
    let snapshot = |state| {
        candidate(ServiceFileCandidate::SystemSnapshot {
            demand_generation: 3,
            state,
        })
    };
    // The first sample of a host that has no swap: no processor use yet.
    let first = SystemFacts {
        cpu_busy_permille: None,
        swap: Some(ServiceUsage {
            total_bytes: 0,
            used_bytes: 0,
        }),
        ..full()
    };
    let charge = BatteryFacts {
        charge_permille: Some(805),
        flow: Some(BatteryFlow::Discharging),
        external_power: Some(false),
        time_left_seconds: Some(9_240),
    };
    let held = BatteryFacts {
        flow: Some(BatteryFlow::Holding),
        external_power: Some(true),
        time_left_seconds: None,
        ..charge
    };
    let battery = |state| {
        object(ServiceFileObject::Battery {
            generation: 6,
            state,
        })
    };
    let battery_snapshot = |state| {
        candidate(ServiceFileCandidate::BatterySnapshot {
            demand_generation: 3,
            state,
        })
    };
    let volume = |state| {
        object(ServiceFileObject::Volume {
            generation: 6,
            target_generation: 2,
            state,
        })
    };
    let action = |change| VolumeAction {
        direction: VolumeDirection::Output,
        device: 5,
        change,
    };
    let act = |change| {
        candidate(ServiceFileCandidate::VolumeAction {
            target_generation: 2,
            action: action(change),
        })
    };
    let moving = NetworkFacts {
        connection: NetworkConnection::Wifi,
        received_bytes_per_second: Some(5_242_880),
        sent_bytes_per_second: Some(0),
    };
    let network = |state| {
        object(ServiceFileObject::Network {
            generation: 6,
            state,
        })
    };
    let network_snapshot = |state| {
        candidate(ServiceFileCandidate::NetworkSnapshot {
            demand_generation: 3,
            state,
        })
    };
    let unknown = |connection| {
        Available(NetworkFacts {
            connection,
            received_bytes_per_second: None,
            sent_bytes_per_second: None,
        })
    };
    let both = SessionFacts {
        can_lock: true,
        can_log_out: true,
    };
    let session = |state| {
        object(ServiceFileObject::Session {
            generation: 6,
            target_generation: 2,
            state,
        })
    };
    let only_off = PowerFacts {
        can_restart: false,
        can_shut_down: true,
    };
    let power = |state| {
        object(ServiceFileObject::Power {
            generation: 6,
            target_generation: 2,
            state,
        })
    };
    let power_snapshot = |state| {
        candidate(ServiceFileCandidate::PowerSnapshot {
            demand_generation: 3,
            state,
        })
    };
    let negotiated = |revision, profile| event(ServiceFileEvent::Negotiated { revision, profile });
    vec![
        (
            "limits",
            "Limits",
            object(ServiceFileObject::Limits(ServiceFileLimits::default())),
        ),
        ("system_available", "System", system(Available(full()))),
        ("system_waiting", "System", system(Waiting)),
        ("system_unsupported", "System", system(Unsupported)),
        (
            "negotiated_provider",
            "Negotiated",
            negotiated(1, ServiceProfile::Provider(ServiceId::System)),
        ),
        (
            "negotiated_reader",
            "Negotiated",
            negotiated(1, ServiceProfile::Reader),
        ),
        ("refused", "Refused", event(ServiceFileEvent::Refused)),
        (
            "submitted",
            "Submitted",
            event(ServiceFileEvent::Submitted {
                submission_id: SUBMISSION,
                candidate_kind: ServiceFileKind::SystemSnapshot,
            }),
        ),
        (
            "object_published",
            "ObjectPublished",
            event(ServiceFileEvent::ObjectPublished {
                service: ServiceId::System,
                generation: 6,
                qid_path: 90,
            }),
        ),
        (
            "demand_active",
            "Demand",
            event(ServiceFileEvent::Demand {
                generation: 3,
                active: true,
            }),
        ),
        (
            "demand_inactive",
            "Demand",
            event(ServiceFileEvent::Demand {
                generation: 4,
                active: false,
            }),
        ),
        (
            "negotiate",
            "Negotiate",
            candidate(ServiceFileCandidate::Negotiate {
                minimum_revision: 1,
                maximum_revision: 1,
            }),
        ),
        (
            "snapshot_full",
            "SystemSnapshot",
            snapshot(Available(full())),
        ),
        (
            "snapshot_first",
            "SystemSnapshot",
            snapshot(Available(first)),
        ),
        ("snapshot_waiting", "SystemSnapshot", snapshot(Waiting)),
        (
            "snapshot_unsupported",
            "SystemSnapshot",
            snapshot(Unsupported),
        ),
        (
            "submit",
            "submit",
            ServiceFileSubmit {
                connection_epoch: EPOCH,
                submission_id: SUBMISSION,
                candidate_bytes: 88,
            }
            .encode()
            .unwrap()
            .to_vec(),
        ),
        (
            "ack",
            "ack",
            ServiceFileAck {
                connection_epoch: EPOCH,
                sequence: SEQUENCE,
            }
            .encode()
            .unwrap()
            .to_vec(),
        ),
        // Revision 2. The records above keep their bytes.
        ("battery_available", "Battery", battery(Available(charge))),
        ("battery_holding", "Battery", battery(Available(held))),
        ("battery_waiting", "Battery", battery(Waiting)),
        ("battery_unsupported", "Battery", battery(Unsupported)),
        (
            "negotiated_battery_provider",
            "Negotiated",
            negotiated(2, ServiceProfile::Provider(ServiceId::Battery)),
        ),
        (
            "negotiated_reader_2",
            "Negotiated",
            negotiated(2, ServiceProfile::Reader),
        ),
        (
            "battery_submitted",
            "Submitted",
            event(ServiceFileEvent::Submitted {
                submission_id: SUBMISSION,
                candidate_kind: ServiceFileKind::BatterySnapshot,
            }),
        ),
        (
            "battery_published",
            "ObjectPublished",
            event(ServiceFileEvent::ObjectPublished {
                service: ServiceId::Battery,
                generation: 6,
                qid_path: 91,
            }),
        ),
        (
            "negotiate_2",
            "Negotiate",
            candidate(ServiceFileCandidate::Negotiate {
                minimum_revision: 1,
                maximum_revision: 2,
            }),
        ),
        (
            "battery_snapshot",
            "BatterySnapshot",
            battery_snapshot(Available(charge)),
        ),
        (
            "battery_snapshot_unsupported",
            "BatterySnapshot",
            battery_snapshot(Unsupported),
        ),
        // Revision 3.
        ("volume_available", "Volume", volume(Available(sound()))),
        (
            "volume_linked",
            "Volume",
            volume(Available(VolumeFacts {
                linked: true,
                ..sound()
            })),
        ),
        ("volume_waiting", "Volume", volume(Waiting)),
        (
            "negotiated_volume_provider",
            "Negotiated",
            negotiated(3, ServiceProfile::Provider(ServiceId::Volume)),
        ),
        (
            "volume_published",
            "ObjectPublished",
            event(ServiceFileEvent::ObjectPublished {
                service: ServiceId::Volume,
                generation: 6,
                qid_path: 92,
            }),
        ),
        (
            "volume_snapshot",
            "VolumeSnapshot",
            candidate(ServiceFileCandidate::VolumeSnapshot {
                demand_generation: 3,
                state: Available(sound()),
            }),
        ),
        (
            "volume_snapshot_unsupported",
            "VolumeSnapshot",
            candidate(ServiceFileCandidate::VolumeSnapshot {
                demand_generation: 3,
                state: Unsupported,
            }),
        ),
        ("set_level", "VolumeAction", act(VolumeChange::Level(375))),
        ("set_mute", "VolumeAction", act(VolumeChange::Muted(true))),
        ("set_default", "VolumeAction", act(VolumeChange::Default)),
        (
            "perform",
            "Perform",
            event(ServiceFileEvent::Perform {
                action_id: 2,
                action: action(VolumeChange::Level(375)),
            }),
        ),
        (
            "outcome_done",
            "ActionOutcome",
            candidate(ServiceFileCandidate::ActionOutcome {
                action_id: 2,
                outcome: ActionOutcome::Done,
            }),
        ),
        (
            "result_unknown",
            "ActionResult",
            event(ServiceFileEvent::ActionResult {
                submission_id: SUBMISSION,
                outcome: ActionOutcome::Unknown,
            }),
        ),
        // Revision 4.
        ("network_available", "Network", network(Available(moving))),
        (
            "network_disconnected",
            "Network",
            network(unknown(NetworkConnection::Disconnected)),
        ),
        ("network_waiting", "Network", network(Waiting)),
        ("network_unsupported", "Network", network(Unsupported)),
        (
            "negotiated_network_provider",
            "Negotiated",
            negotiated(4, ServiceProfile::Provider(ServiceId::Network)),
        ),
        (
            "network_published",
            "ObjectPublished",
            event(ServiceFileEvent::ObjectPublished {
                service: ServiceId::Network,
                generation: 6,
                qid_path: 93,
            }),
        ),
        (
            "network_snapshot",
            "NetworkSnapshot",
            network_snapshot(Available(moving)),
        ),
        (
            "network_snapshot_first",
            "NetworkSnapshot",
            network_snapshot(unknown(NetworkConnection::Wired)),
        ),
        (
            "network_snapshot_waiting",
            "NetworkSnapshot",
            network_snapshot(Waiting),
        ),
        // Revision 5.
        ("session_available", "Session", session(Available(both))),
        (
            "session_none",
            "Session",
            session(Available(SessionFacts::default())),
        ),
        ("session_waiting", "Session", session(Waiting)),
        (
            "session_published",
            "ObjectPublished",
            event(ServiceFileEvent::ObjectPublished {
                service: ServiceId::Session,
                generation: 6,
                qid_path: 94,
            }),
        ),
        (
            "lock",
            "SessionAction",
            candidate(ServiceFileCandidate::SessionAction {
                target_generation: 2,
                action: SessionAction::Lock,
            }),
        ),
        (
            "log_out",
            "SessionAction",
            candidate(ServiceFileCandidate::SessionAction {
                target_generation: 2,
                action: SessionAction::LogOut,
            }),
        ),
        ("power_available", "Power", power(Available(only_off))),
        ("power_waiting", "Power", power(Waiting)),
        ("power_unsupported", "Power", power(Unsupported)),
        (
            "negotiated_power_provider",
            "Negotiated",
            negotiated(5, ServiceProfile::Provider(ServiceId::Power)),
        ),
        (
            "power_published",
            "ObjectPublished",
            event(ServiceFileEvent::ObjectPublished {
                service: ServiceId::Power,
                generation: 6,
                qid_path: 95,
            }),
        ),
        (
            "power_snapshot",
            "PowerSnapshot",
            power_snapshot(Available(only_off)),
        ),
        (
            "power_snapshot_none",
            "PowerSnapshot",
            power_snapshot(Available(PowerFacts::default())),
        ),
        (
            "power_snapshot_unsupported",
            "PowerSnapshot",
            power_snapshot(Unsupported),
        ),
        (
            "restart",
            "PowerAction",
            candidate(ServiceFileCandidate::PowerAction {
                target_generation: 2,
                action: PowerAction::Restart,
            }),
        ),
        (
            "shut_down",
            "PowerAction",
            candidate(ServiceFileCandidate::PowerAction {
                target_generation: 2,
                action: PowerAction::ShutDown,
            }),
        ),
        (
            "perform_power",
            "PerformPower",
            event(ServiceFileEvent::PerformPower {
                action_id: 2,
                action: PowerAction::ShutDown,
            }),
        ),
        // Revision 6.
        (
            "theme_available",
            "Theme",
            content(ServiceId::Theme, contents(b"accent \"#7aa2f7\"\n")),
        ),
        ("theme_waiting", "Theme", content(ServiceId::Theme, Waiting)),
        // Not text: the bytes are the operator's, whatever they are.
        (
            "settings_available",
            "Settings",
            content(ServiceId::Settings, contents(&[0, 0xff, 10])),
        ),
        (
            "settings_empty",
            "Settings",
            content(ServiceId::Settings, contents(b"")),
        ),
        (
            "settings_waiting",
            "Settings",
            content(ServiceId::Settings, Waiting),
        ),
        (
            "theme_published",
            "ObjectPublished",
            event(ServiceFileEvent::ObjectPublished {
                service: ServiceId::Theme,
                generation: 6,
                qid_path: 96,
            }),
        ),
        (
            "settings_published",
            "ObjectPublished",
            event(ServiceFileEvent::ObjectPublished {
                service: ServiceId::Settings,
                generation: 6,
                qid_path: 97,
            }),
        ),
        (
            "negotiated_reader_6",
            "Negotiated",
            negotiated(6, ServiceProfile::Reader),
        ),
    ]
}

fn contents(bytes: &[u8]) -> ServiceState<ServiceContent<'_>> {
    ServiceState::Available(ServiceContent { version: 4, bytes })
}

fn content(service: ServiceId, state: ServiceState<ServiceContent<'_>>) -> Vec<u8> {
    encode_service_file_content(
        EPOCH,
        ServiceFileContent {
            service,
            generation: 6,
            state,
        },
    )
    .unwrap()
}

/// Decodes a record of the named block and encodes the result again.
fn reencode(block: &str, bytes: &[u8]) -> Option<Vec<u8>> {
    match block {
        "submit" => Some(ServiceFileSubmit::decode(bytes).ok()?.encode().ok()?.into()),
        "ack" => Some(ServiceFileAck::decode(bytes).ok()?.encode().ok()?.into()),
        "Limits" | "System" | "Battery" | "Volume" | "Network" | "Session" | "Power" => {
            let (header, value) = decode_service_file_object(bytes).ok()?;
            encode_service_file_object(header.connection_epoch, value).ok()
        }
        "Theme" | "Settings" => {
            let (header, value) = decode_service_file_content(bytes).ok()?;
            encode_service_file_content(header.connection_epoch, value).ok()
        }
        "Negotiate" | "SystemSnapshot" | "BatterySnapshot" | "VolumeSnapshot" | "VolumeAction"
        | "ActionOutcome" | "NetworkSnapshot" | "PowerSnapshot" | "SessionAction"
        | "PowerAction" => {
            let (header, value) = decode_service_file_candidate(bytes).ok()?;
            encode_service_file_candidate(header.connection_epoch, header.submission_id, value).ok()
        }
        _ => {
            let (header, value) = decode_service_file_event(bytes).ok()?;
            encode_service_file_event(header.connection_epoch, header.sequence, value).ok()
        }
    }
}

fn fields_of(schema: &Schema, block: &str) -> Vec<(usize, Field)> {
    let mut parts = vec![(block, 0)];
    if !matches!(block, "submit" | "ack") {
        parts = vec![("header", 0), (block, SERVICE_FILE_HEADER_BYTES)];
    }
    parts
        .into_iter()
        .flat_map(|(name, base)| {
            schema.blocks[name].1.iter().flat_map(move |field| {
                let at = base + field.offset;
                let Some((row, count)) = &field.row else {
                    return vec![(at, field.clone())];
                };
                let (size, columns) = &schema.blocks[row];
                (0..*count)
                    .flat_map(|index| {
                        columns
                            .iter()
                            .map(move |column| (at + index * size + column.offset, column.clone()))
                    })
                    .collect()
            })
        })
        // Names are wider than the checker reads. `no_byte_is_ignored` covers them.
        .filter(|(_, field)| field.constrained())
        .collect()
}

#[test]
fn golden_records_are_canonical() {
    let mut text = String::from(
        "# @generated by sophia-protocol tests/service_files.rs; do not edit.\n# record-name|record-hex\n",
    );
    for (name, block, bytes) in records() {
        assert_eq!(reencode(block, &bytes).as_ref(), Some(&bytes), "{name}");
        let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
        text.push_str(&format!("{name}|{hex}\n"));
    }
    if std::env::var_os("SOPHIA_SERVICE_GOLDEN_WRITE").is_some() {
        std::fs::write(GOLDEN, &text).unwrap();
    }
    assert_eq!(std::fs::read_to_string(GOLDEN).unwrap(), text);
}

#[test]
fn codec_matches_every_declared_kind_and_size() {
    let schema = Schema::parse(SCHEMA);
    let mut seen = std::collections::BTreeSet::new();
    for (name, block, bytes) in records() {
        if matches!(block, "submit" | "ack") {
            assert_eq!(bytes.len(), schema.size(block), "{name}");
            continue;
        }
        let (header, body) = decode_service_file_record(&bytes).unwrap();
        assert_eq!(schema.kinds[block].1, header.kind as u16, "{name}");
        let mut size = schema.size(block);
        if matches!(block, "Theme" | "Settings") {
            let [(row, count)] = &schema.tail(block)[..] else {
                panic!("{block} has one row");
            };
            size += schema.size(row) * get(body, 16, schema.field(block, count)) as usize;
        }
        assert_eq!(size, body.len(), "{name}");
        seen.insert(block);
    }
    assert_eq!(
        seen.len(),
        schema.kinds.len(),
        "a kind has no golden record"
    );
}

#[test]
fn every_declared_rule_is_enforced() {
    let schema = Schema::parse(SCHEMA);
    let mut checked = 0;
    for (name, block, bytes) in records() {
        for (at, field) in fields_of(&schema, block) {
            assert!(satisfies(&field, get(&bytes, at, &field)), "{name}");
            for value in violations(&field) {
                let mut changed = bytes.clone();
                put(&mut changed, at, &field, value);
                assert_eq!(
                    reencode(block, &changed),
                    None,
                    "{name}.{} accepted {value}",
                    field.name
                );
                checked += 1;
            }
        }
    }
    assert!(checked > 100, "only {checked} violations were tried");
}

/// No change to any single byte may be accepted and then lost: a decoder that
/// ignored a byte would re-encode the record without it.
#[test]
fn no_byte_is_ignored() {
    for (name, block, bytes) in records() {
        for at in 0..bytes.len() {
            for bit in 0..8 {
                let mut changed = bytes.clone();
                changed[at] ^= 1 << bit;
                if let Some(again) = reencode(block, &changed) {
                    assert_eq!(again, changed, "{name} byte {at} bit {bit}");
                }
            }
        }
    }
}

#[test]
fn truncated_and_extended_records_are_refused() {
    for (name, block, bytes) in records() {
        for length in 0..bytes.len() {
            assert_eq!(reencode(block, &bytes[..length]), None, "{name} {length}");
        }
        let mut longer = bytes.clone();
        longer.push(0);
        assert_eq!(reencode(block, &longer), None, "{name} extended");
        if !matches!(block, "submit" | "ack") {
            let total = longer.len() as u32;
            longer[..4].copy_from_slice(&total.to_le_bytes());
            assert_eq!(reencode(block, &longer), None, "{name} relabelled");
        }
    }
}

#[test]
fn contradictory_facts_are_refused() {
    let usage = |total_bytes, used_bytes| {
        Some(ServiceUsage {
            total_bytes,
            used_bytes,
        })
    };
    let refused = [
        SystemFacts::default(),
        SystemFacts {
            cpu_busy_permille: Some(1001),
            ..full()
        },
        SystemFacts {
            logical_cpus: Some(0),
            ..full()
        },
        SystemFacts {
            memory: usage(0, 0),
            ..full()
        },
        SystemFacts {
            memory: usage(8, 9),
            ..full()
        },
        SystemFacts {
            swap: usage(0, 1),
            ..full()
        },
    ];
    for facts in refused {
        let state = ServiceState::Available(facts);
        let object = ServiceFileObject::System {
            generation: 1,
            state,
        };
        assert!(
            encode_service_file_object(EPOCH, object).is_err(),
            "{facts:?}"
        );
    }

    // The same contradictions, written by a peer that does not use this codec.
    let records = records();
    let bytes = |wanted| {
        let (_, block, bytes) = records.iter().find(|(name, ..)| *name == wanted).unwrap();
        (*block, bytes.clone())
    };
    let body = SERVICE_FILE_HEADER_BYTES;
    for (name, at, value) in [
        ("system_available", body + 8, 2),          // waiting, with facts
        ("system_available", body + 16, 0),         // available, with no facts
        ("system_available", body + 16, 14),        // processor use without its bit
        ("system_waiting", body + 8, 1),            // available, with no facts
        ("system_waiting", body + 10, 1),           // a fact without its bit
        ("system_available", body + 24, 0),         // memory in use exceeds the total
        ("negotiated_reader", body + 4, 1),         // a reader assigned a service
        ("negotiated_provider", body + 4, 0),       // a provider without one
        ("limits", 16, 1),                          // an object with a submission
        ("demand_active", 16, 1),                   // an event with a submission
        ("negotiate", 24, 1),                       // a candidate with a sequence
        ("battery_waiting", body + 8, 1),           // available, with no facts
        ("battery_available", body + 8, 2),         // waiting, with facts
        ("battery_available", body + 12, 0),        // a present flow without a value
        ("battery_available", body + 12, 3),        // time left when full
        ("battery_available", body + 16, 13),       // flow without its bit
        ("negotiated_battery_provider", body, 1),   // battery on revision 1
        ("negotiated_volume_provider", body, 2),    // volume on revision 2
        ("volume_waiting", body + 8, 1),            // available, with no devices
        ("volume_waiting", body + 10, 1),           // linked while waiting
        ("volume_waiting", body + 20, 1),           // changeable while waiting
        ("volume_available", body + 8, 2),          // waiting, with facts
        ("volume_available", body + 12, 1),         // a device after the count
        ("volume_available", body + 12, 3),         // a counted device that is zero
        ("volume_available", body + 16, 0b100_110), // a level without its bit
        ("volume_available", body + 16, 0b000_111), // an input default without its bit
        ("volume_available", body + 20, 0b001_111), // an absent level that can change
        ("volume_available", body + 40, 9),         // a default that is not listed
        ("volume_available", body + 48, 5),         // the same identifier twice
        ("volume_available", body + 52, 9),         // a name with a zero in it
        ("volume_available", body + 56, 0xff),      // a name that is not UTF-8
        ("volume_available", body + 56, 10),        // a control character
        ("volume_linked", body + 40, 4),            // linked, with two defaults
        ("set_mute", body + 16, 2),                 // neither on nor off
        ("set_default", body + 16, 1),              // a choice with a value
        ("negotiated_network_provider", body, 3),   // network on revision 3
        ("network_waiting", body + 10, 1),          // a connection while waiting
        ("network_available", body + 8, 2),         // waiting, with facts
        ("network_available", body + 10, 0),        // available, without a connection
        ("network_available", body + 10, 1),        // speeds without a connection
        ("network_available", body + 16, 2),        // a speed without its bit
        ("network_disconnected", body + 16, 1),     // zero speed without a connection
        ("negotiated_power_provider", body, 4),     // power on revision 4
        ("negotiated_power_provider", body + 4, 5), // a provider of session
        ("session_available", body + 8, 2),         // waiting, with an action
        ("power_available", body + 8, 3),           // unsupported, with an action
        ("theme_available", body + 8, 2),           // waiting, with contents
        ("theme_available", body + 24, 0),          // contents without a version
        ("theme_waiting", body + 8, 1),             // available, without a version
        ("theme_waiting", body + 24, 1),            // waiting, with a version
        ("settings_empty", body + 8, 2),            // waiting, with a version
        ("settings_available", body + 16, 2),       // a byte after the contents
        ("settings_available", body + 16, 4),       // a byte short
        ("theme_available", 6, 7),                  // contents in another object
    ] {
        let (block, mut changed) = bytes(name);
        if (name, at) == ("system_available", body + 24) {
            changed[at..at + 8].fill(0);
        }
        changed[at] = value;
        assert_eq!(reencode(block, &changed), None, "{name} at {at}");
    }
}

#[test]
fn contents_have_one_size_limit_and_no_provider() {
    let full = vec![7; SERVICE_FILE_MAX_CONTENT_BYTES + 1];
    let encode = |service, state| {
        encode_service_file_content(
            EPOCH,
            ServiceFileContent {
                service,
                generation: 1,
                state,
            },
        )
    };
    let largest = encode(ServiceId::Theme, contents(&full[1..])).unwrap();
    let schema = Schema::parse(SCHEMA);
    assert_eq!(largest.len(), SERVICE_FILE_MAX_CONTENT_RECORD_BYTES);
    assert_eq!(
        integer(&schema.root, "max-record-bytes"),
        Some(largest.len() as i128)
    );
    assert_eq!(reencode("Theme", &largest).as_ref(), Some(&largest));
    assert!(encode(ServiceId::Theme, contents(&full)).is_err());
    // One byte more, consistently labelled by a peer that has no such limit.
    let mut longer = largest;
    longer.push(7);
    let total = longer.len() as u32;
    longer[..4].copy_from_slice(&total.to_le_bytes());
    longer[SERVICE_FILE_HEADER_BYTES + 16..][..4]
        .copy_from_slice(&(SERVICE_FILE_MAX_CONTENT_BYTES as u32 + 1).to_le_bytes());
    assert_eq!(reencode("Theme", &longer), None);

    assert!(encode(ServiceId::Settings, ServiceState::Unsupported).is_err());
    assert!(encode(ServiceId::System, ServiceState::Waiting).is_err());
    for service in [ServiceId::Session, ServiceId::Theme, ServiceId::Settings] {
        let event = ServiceFileEvent::Negotiated {
            revision: SERVICE_FILE_REVISION,
            profile: ServiceProfile::Provider(service),
        };
        assert!(encode_service_file_event(EPOCH, SEQUENCE, event).is_err());
    }
}
