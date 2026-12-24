//! The broker file KDL is independent clients' layout authority. These checks
//! bind it to the native codec: every declared field sits at its declared
//! offset in a real record, and every declared rule on what the broker writes
//! is refused when broken. Sophia only writes the objects and events, so those
//! are checked by offset alone.
#[path = "support/file_schema.rs"]
#[allow(dead_code)] // This contract has no tail sections.
mod file_schema;
#[path = "support/layout_samples.rs"]
mod layout_samples;

use file_schema::*;
use layout_samples::*;
use sophia_protocol::broker_files::*;
use sophia_protocol::*;

const SCHEMA: &str = include_str!("../../../protocol/sophia-broker-files-v1.kdl");
/// The longest label, so every declared label byte is seen.
const LABEL: &str = match std::str::from_utf8(&[b'L'; 128]) {
    Ok(label) => label,
    Err(_) => unreachable!(),
};
const TARGET: SurfaceId = SurfaceId::new(8, 5);

fn sample(
    schema: &Schema,
    name: &'static str,
    bytes: Vec<u8>,
    decode: Option<Decode>,
    body: Vec<Block>,
) -> Sample {
    let (class, kind) = &schema.kinds[name];
    let mut values = vec![
        ("total_bytes", bytes.len() as i128),
        ("kind", i128::from(*kind)),
        ("connection_epoch", 7),
    ];
    match class.as_str() {
        "candidate" => values.push(("submission_id", 101)),
        "event" => values.push(("sequence", 103)),
        _ => {}
    }
    assert_eq!(bytes.len(), schema.size("header") + schema.size(name));
    let mut blocks = vec![block("header", 0, values)];
    blocks.extend(body.into_iter().map(|mut block| {
        block.base += schema.size("header");
        block
    }));
    Sample {
        name,
        bytes,
        decode,
        matches: None,
        blocks,
    }
}

/// A broker-written record. Sophia has no encoder for these, so the test
/// writes them by declared offset and the native decoder reads them back.
fn written(
    schema: &Schema,
    name: &'static str,
    body: Vec<Block>,
    decode: Decode,
    matches: Decode,
) -> Sample {
    let bytes = vec![0; schema.size("header") + schema.size(name)];
    let mut sample = sample(schema, name, bytes, Some(decode), body);
    sample.matches = Some(matches);
    for block in &sample.blocks {
        for field in &schema.blocks[&block.name].1 {
            let listed = block.values.iter().find(|(name, _)| *name == field.name);
            let Some(value) = listed.map(|(_, value)| *value).or(field.value) else {
                continue;
            };
            let at = block.base + field.offset;
            match field.ty.as_str() {
                "bytes" => sample.bytes[at..at + field.width].fill(value as u8),
                _ => put(&mut sample.bytes, at, field, value),
            }
        }
    }
    sample
}

fn candidate() -> BrokerFileRequest<'static> {
    BrokerFileRequest::CandidateReduced {
        surface: TARGET,
        disclosure: MetadataDisclosure::Full,
        label: Some(LABEL),
        redacted: true,
        generation: 61,
    }
}

fn admitted() -> BrokerFileRequest<'static> {
    BrokerFileRequest::SurfaceAdmitted {
        surface: TARGET,
        profile: NamespaceProfile::Confined,
    }
}

fn accepts_admitted(bytes: &[u8]) -> bool {
    decode_broker_file_response(bytes, 41, admitted()).is_ok()
}

fn accepts_candidate(bytes: &[u8]) -> bool {
    decode_broker_file_response(bytes, 41, candidate()).is_ok()
}

/// Rule and descriptor rows, as answers to an admitted surface.
fn matches_admitted(bytes: &[u8]) -> bool {
    let set = decode_broker_file_response(bytes, 41, admitted()).unwrap();
    let rows: Vec<_> = set.rows().collect();
    assert_eq!((set.epoch, set.submission, set.request), (7, 101, 41));
    let [rule, descriptor] = rows[..] else {
        return false;
    };
    rule.kind == 1
        && (rule.surface, rule.disclosure, rule.trust) == (TARGET, 2, 4)
        && (rule.icon, rule.generation) == (Some(51), 53)
        && (descriptor.kind, descriptor.trust, descriptor.attention) == (2, 4, 3)
        && (descriptor.icon, descriptor.generation) == (Some(51), 57)
        && (descriptor.grant_token, descriptor.grant_revocation_epoch) == (58, 59)
        && descriptor.grant_target_generation == 57
}

