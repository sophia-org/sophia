//! The WM file KDL is independent clients' layout authority. These checks bind
//! it to the native codec: every declared field sits at its declared offset in
//! a real encoded record, every declared rule is refused when broken, and both
//! sides know the same kinds. Rows are generated from the same file; here their
//! declared sizes, kinds and maxima are compared with encoded sections.
#[path = "support/file_schema.rs"]
#[allow(dead_code)] // This contract has no tail sections.
mod file_schema;
#[path = "support/layout_samples.rs"]
mod layout_samples;
#[path = "support/policy_record_fixture.rs"]
mod rows;
#[path = "support/policy_scalar_fixture.rs"]
mod scalars;

use file_schema::*;
use layout_samples::*;
use sophia_protocol::wm_files::*;
use sophia_protocol::*;

const SCHEMA: &str = include_str!("../../../protocol/sophia-wm-files-v1.kdl");
const ALL: u64 = u64::MAX;
const BODY: usize = WM_FILE_HEADER_BYTES;

fn surface(index: u32, generation: u32) -> i128 {
    i128::from(index) | i128::from(generation) << 32
}

fn header(kind: WmFileKind, connection_epoch: u64) -> WmFileHeader {
    let class = wm_file_class(kind);
    WmFileHeader {
        kind,
        connection_epoch,
        submission_id: u64::from(class == WmFileClass::Candidate) * 101,
        sequence: u64::from(class == WmFileClass::Event) * 203,
    }
}

/// One record: its header, then the body blocks at their offsets in the body.
fn sample(
    schema: &Schema,
    name: &'static str,
    bytes: Vec<u8>,
    decode: Decode,
    body: Vec<Block>,
) -> Sample {
    let (class, kind) = &schema.kinds[name];
    let mut values = vec![
        ("total_bytes", bytes.len() as i128),
        ("kind", i128::from(*kind)),
        ("connection_epoch", i128::from(epoch(&bytes))),
    ];
    match class.as_str() {
        "candidate" => values.push(("submission_id", 101)),
        "event" => values.push(("sequence", 203)),
        _ => {}
    }
    let mut blocks = vec![block("header", 0, values)];
    blocks.extend(body.into_iter().map(|mut block| {
        block.base += BODY;
        block
    }));
    Sample {
        name,
        bytes,
        decode: Some(decode),
        matches: None,
        blocks,
    }
}

fn epoch(bytes: &[u8]) -> u64 {
    u64::from_le_bytes(bytes[8..16].try_into().unwrap())
}

/// The section headers after a prefix, with the counts and lengths found there.
fn sections(schema: &Schema, bytes: &[u8], prefix: usize, count: usize) -> Vec<Block> {
    let word = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
    let mut at = prefix;
    let blocks = (0..count)
        .map(|_| {
            let start = BODY + at;
            let (rows, length) = (word(start + 4), word(start + 8));
            let values = vec![
                ("kind", i128::from(word(start) & 0xffff)),
                ("count", i128::from(rows)),
                ("byte_length", i128::from(length)),
            ];
            let found = block("section-header", at, values);
            at += schema.size("section-header") + length as usize;
            found
        })
        .collect();
    assert_eq!(BODY + at, bytes.len());
    blocks
}

fn profile() -> PolicyProfileIdentity {
    PolicyProfileIdentity::new(3, 7, [0x6b; 32]).unwrap()
}

fn cycle(schema: &Schema, cause: PolicyRequestCause, name: &str, values: Values) -> Sample {
    let value = WmFileCycle {
        snapshot_transaction: TransactionId::from_raw(7),
        request_transaction: TransactionId::from_raw(9),
        request: scalars::request(cause),
    };
    let bytes = encode_wm_file_cycle(header(WmFileKind::Cycle, 3), &value, ALL).unwrap();
    let prefix = schema.size("Cycle");
    let outputs = scalars::outputs();
    for (index, output) in outputs.iter().enumerate() {
        let at = BODY + prefix + index * 8;
        assert_eq!(bytes[at..at + 8], output.raw().to_le_bytes());
    }
    let cause = format!("cause {name}");
    let end = prefix + outputs.len() * 8;
    assert_eq!(bytes.len(), BODY + end + schema.size(&cause), "{name}");
    let kind = schema.values("cause", "kind")[name];
    let prefix = vec![
        ("snapshot_transaction", 7),
        ("request_transaction", 9),
        ("request_id", 17),
        ("scene_generation", 11),
        ("policy_generation", 13),
        ("cause_kind", kind),
        ("output_count", 2),
    ];
    sample(
        schema,
        "Cycle",
        bytes,
        |bytes| decode_wm_file_cycle(bytes, ALL).is_ok(),
        vec![block("Cycle", 0, prefix), block(cause, end, values)],
    )
}

