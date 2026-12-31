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
        "battery_available" | "battery_holding" | "battery_waiting" | "battery_unsupported" => {
            decode_battery(bytes, EPOCH).is_ok()
        }
        "volume_available" | "volume_linked" | "volume_waiting" => {
            decode_volume(bytes, EPOCH).is_ok()
        }
        "network_available"
        | "network_disconnected"
        | "network_waiting"
        | "network_unsupported" => decode_network(bytes, EPOCH).is_ok(),
        "session_available" | "session_none" | "session_waiting" => {
            decode_session(bytes, EPOCH).is_ok()
        }
        "power_available" | "power_waiting" | "power_unsupported" => {
            decode_power(bytes, EPOCH).is_ok()
        }
        "theme_available" | "theme_waiting" => {
            decode_contents(bytes, EPOCH, Service::Theme).is_ok()
        }
        "settings_available" | "settings_empty" | "settings_waiting" => {
            decode_contents(bytes, EPOCH, Service::Settings).is_ok()
        }
        _ => decode_event(bytes, EPOCH).is_ok(),
    }
}

#[test]
fn golden_records_match() {
    let golden = golden();
    assert_eq!(golden.len(), 76, "a new record needs a check here");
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
            Event::Negotiated {
                revision: 1,
                profile: Profile::Provider(Service::System),
            },
        ),
        (
            "negotiated_battery_provider",
            Event::Negotiated {
                revision: 2,
                profile: Profile::Provider(Service::Battery),
            },
        ),
        (
            "negotiated_reader",
            Event::Negotiated {
                revision: 1,
                profile: Profile::Reader,
            },
        ),
        (
            "negotiated_reader_2",
            Event::Negotiated {
                revision: 2,
                profile: Profile::Reader,
            },
        ),
        (
            "battery_submitted",
            Event::Submitted {
                submission: 11,
                candidate_kind: 258,
            },
        ),
        (
            "battery_published",
            Event::ObjectPublished {
                service: Service::Battery,
                generation: 6,
                qid_path: 91,
            },
        ),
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
            Event::ObjectPublished {
                service: Service::System,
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
    // The same record as the golden `negotiate_2`, offering four revisions more.
    let mut offer = golden["negotiate_2"].clone();
    offer[34] = 6;
    assert_eq!(encode_negotiate(EPOCH, 11).unwrap()[..], offer);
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

fn charge() -> BatteryFacts {
    BatteryFacts {
        charge_permille: Some(805),
        flow: Some(BatteryFlow::Discharging),
        external_power: Some(false),
        time_left_seconds: Some(9240),
    }
}

#[test]
fn battery_records_match() {
    let golden = golden();
    let held = BatteryFacts {
        flow: Some(BatteryFlow::Holding),
        external_power: Some(true),
        time_left_seconds: None,
        ..charge()
    };
    for (name, state) in [
        ("battery_available", State::Available(charge())),
        ("battery_holding", State::Available(held)),
        ("battery_waiting", State::Waiting),
        ("battery_unsupported", State::Unsupported),
    ] {
        assert_eq!(decode_battery(&golden[name], EPOCH), Ok((6, state)));
    }
    for (name, state) in [
        ("battery_snapshot", State::Available(charge())),
        ("battery_snapshot_unsupported", State::Unsupported),
    ] {
        assert_eq!(
            encode_battery_snapshot(EPOCH, 11, 3, state).unwrap()[..],
            golden[name]
        );
    }
}

#[test]
fn battery_values_outside_the_contract_are_not_encoded() {
    let encode = |facts| encode_battery_snapshot(EPOCH, 1, 1, State::Available(facts));
    assert!(encode(charge()).is_ok());
    for facts in [
        BatteryFacts::default(),
        BatteryFacts {
            charge_permille: Some(1001),
            ..charge()
        },
        // Nothing is left to wait for.
        BatteryFacts {
            flow: Some(BatteryFlow::Full),
            ..charge()
        },
        BatteryFacts {
            flow: None,
            ..charge()
        },
    ] {
        assert_eq!(encode(facts), Err(Invalid), "{facts:?}");
    }
    assert!(encode_battery_snapshot(EPOCH, 1, 0, State::Waiting).is_err());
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
    assert_eq!(cases, 193);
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

fn sound() -> VolumeFacts {
    let device = |id, name: &str| Device {
        id,
        name: name.into(),
    };
    VolumeFacts {
        linked: false,
        output: Endpoint {
            default: Some(5),
            level_permille: Some(420),
            muted: Some(false),
            can_set_level: true,
            can_set_mute: true,
            can_set_default: true,
            devices: vec![device(4, "Speakers"), device(5, "Écouteurs")],
        },
        input: Endpoint {
            default: Some(5),
            devices: vec![device(5, "Microphone")],
            ..Endpoint::default()
        },
    }
}

#[test]
fn volume_records_match() {
    let golden = golden();
    let linked = VolumeFacts {
        linked: true,
        ..sound()
    };
    for (name, state) in [
        ("volume_available", State::Available(sound())),
        ("volume_linked", State::Available(linked)),
        ("volume_waiting", State::Waiting),
    ] {
        let volume = Volume {
            generation: 6,
            target_generation: 2,
            state,
        };
        assert_eq!(decode_volume(&golden[name], EPOCH), Ok(volume));
    }
    for (name, state) in [
        ("volume_snapshot", State::Available(sound())),
        ("volume_snapshot_unsupported", State::Unsupported),
    ] {
        let bytes = encode_volume_snapshot(EPOCH, 11, 3, &state).unwrap();
        assert_eq!(bytes[..], golden[name]);
    }
    let action = |change| Action {
        direction: Direction::Output,
        device: 5,
        change,
    };
    for (name, change) in [
        ("set_level", Change::Level(375)),
        ("set_mute", Change::Mute(true)),
        ("set_default", Change::Default),
    ] {
        let bytes = encode_volume_action(EPOCH, 11, 2, action(change)).unwrap();
        assert_eq!(bytes[..], golden[name]);
    }
    assert_eq!(
        encode_action_outcome(EPOCH, 11, 2, ActionOutcome::Done).unwrap()[..],
        golden["outcome_done"]
    );
    for (name, event) in [
        (
            "negotiated_volume_provider",
            Event::Negotiated {
                revision: 3,
                profile: Profile::Provider(Service::Volume),
            },
        ),
        (
            "volume_published",
            Event::ObjectPublished {
                service: Service::Volume,
                generation: 6,
                qid_path: 92,
            },
        ),
        (
            "perform",
            Event::Perform {
                id: 2,
                action: action(Change::Level(375)),
            },
        ),
        (
            "result_unknown",
            Event::ActionResult {
                submission: 11,
                outcome: ActionOutcome::Unknown,
            },
        ),
    ] {
        assert_eq!(decode_event(&golden[name], EPOCH), Ok((13, event)));
    }
}

#[test]
fn volume_values_outside_the_contract_are_not_encoded() {
    type Edit = fn(&mut VolumeFacts);
    let edits: [Edit; 13] = [
        |facts| *facts = VolumeFacts::default(),
        |facts| facts.output.level_permille = Some(1001),
        |facts| facts.output.default = Some(9),
        |facts| facts.output.default = None,
        |facts| facts.output.devices[0].id = 5,
        |facts| facts.output.devices[0].id = 0,
        |facts| facts.output.devices[0].name.clear(),
        |facts| facts.output.devices[0].name = "x".repeat(49),
        |facts| facts.output.devices[0].name = "a\nb".into(),
        |facts| facts.input.can_set_level = true,
        |facts| facts.input.can_set_mute = true,
        |facts| {
            let device = |id| Device {
                id,
                name: "x".into(),
            };
            facts.output.devices = (1..=9).map(device).collect();
        },
        |facts| {
            facts.linked = true;
            facts.output.default = Some(4);
        },
    ];
    for (at, edit) in edits.into_iter().enumerate() {
        let mut facts = sound();
        edit(&mut facts);
        let state = State::Available(facts);
        assert!(
            encode_volume_snapshot(7, 1, 1, &state).is_err(),
            "edit {at}"
        );
    }
    let act = |device, change| {
        let action = Action {
            direction: Direction::Input,
            device,
            change,
        };
        encode_volume_action(7, 1, 1, action)
    };
    assert!(act(5, Change::Level(1000)).is_ok());
    assert!(act(5, Change::Level(1001)).is_err() && act(0, Change::Default).is_err());
    assert!(encode_action_outcome(7, 1, 1, ActionOutcome::Unknown).is_err());
}

#[test]
fn network_records_match() {
    let golden = golden();
    let moving = NetworkFacts {
        connection: Connection::Wifi,
        received_bytes_per_second: Some(5 << 20),
        sent_bytes_per_second: Some(0),
    };
    let unknown = |connection| NetworkFacts {
        connection,
        received_bytes_per_second: None,
        sent_bytes_per_second: None,
    };
    for (name, state) in [
        ("network_available", State::Available(moving)),
        (
            "network_disconnected",
            State::Available(unknown(Connection::Disconnected)),
        ),
        ("network_waiting", State::Waiting),
        ("network_unsupported", State::Unsupported),
    ] {
        assert_eq!(decode_network(&golden[name], EPOCH), Ok((6, state)));
    }
    for (name, state) in [
        ("network_snapshot", State::Available(moving)),
        (
            "network_snapshot_first",
            State::Available(unknown(Connection::Wired)),
        ),
        ("network_snapshot_waiting", State::Waiting),
    ] {
        let bytes = encode_network_snapshot(EPOCH, 11, 3, state).unwrap();
        assert_eq!(bytes[..], golden[name]);
    }
    for (name, event) in [
        (
            "negotiated_network_provider",
            Event::Negotiated {
                revision: 4,
                profile: Profile::Provider(Service::Network),
            },
        ),
        (
            "network_published",
            Event::ObjectPublished {
                service: Service::Network,
                generation: 6,
                qid_path: 93,
            },
        ),
    ] {
        assert_eq!(decode_event(&golden[name], EPOCH), Ok((13, event)));
    }
    // Without a connection nothing moves, not even at zero.
    let still = NetworkFacts {
        sent_bytes_per_second: Some(0),
        ..unknown(Connection::Disconnected)
    };
    let encode = |demand, facts| encode_network_snapshot(EPOCH, 1, demand, State::Available(facts));
    assert_eq!(encode(1, still), Err(Invalid));
    assert_eq!(encode(0, moving), Err(Invalid));
}

#[test]
fn session_and_power_records_match() {
    let golden = golden();
    let choices = |state| Choices {
        generation: 6,
        target_generation: 2,
        state,
    };
    for (name, state) in [
        (
            "session_available",
            State::Available(SessionFacts {
                can_lock: true,
                can_log_out: true,
            }),
        ),
        ("session_none", State::Available(SessionFacts::default())),
        ("session_waiting", State::Waiting),
    ] {
        assert_eq!(decode_session(&golden[name], EPOCH), Ok(choices(state)));
        assert_eq!(decode_power(&golden[name], EPOCH), Err(Invalid));
    }
    let shut_down = State::Available(PowerFacts {
        can_restart: false,
        can_shut_down: true,
    });
    let choices = |state| Choices {
        generation: 6,
        target_generation: 2,
        state,
    };
    for (name, state) in [
        ("power_available", shut_down),
        ("power_waiting", State::Waiting),
        ("power_unsupported", State::Unsupported),
    ] {
        assert_eq!(decode_power(&golden[name], EPOCH), Ok(choices(state)));
    }
    for (name, state) in [
        ("power_snapshot", shut_down),
        (
            "power_snapshot_none",
            State::Available(PowerFacts::default()),
        ),
        ("power_snapshot_unsupported", State::Unsupported),
    ] {
        let bytes = encode_power_snapshot(EPOCH, 11, 3, state).unwrap();
        assert_eq!(bytes[..], golden[name]);
    }
    for (name, action) in [
        ("lock", SessionAction::Lock),
        ("log_out", SessionAction::LogOut),
    ] {
        let bytes = encode_session_action(EPOCH, 11, 2, action).unwrap();
        assert_eq!(bytes[..], golden[name]);
    }
    for (name, action) in [
        ("restart", PowerAction::Restart),
        ("shut_down", PowerAction::ShutDown),
    ] {
        let bytes = encode_power_action(EPOCH, 11, 2, action).unwrap();
        assert_eq!(bytes[..], golden[name]);
    }
    let published = |service, qid_path| Event::ObjectPublished {
        service,
        generation: 6,
        qid_path,
    };
    for (name, event) in [
        (
            "negotiated_power_provider",
            Event::Negotiated {
                revision: 5,
                profile: Profile::Provider(Service::Power),
            },
        ),
        ("session_published", published(Service::Session, 94)),
        ("power_published", published(Service::Power, 95)),
        (
            "perform_power",
            Event::PerformPower {
                id: 2,
                action: PowerAction::ShutDown,
            },
        ),
    ] {
        let (_, found) = decode_event(&golden[name], EPOCH).unwrap();
        assert_eq!(found, event, "{name}");
    }
    let restart = PowerAction::Restart;
    assert_eq!(encode_power_action(EPOCH, 1, 0, restart), Err(Invalid));
    let waiting = State::Waiting;
    assert_eq!(encode_power_snapshot(EPOCH, 1, 0, waiting), Err(Invalid));
}

#[test]
fn theme_and_settings_records_match() {
    let golden = golden();
    let available = |bytes| State::Available(Contents { version: 4, bytes });
    for (name, service, state) in [
        (
            "theme_available",
            Service::Theme,
            available(b"accent \"#7aa2f7\"\n"),
        ),
        ("theme_waiting", Service::Theme, State::Waiting),
        (
            "settings_available",
            Service::Settings,
            available(&[0, 0xff, 10]),
        ),
        ("settings_empty", Service::Settings, available(b"")),
        ("settings_waiting", Service::Settings, State::Waiting),
    ] {
        let bytes = &golden[name];
        assert_eq!(
            decode_contents(bytes, EPOCH, service),
            Ok((6, state)),
            "{name}"
        );
        // It is not the other service's.
        let other = if service == Service::Theme {
            Service::Settings
        } else {
            Service::Theme
        };
        assert_eq!(decode_contents(bytes, EPOCH, other), Err(Invalid));
    }
    let published = |service, qid_path| Event::ObjectPublished {
        service,
        generation: 6,
        qid_path,
    };
    for (name, event) in [
        ("theme_published", published(Service::Theme, 96)),
        ("settings_published", published(Service::Settings, 97)),
        (
            "negotiated_reader_6",
            Event::Negotiated {
                revision: 6,
                profile: Profile::Reader,
            },
        ),
    ] {
        let (_, found) = decode_event(&golden[name], EPOCH).unwrap();
        assert_eq!(found, event, "{name}");
    }

    // The largest contents, and one byte more with matching lengths.
    let mut record = golden["theme_available"][..64].to_vec();
    for (extra, accepted) in [(0, true), (1, false)] {
        let contents = MAX_CONTENTS_BYTES + extra;
        record.resize(64 + contents, 0);
        record[..4].copy_from_slice(&(64 + contents as u32).to_le_bytes());
        record[48..52].copy_from_slice(&(contents as u32).to_le_bytes());
        let found = decode_contents(&record, EPOCH, Service::Theme);
        assert_eq!(found.is_ok(), accepted);
    }
}