/// One labelled descriptor, as the answer to a reduced candidate.
fn matches_labelled(bytes: &[u8]) -> bool {
    decode_broker_file_response(bytes, 41, candidate()).is_ok_and(|set| {
        set.rows()
            .all(|row| row.label.is_some_and(|label| label.len() == 128) && row.generation == 61)
    })
}

fn matches_rejected(bytes: &[u8]) -> bool {
    decode_broker_file_response(bytes, 41, candidate())
        .is_ok_and(|set| set.rows().all(|row| (row.kind, row.value) == (4, 2)))
}

fn responses(schema: &Schema) -> Vec<Sample> {
    let rows = schema.field("ResponseSet", "rows").offset;
    let slot = schema.size("ResponseRow");
    let set = |kind, count| {
        block(
            "ResponseSet",
            0,
            vec![
                ("request", 41),
                ("request_kind", kind),
                ("row_count", count),
            ],
        )
    };
    let target = [("surface_index", 8), ("surface_generation", 5)];
    let icon = [("icon_present", 1), ("icon", 51)];
    let descriptor = |generation| {
        let mut values = vec![
            ("row_kind", 2),
            ("trust", 4),
            ("attention", 3),
            ("generation", generation),
            ("grant_token", 58),
            ("grant_revocation_epoch", 59),
            ("grant_target_generation", generation),
        ];
        values.extend(target);
        values
    };
    let mut rule = vec![
        ("row_kind", 1),
        ("disclosure", 2),
        ("trust", 4),
        ("generation", 53),
    ];
    rule.extend(target);
    rule.extend(icon);
    let mut described = descriptor(57);
    described.extend(icon);
    let mut labelled = descriptor(61);
    labelled.extend([
        ("label_present", 1),
        ("label_len", 128),
        ("label", i128::from(b'L')),
    ]);
    // Tells the redacted flag from the present one.
    let plain = labelled.clone();
    labelled.push(("label_redacted", 1));
    let row = |index, values| block("ResponseRow", rows + index * slot, values);
    vec![
        written(
            schema,
            "ResponseSet",
            vec![set(1, 2), row(0, rule), row(1, described)],
            accepts_admitted,
            matches_admitted,
        ),
        written(
            schema,
            "ResponseSet",
            vec![set(2, 1), row(0, plain)],
            accepts_candidate,
            matches_labelled,
        ),
        written(
            schema,
            "ResponseSet",
            vec![set(2, 1), row(0, labelled)],
            accepts_candidate,
            matches_labelled,
        ),
        written(
            schema,
            "ResponseSet",
            vec![set(2, 1), row(0, vec![("row_kind", 4), ("value", 2)])],
            accepts_candidate,
            matches_rejected,
        ),
    ]
}