fn cycles(schema: &Schema) -> Vec<Sample> {
    let action = WmActionId::from_raw(31);
    let target = SurfaceId::new(8, 5);
    vec![
        cycle(
            schema,
            PolicyRequestCause::SceneChanged,
            "SceneChanged",
            vec![],
        ),
        cycle(
            schema,
            PolicyRequestCause::Action {
                activation_serial: 33,
                action,
            },
            "Action",
            vec![("activation_serial", 33), ("action", 31)],
        ),
        cycle(
            schema,
            PolicyRequestCause::Focus { target },
            "Focus",
            vec![("target", surface(8, 5))],
        ),
        cycle(
            schema,
            PolicyRequestCause::PointerFocus {
                output: OutputId::from_raw(2),
                target: Some(target),
            },
            "PointerFocus",
            vec![("output", 2), ("target", surface(8, 5))],
        ),
        cycle(
            schema,
            PolicyRequestCause::Interaction {
                phase: PolicyInteractionPhase::End,
                kind: PolicyInteractionKind::Resize,
                axis: PolicyInteractionAxis::None,
                target,
                geometry: Rect {
                    x: -5,
                    y: 7,
                    width: 640,
                    height: 480,
                },
            },
            "Interaction",
            vec![
                ("phase", 3),
                ("kind", 2),
                ("axis", 0),
                ("target", surface(8, 5)),
                ("x", -5),
                ("y", 7),
                ("width", 640),
                ("height", 480),
            ],
        ),
        cycle(
            schema,
            PolicyRequestCause::Interaction {
                phase: PolicyInteractionPhase::Update,
                kind: PolicyInteractionKind::Scroll,
                axis: PolicyInteractionAxis::Horizontal,
                target,
                geometry: Rect {
                    x: -15,
                    y: 120,
                    width: 0,
                    height: 0,
                },
            },
            "Interaction",
            vec![
                ("phase", 2),
                ("kind", 4),
                ("axis", 1),
                ("target", surface(8, 5)),
                ("x", -15),
                ("y", 120),
                ("width", 0),
                ("height", 0),
            ],
        ),
        cycle(
            schema,
            PolicyRequestCause::OutputAction {
                activation_serial: 35,
                action,
                output: OutputId::from_raw(2),
                output_generation: 39,
            },
            "OutputAction",
            vec![
                ("activation_serial", 35),
                ("action", 31),
                ("output", 2),
                ("output_generation", 39),
            ],
        ),
        cycle(
            schema,
            PolicyRequestCause::PresentationAction {
                activation_serial: 41,
                action,
                identity: scalars::identity(true),
            },
            "PresentationAction",
            vec![
                ("activation_serial", 41),
                ("action", 31),
                ("publication_generation", 21),
                ("output", 2),
                ("output_generation", 23),
                ("presentation_epoch", 25),
                ("target_id", 27),
                ("target_generation", 29),
            ],
        ),
        cycle(
            schema,
            PolicyRequestCause::ActionLifecycle {
                activation_serial: 43,
                action,
                phase: PolicyChordPhase::Ended(PolicyChordEnd::Aborted),
                count: 6,
            },
            "ActionLifecycle",
            vec![
                ("activation_serial", 43),
                ("action", 31),
                ("phase", 2),
                ("reason", 4),
                ("count", 6),
            ],
        ),
        cycle(
            schema,
            PolicyRequestCause::ChordAction {
                activation_serial: 47,
                chord_serial: 45,
                action,
            },
            "ChordAction",
            vec![
                ("activation_serial", 47),
                ("chord_serial", 45),
                ("action", 31),
            ],
        ),
    ]
}

fn admission(schema: &Schema) -> Vec<Sample> {
    let mut samples = vec![
        sample(
            schema,
            "Limits",
            encode_wm_file_limits(
                header(WmFileKind::Limits, 3),
                WmFileLimits {
                    capability_ceiling: 0x7_ffff,
                    profile_required: true,
                },
            )
            .unwrap(),
            |bytes| decode_wm_file_limits(bytes).is_ok(),
            vec![block(
                "Limits",
                0,
                vec![("capability_ceiling", 0x7_ffff), ("profile_required", 1)],
            )],
        ),
        sample(
            schema,
            "Negotiate",
            encode_wm_file_negotiate(
                header(WmFileKind::Negotiate, 3),
                WmFileNegotiationOffer {
                    required_capabilities: 0x40,
                    optional_capabilities: 0x202,
                },
            )
            .unwrap(),
            |bytes| decode_wm_file_negotiate(bytes).is_ok(),
            vec![block(
                "Negotiate",
                0,
                vec![
                    ("required_capabilities", 0x40),
                    ("optional_capabilities", 0x202),
                ],
            )],
        ),
        sample(
            schema,
            "Negotiated",
            encode_wm_file_negotiated(header(WmFileKind::Negotiated, 3), 0x242).unwrap(),
            |bytes| decode_wm_file_negotiated(bytes).is_ok(),
            vec![block(
                "Negotiated",
                0,
                vec![("selected_capabilities", 0x242)],
            )],
        ),
        sample(
            schema,
            "Submitted",
            encode_wm_file_submitted(
                header(WmFileKind::Submitted, 3),
                WmFileSubmitted {
                    submission_id: 103,
                    candidate_kind: WmFileKind::Projection,
                },
            )
            .unwrap(),
            |bytes| decode_wm_file_submitted(bytes).is_ok(),
            vec![block(
                "Submitted",
                0,
                vec![("accepted_submission_id", 103), ("candidate_kind", 262)],
            )],
        ),
    ];
    let shared = vec![
        ("transaction", 5),
        ("profile_generation", 7),
        ("profile_digest", 0x6b),
    ];
    let commands: [(&'static str, WmFileKind, Decode); 3] = [
        ("ProfilePrepare", WmFileKind::ProfilePrepare, |bytes| {
            decode_wm_file_profile_command(bytes, WmFileKind::ProfilePrepare, ALL).is_ok()
        }),
        ("ProfileActivate", WmFileKind::ProfileActivate, |bytes| {
            decode_wm_file_profile_command(bytes, WmFileKind::ProfileActivate, ALL).is_ok()
        }),
        ("ProfileRollback", WmFileKind::ProfileRollback, |bytes| {
            decode_wm_file_profile_command(bytes, WmFileKind::ProfileRollback, ALL).is_ok()
        }),
    ];
    for (name, kind, decode) in commands {
        let command = PolicyProfileCommand {
            transaction: scalars::TRANSACTION,
            identity: profile(),
        };
        let bytes = encode_wm_file_profile_command(header(kind, 3), command, ALL).unwrap();
        let body = vec![block("ProfileCommand", 0, shared.clone())];
        samples.push(sample(schema, name, bytes, decode, body));
    }
    let completions: [(&'static str, WmFileKind, Decode); 3] = [
        ("ProfilePrepared", WmFileKind::ProfilePrepared, |bytes| {
            decode_wm_file_profile_completion(bytes, WmFileKind::ProfilePrepared, ALL).is_ok()
        }),
        ("ProfileActive", WmFileKind::ProfileActive, |bytes| {
            decode_wm_file_profile_completion(bytes, WmFileKind::ProfileActive, ALL).is_ok()
        }),
        (
            "ProfileRolledBack",
            WmFileKind::ProfileRolledBack,
            |bytes| {
                decode_wm_file_profile_completion(bytes, WmFileKind::ProfileRolledBack, ALL).is_ok()
            },
        ),
    ];
    for (name, kind, decode) in completions {
        let completion = PolicyProfileCompletion {
            transaction: scalars::TRANSACTION,
            identity: profile(),
            outcome: PolicyProfileOutcome::RejectedState,
        };
        let bytes = encode_wm_file_profile_completion(header(kind, 3), completion, ALL).unwrap();
        let mut values = shared.clone();
        values.push(("outcome", 3));
        let body = vec![block("ProfileCompletion", 0, values)];
        samples.push(sample(schema, name, bytes, decode, body));
    }
    samples
}

fn controls(schema: &Schema) -> Vec<Sample> {
    let dirty = encode_wm_file_dirty(header(WmFileKind::Dirty, 3), &scalars::dirty(), ALL).unwrap();
    let ids = BODY + schema.size("Dirty");
    assert_eq!(dirty[ids..ids + 8], 1u64.to_le_bytes());
    assert_eq!(dirty[ids + 8..], 2u64.to_le_bytes());
    vec![
        sample(
            schema,
            "Dirty",
            dirty,
            |bytes| decode_wm_file_dirty(bytes, ALL).is_ok(),
            vec![block(
                "Dirty",
                0,
                vec![("policy_generation", 45), ("output_count", 2)],
            )],
        ),
        sample(
            schema,
            "SessionOperation",
            encode_wm_file_session_operation(
                header(WmFileKind::SessionOperation, 3),
                &WmFileSessionOperation {
                    transaction: scalars::TRANSACTION,
                    request: scalars::session_operation(Some(SurfaceId::new(9, 4))),
                },
                ALL,
            )
            .unwrap(),
            |bytes| decode_wm_file_session_operation(bytes, ALL).is_ok(),
            vec![block(
                "SessionOperation",
                0,
                vec![
                    ("transaction", 5),
                    ("request_id", 47),
                    ("operation", 49),
                    ("target", surface(9, 4)),
                ],
            )],
        ),
        sample(
            schema,
            "ConfigurationOutcome",
            encode_wm_file_configuration_outcome(
                header(WmFileKind::ConfigurationOutcome, 3),
                &WmFileConfigurationOutcome {
                    transaction: scalars::TRANSACTION,
                    generation: 7,
                    outcome: PolicyProjectionOutcome::TimedOut,
                },
                ALL,
            )
            .unwrap(),
            |bytes| decode_wm_file_configuration_outcome(bytes, ALL).is_ok(),
            vec![block(
                "ConfigurationOutcome",
                0,
                vec![("transaction", 5), ("generation", 7), ("outcome", 4)],
            )],
        ),
        sample(
            schema,
            "ProjectionOutcome",
            encode_wm_file_projection_outcome(
                header(WmFileKind::ProjectionOutcome, 3),
                &WmFileProjectionOutcome {
                    transaction: scalars::TRANSACTION,
                    request_id: 17,
                    scene_generation: 11,
                    outcome: PolicyProjectionOutcome::RejectedStale,
                    expect_session_operation: true,
                },
                ALL,
            )
            .unwrap(),
            |bytes| decode_wm_file_projection_outcome(bytes, ALL).is_ok(),
            vec![block(
                "ProjectionOutcome",
                0,
                vec![
                    ("transaction", 5),
                    ("request_id", 17),
                    ("scene_generation", 11),
                    ("outcome", 2),
                    ("expect_session_operation", 1),
                ],
            )],
        ),
        sample(
            schema,
            "SessionOperationOutcome",
            encode_wm_file_session_operation_outcome(
                header(WmFileKind::SessionOperationOutcome, 3),
                &WmFileSessionOperationOutcome {
                    transaction: scalars::TRANSACTION,
                    outcome: PolicySessionOperationOutcome {
                        connection_epoch: 3,
                        request_id: 47,
                        outcome: PolicyProjectionOutcome::RejectedInvalid,
                    },
                },
                ALL,
            )
            .unwrap(),
            |bytes| decode_wm_file_session_operation_outcome(bytes, ALL).is_ok(),
            vec![block(
                "SessionOperationOutcome",
                0,
                vec![("transaction", 5), ("request_id", 47), ("outcome", 3)],
            )],
        ),
        sample(
            schema,
            "PresentationReceipt",
            encode_wm_file_presentation_receipt(
                header(WmFileKind::PresentationReceipt, 3),
                &WmFilePresentationReceipt {
                    transaction: scalars::TRANSACTION,
                    receipt: scalars::receipt(PolicyPresentationOutcome::Withdrawn),
                },
                ALL,
            )
            .unwrap(),
            |bytes| decode_wm_file_presentation_receipt(bytes, ALL).is_ok(),
            vec![block(
                "PresentationReceipt",
                0,
                vec![
                    ("transaction", 5),
                    ("publication_generation", 51),
                    ("output", 1),
                    ("output_generation", 53),
                    ("presentation_epoch", 55),
                    ("outcome", 3),
                ],
            )],
        ),
    ]
}

fn arrays(schema: &Schema) -> Vec<Sample> {
    let snapshot = encode_wm_file_snapshot(
        header(WmFileKind::Snapshot, 2),
        &WmFileSnapshot {
            transaction: TransactionId::from_raw(9),
            snapshot: PolicyDecodedSnapshot {
                scene: rows::scene(),
                actions: rows::actions(),
                classifications: rows::classifications(),
                launch_origins: rows::origins(),
            },
        },
        ALL,
    )
    .unwrap();
    let projection =
        encode_wm_file_projection(header(WmFileKind::Projection, 2), &rows::proposal(), ALL)
            .unwrap();
    let colour = |red, green, blue| WmRgb8 { red, green, blue };
    let configuration = encode_wm_file_configuration(
        header(WmFileKind::Configuration, 2),
        &WmFileConfiguration {
            transaction: TransactionId::from_raw(23),
            configuration: PolicyConfiguration {
                action_lifecycles: vec![PolicyActionLifecycleInterest {
                    action: WmActionId::from_raw(5),
                    held_ms: 150,
                }],
                connection_epoch: 2,
                generation: 3,
                actions: rows::actions(),
                chrome: WmChromePolicy {
                    focus_ring: WmFocusRingStyle {
                        enabled: true,
                        width: 4,
                        color: colour(1, 2, 3),
                    },
                    frame: WmFrameStyle {
                        enabled: true,
                        width: 6,
                        focused_color: colour(4, 5, 6),
                        unfocused_color: colour(7, 8, 9),
                    },
                },
            },
        },
        ALL,
    )
    .unwrap();
    let cases: [(&'static str, Vec<u8>, Decode, usize, Values); 3] = [
        (
            "Snapshot",
            snapshot,
            |bytes| decode_wm_file_snapshot(bytes, ALL).is_ok(),
            7,
            vec![
                ("transaction", 9),
                ("scene_generation", 7),
                ("active_output", 1),
                ("section_count", 7),
            ],
        ),
        (
            "Projection",
            projection,
            |bytes| decode_wm_file_projection(bytes, ALL).is_ok(),
            15,
            vec![
                ("transaction", 11),
                ("request_id", 5),
                ("base_generation", 7),
                ("active_output", 1),
                ("section_count", 15),
            ],
        ),
        (
            "Configuration",
            configuration,
            |bytes| decode_wm_file_configuration(bytes, ALL).is_ok(),
            2,
            vec![
                ("transaction", 23),
                ("generation", 3),
                ("style_bits", 3),
                ("section_count", 2),
                ("focus_width", 4),
                ("focus_rgb", 0x01_02_03),
                ("frame_width", 6),
                ("frame_focused_rgb", 0x04_05_06),
                ("frame_unfocused_rgb", 0x07_08_09),
            ],
        ),
    ];
    cases
        .into_iter()
        .map(|(name, bytes, decode, count, values)| {
            let mut body = vec![block(name, 0, values)];
            body.extend(sections(schema, &bytes, schema.size(name), count));
            sample(schema, name, bytes, decode, body)
        })
        .collect()
}

fn records(schema: &Schema) -> Vec<Sample> {
    let mut samples = admission(schema);
    samples.extend(cycles(schema));
    samples.extend(controls(schema));
    samples.extend(arrays(schema));
    samples
}

fn samples(schema: &Schema) -> Vec<Sample> {
    let words = |values: &[u64]| -> Vec<u8> {
        values
            .iter()
            .flat_map(|value| value.to_le_bytes())
            .collect()
    };
    let mut samples = records(schema);
    samples.push(Sample {
        name: "submit",
        bytes: words(&[3, 101, 48]),
        decode: Some(|bytes| decode_wm_file_submit(bytes).is_ok()),
        matches: Some(|bytes| {
            decode_wm_file_submit(bytes)
                == Ok(WmFileSubmit {
                    connection_epoch: 3,
                    submission_id: 101,
                    candidate_bytes: 48,
                })
        }),
        blocks: vec![block(
            "submit",
            0,
            vec![
                ("connection_epoch", 3),
                ("submission_id", 101),
                ("candidate_bytes", 48),
            ],
        )],
    });
    samples.push(Sample {
        name: "ack",
        bytes: words(&[3, 203]),
        decode: Some(|bytes| decode_wm_file_ack(bytes).is_ok()),
        matches: Some(|bytes| {
            decode_wm_file_ack(bytes)
                == Ok(WmFileAck {
                    connection_epoch: 3,
                    sequence: 203,
                })
        }),
        blocks: vec![block(
            "ack",
            0,
            vec![("connection_epoch", 3), ("sequence", 203)],
        )],
    });
    samples
}

#[test]
fn every_field_sits_at_its_declared_offset() {
    let schema = Schema::parse(SCHEMA);
    check_offsets(&schema, &samples(&schema));
}

#[test]
fn exchanged_offsets_do_not_pass() {
    let schema = Schema::parse(SCHEMA);
    check_exchanged_offsets_fail(&schema, &samples(&schema));
}

#[test]
fn every_declared_constraint_is_refused_by_the_native_decoder() {
    let schema = Schema::parse(SCHEMA);
    check_constraints_refused(&schema, &samples(&schema));
}

#[test]
fn the_contract_and_the_codec_know_the_same_kinds() {
    let schema = Schema::parse(SCHEMA);
    let samples = records(&schema);
    for name in schema.kinds.keys() {
        assert!(samples.iter().any(|sample| sample.name == name), "{name}");
    }
    for kind in 0..=u16::MAX {
        for (class, expected, submission, sequence) in [
            ("object", WmFileClass::Object, 0u64, 0u64),
            ("event", WmFileClass::Event, 0, 1),
            ("candidate", WmFileClass::Candidate, 1, 0),
        ] {
            let mut bytes = 32u32.to_le_bytes().to_vec();
            bytes.extend(WM_FILE_API_VERSION.to_le_bytes());
            bytes.extend(kind.to_le_bytes());
            for word in [3, submission, sequence] {
                bytes.extend(word.to_le_bytes());
            }
            let declared = schema
                .kinds
                .values()
                .any(|(declared, value)| declared == class && *value == kind);
            assert_eq!(
                decode_wm_file_record(&bytes, expected).is_ok(),
                declared,
                "{class} {kind}"
            );
        }
    }
}

#[test]
fn block_sizes_and_limits_match_the_codec() {
    let schema = Schema::parse(SCHEMA);
    for (block, size) in [
        ("header", WM_FILE_HEADER_BYTES),
        ("submit", WM_FILE_SUBMIT_BYTES),
        ("ack", WM_FILE_ACK_BYTES),
        ("section-header", WM_FILE_SECTION_HEADER_BYTES),
        ("Snapshot", WM_FILE_SNAPSHOT_PREFIX_BYTES),
        ("Projection", WM_FILE_PROJECTION_PREFIX_BYTES),
        ("Configuration", WM_FILE_CONFIGURATION_PREFIX_BYTES),
        ("Cycle", WM_FILE_CYCLE_PREFIX_BYTES),
    ] {
        assert_eq!(schema.size(block), size, "{block}");
    }
    for (key, value) in [
        ("api-version", usize::from(WM_FILE_API_VERSION)),
        ("max-object-bytes", WM_FILE_MAX_BYTES),
        ("max-sections", WM_FILE_MAX_SECTIONS),
    ] {
        assert_eq!(integer(&schema.root, key), Some(value as i128), "{key}");
    }
    // A fixed body fills its record exactly.
    for sample in records(&schema) {
        if let [_, body] = &sample.blocks[..]
            && schema.nodes("body").any(|node| name(node) == body.name)
        {
            assert_eq!(sample.bytes.len(), BODY + schema.size(&body.name));
        }
    }
}

#[test]
fn encoded_sections_have_the_declared_row_sizes() {
    let schema = Schema::parse(SCHEMA);
    let layouts = schema.nodes("row-layouts").next().unwrap();
    let mut seen = 0;
    for sample in arrays(&schema) {
        // Configuration rows are declared with the snapshot rows.
        let transfer = match sample.name {
            "Projection" => "projection",
            _ => "snapshot",
        };
        for section in &sample.blocks[2..] {
            let value = |key| {
                section
                    .values
                    .iter()
                    .find(|(name, _)| *name == key)
                    .unwrap()
                    .1
            };
            let row = layouts
                .children()
                .unwrap()
                .nodes()
                .iter()
                .find(|node| {
                    matches!(node.name().value(), "record" | "extension-record")
                        && text(node, "transfer") == Some(transfer)
                        && integer(node, "kind") == Some(value("kind"))
                })
                .unwrap_or_else(|| panic!("{} kind {}", sample.name, value("kind")));
            let size = row
                .children()
                .unwrap()
                .nodes()
                .iter()
                .fold(0i128, |offset, field| {
                    assert_eq!(
                        integer(field, "offset"),
                        Some(offset),
                        "{}.{}",
                        name(row),
                        name(field)
                    );
                    let width = match text(field, "type").unwrap() {
                        "u8" => 1,
                        "u16" => 2,
                        "u32" | "i32" => 4,
                        "u64" => 8,
                        other => panic!("{other}"),
                    };
                    offset + width * integer(field, "count").unwrap_or(1)
                });
            assert_eq!(value("byte_length"), value("count") * size, "{}", name(row));
            assert!(value("count") <= integer(row, "max").unwrap());
            seen += 1;
        }
    }
    assert_eq!(seen, 24);
}

#[test]
fn complete_records_match_the_published_examples() {
    use std::fmt::Write;
    let samples = samples(&Schema::parse(SCHEMA));
    let mut actual = String::new();
    for name in ["Limits", "Negotiate", "submit", "Negotiated", "ack"] {
        let sample = samples.iter().find(|sample| sample.name == name).unwrap();
        write!(actual, "{name}|").unwrap();
        for byte in &sample.bytes {
            write!(actual, "{byte:02x}").unwrap();
        }
        actual.push('\n');
    }
    let golden = include_str!("../../../protocol/golden/sophia-wm-files-v1.records");
    assert_eq!(actual, golden.split_once('\n').unwrap().1);
}

#[test]
fn cross_field_rules_reject_inconsistent_values() {
    let schema = Schema::parse(SCHEMA);
    let cases = samples(&schema);
    let check = |name: &str, fields: &[(&str, i128)], expected| {
        let (sample, block) = cases
            .iter()
            .find_map(|sample| {
                sample
                    .blocks
                    .iter()
                    .find(|block| block.name == name)
                    .map(|block| (sample, block))
            })
            .unwrap();
        let mut bytes = sample.bytes.clone();
        for &(key, value) in fields {
            let field = schema.field(name, key);
            put(&mut bytes, block.base + field.offset, field, value);
        }
        assert_eq!(
            sample.decode.unwrap()(&bytes),
            expected,
            "{name} {fields:?}"
        );
    };
    let without_activation = 0x7_ffff & !(1 << 9);
    check(
        "Limits",
        &[("capability_ceiling", without_activation)],
        false,
    );
    check(
        "Limits",
        &[
            ("capability_ceiling", without_activation),
            ("profile_required", 0),
        ],
        true,
    );
    let action = "cause PresentationAction";
    check(action, &[("target_id", 0)], false);
    check(action, &[("target_generation", 0)], false);
    check(action, &[("target_id", 0), ("target_generation", 0)], true);
    for (width, disabled) in [("focus_width", 2), ("frame_width", 1)] {
        for (value, valid) in [(0, false), (1, true), (64, true), (65, false)] {
            check("Configuration", &[(width, value)], valid);
        }
        check("Configuration", &[("style_bits", disabled)], false);
        check(
            "Configuration",
            &[("style_bits", disabled), (width, 0)],
            true,
        );
    }
}