fn samples(schema: &Schema) -> Vec<Sample> {
    let limits = BrokerFileLimits {
        max_surfaces: 1000,
        max_label_bytes: 120,
        ..Default::default()
    };
    let mut samples = vec![
        sample(
            schema,
            "Limits",
            limits.encode(7).unwrap().to_vec(),
            None,
            vec![block(
                "Limits",
                0,
                vec![
                    ("max_surfaces", 1000),
                    ("max_label_bytes", 120),
                    ("journal_records", 16),
                    ("journal_bytes", 4096),
                    ("staging_bytes", 512),
                    ("response_timeout_ms", 5000),
                    ("ack_progress_timeout_ms", 2000),
                    ("assembly_timeout_ms", 12000),
                ],
            )],
        ),
        sample(
            schema,
            "Negotiated",
            limits.negotiated(7, 103).unwrap().to_vec(),
            None,
            vec![block(
                "Negotiated",
                0,
                vec![
                    ("max_surfaces", 1000),
                    ("connection_epoch", 7),
                    ("max_label_bytes", 120),
                ],
            )],
        ),
        sample(
            schema,
            "Refused",
            encode_broker_file_refused(7, 103).unwrap().to_vec(),
            None,
            vec![block("Refused", 0, vec![])],
        ),
        sample(
            schema,
            "Submitted",
            encode_broker_file_submitted(7, 103, 101, 257)
                .unwrap()
                .to_vec(),
            None,
            vec![block(
                "Submitted",
                0,
                vec![("submission_id", 101), ("candidate_kind", 257)],
            )],
        ),
        sample(
            schema,
            "BrokerRequest",
            candidate().encode(7, 103, 41).unwrap().to_vec(),
            None,
            vec![block(
                "BrokerRequest",
                0,
                vec![
                    ("request", 41),
                    ("request_kind", 2),
                    ("surface_index", 8),
                    ("surface_generation", 5),
                    ("value", 3),
                    ("redacted", 1),
                    ("label_present", 1),
                    ("label_len", 128),
                    ("candidate_generation", 61),
                    ("label", i128::from(b'L')),
                ],
            )],
        ),
        sample(
            schema,
            "BrokerRequest",
            BrokerFileRequest::CandidateReduced {
                surface: TARGET,
                disclosure: MetadataDisclosure::Full,
                label: Some(""),
                redacted: false,
                generation: 61,
            }
            .encode(7, 103, 41)
            .unwrap()
            .to_vec(),
            None,
            vec![block(
                "BrokerRequest",
                0,
                vec![
                    ("request", 41),
                    ("request_kind", 2),
                    ("surface_index", 8),
                    ("surface_generation", 5),
                    ("value", 3),
                    ("label_present", 1),
                    ("candidate_generation", 61),
                ],
            )],
        ),
        written(
            schema,
            "Negotiate",
            vec![block(
                "Negotiate",
                0,
                vec![("minimum_revision", 1), ("maximum_revision", 2)],
            )],
            |bytes| decode_broker_file_negotiate(bytes).is_ok(),
            |bytes| {
                decode_broker_file_negotiate(bytes)
                    == Ok(BrokerFileNegotiate {
                        epoch: 7,
                        submission: 101,
                        minimum: 1,
                        maximum: 2,
                    })
            },
        ),
        Sample {
            name: "submit",
            bytes: [7u64, 101, 448]
                .iter()
                .flat_map(|v| v.to_le_bytes())
                .collect(),
            decode: Some(|bytes| decode_broker_file_submit(bytes).is_ok()),
            matches: Some(|bytes| {
                decode_broker_file_submit(bytes)
                    == Ok(BrokerFileSubmit {
                        epoch: 7,
                        submission: 101,
                        length: 448,
                    })
            }),
            blocks: vec![block(
                "submit",
                0,
                vec![
                    ("connection_epoch", 7),
                    ("submission_id", 101),
                    ("candidate_bytes", 448),
                ],
            )],
        },
        Sample {
            name: "ack",
            bytes: [7u64, 103].iter().flat_map(|v| v.to_le_bytes()).collect(),
            decode: Some(|bytes| decode_broker_file_ack(bytes).is_ok()),
            matches: Some(|bytes| {
                decode_broker_file_ack(bytes)
                    == Ok(BrokerFileAck {
                        epoch: 7,
                        sequence: 103,
                    })
            }),
            blocks: vec![block(
                "ack",
                0,
                vec![("connection_epoch", 7), ("sequence", 103)],
            )],
        },
    ];
    samples.extend(responses(schema));
    samples
}

#[test]
fn every_field_sits_at_its_declared_offset() {
    let schema = Schema::parse(SCHEMA);
    let samples = samples(&schema);
    check_offsets(&schema, &samples);
    for name in schema.kinds.keys() {
        assert!(samples.iter().any(|sample| sample.name == name), "{name}");
    }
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
fn rejection_values_match_the_response_codec() {
    let schema = Schema::parse(SCHEMA);
    let declared = schema.values("rejection", "value");
    let base = responses(&schema).pop().unwrap().bytes;
    let set = schema.size("header");
    let kind = set + schema.field("ResponseSet", "request_kind").offset;
    let value = set
        + schema.field("ResponseSet", "rows").offset
        + schema.field("ResponseRow", "value").offset;
    // Each request admits its own reasons; between them these two admit all.
    let accepted = |reason: u16, request: BrokerFileRequest<'_>| {
        let mut bytes = base.clone();
        bytes[kind..kind + 2].copy_from_slice(&request.kind().to_le_bytes());
        bytes[value..value + 2].copy_from_slice(&reason.to_le_bytes());
        decode_broker_file_response(&bytes, 41, request).is_ok()
    };
    for reason in 0..=u16::MAX {
        assert_eq!(
            accepted(reason, candidate()) || accepted(reason, admitted()),
            declared.values().any(|known| *known == i128::from(reason)),
            "{reason}"
        );
    }
}
