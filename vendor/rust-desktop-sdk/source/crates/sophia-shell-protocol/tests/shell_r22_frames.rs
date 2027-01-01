//! The frame records that carry a binding generation at draft shell revision
//! 22, from the bytes that both SDKs share. A script wrote them from the
//! layouts, not from either encoder.
#![cfg(feature = "experimental-shell-r22")]
use sophia_shell_protocol::shell_files::*;
use sophia_shell_protocol::shell_r20::{Limits, commit::CommitError};
use sophia_shell_protocol::shell_r22::frame::*;
use sophia_shell_protocol::*;

const TABLE: &str = include_str!("fixtures/shell_r22_frames.tsv");
/// Of the binding generation in a whole record: the key of a stream, the scene
/// of a commit, and the end of an outcome.
const IN_KEY_OR_SCENE: usize = 88;
const IN_OUTCOME: usize = 132;

struct Row {
    name: &'static str,
    kind: &'static str,
    /// The output generation, then the binding generation.
    accepted: Option<(u64, u64)>,
    bytes: Vec<u8>,
}

fn table() -> Vec<Row> {
    TABLE
        .lines()
        .filter(|line| !line.starts_with('#'))
        .map(|line| {
            let cells: Vec<_> = line.split('\t').collect();
            let [name, _, kind, result, output, binding, hex] = cells[..] else {
                panic!("{line}")
            };
            let accepted = match result {
                "accept" => Some((output.parse().unwrap(), binding.parse().unwrap())),
                "refuse" => None,
                _ => panic!("{name}"),
            };
            let bytes = (0..hex.len())
                .step_by(2)
                .map(|at| u8::from_str_radix(&hex[at..at + 2], 16).unwrap())
                .collect();
            Row {
                name,
                kind,
                accepted,
                bytes,
            }
        })
        .collect()
}

fn row(name: &str) -> Row {
    table().into_iter().find(|row| row.name == name).unwrap()
}

fn limits() -> Limits {
    let mut base = ContentLimits::prototype(ContentGrant {
        connection_epoch: 17,
        content_grant_epoch: 3,
    });
    base.max_candidate_targets = 128;
    Limits {
        base,
        hover_granted: false,
        press_granted: false,
        drag_granted: false,
        drag_axis_steps: 0,
        drag_max_rate_millihz: 0,
        max_overlays: 0,
        max_overlay_extent_px: 0,
        max_overlay_bytes: 0,
        overlay_lifetime_ms: 0,
    }
}

fn header(bytes: &[u8]) -> ShellFileHeader {
    [ShellFileClass::Candidate, ShellFileClass::Event]
        .into_iter()
        .find_map(|class| {
            decode_shell_file_record_at_revision(bytes, class, SHELL_FRAME_REVISION).ok()
        })
        .unwrap()
        .header
}

fn stream(row: &Row) -> Result<BoundFrame, ShellFilePayloadError> {
    let (kind, class) = match row.kind {
        "open" => (ShellFileKind::FrameStreamOpen, ShellFileClass::Candidate),
        "close" => (ShellFileKind::FrameStreamClose, ShellFileClass::Candidate),
        "opened" => (ShellFileKind::FrameStreamOpened, ShellFileClass::Event),
        "closed" => (ShellFileKind::FrameStreamClosed, ShellFileClass::Event),
        "outcome" => (ShellFileKind::FrameOutcome, ShellFileClass::Event),
        _ => panic!("{}", row.name),
    };
    let frame = decode(&row.bytes, class)?;
    assert_eq!(frame.record.kind(), kind, "{}", row.name);
    Ok(frame)
}

fn output_and_facts(record: &ShellFrameRecord) -> (u64, u64) {
    match record {
        ShellFrameRecord::Open { key, .. }
        | ShellFrameRecord::Close { key, .. }
        | ShellFrameRecord::Opened { key, .. }
        | ShellFrameRecord::Closed { key, .. } => (key.output.generation, key.facts_generation),
        ShellFrameRecord::Outcome {
            outcome,
            facts_generation,
            ..
        } => (outcome.output.generation, *facts_generation),
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_shared_bytes_decode_and_encode_as_listed() {
    let (mut seen, mut accepted) = (0, 0);
    for row in table() {
        seen += 1;
        let name = row.name;
        let found = if row.kind == "commit" {
            decode_commit(&limits(), &row.bytes).ok().map(|frame| {
                let again = encode_commit(header(&row.bytes), &limits(), &frame).unwrap();
                assert_eq!(again, row.bytes, "{name}");
                let scene = &frame.commit.candidate;
                assert_eq!(scene.facts_generation, 0, "{name}");
                (scene.output.generation, frame.binding_generation)
            })
        } else {
            stream(&row).ok().map(|frame| {
                let again = encode(header(&row.bytes), &frame).unwrap();
                assert_eq!(again, row.bytes, "{name}");
                let (output, facts) = output_and_facts(&frame.record);
                assert_eq!(facts, 0, "{name}");
                (output, frame.binding_generation)
            })
        };
        assert_eq!(found, row.accepted, "{name}");
        accepted += usize::from(found.is_some());
    }
    assert_eq!((seen, accepted), (187, 61));
}

/// The same output with the same generation gets a new binding when it returns.
/// Nothing else in the record tells the two apart.
#[test]
fn a_rebound_output_differs_only_in_its_binding() {
    for (kind, at) in [
        ("open", IN_KEY_OR_SCENE),
        ("close", IN_KEY_OR_SCENE),
        ("opened", IN_KEY_OR_SCENE),
        ("closed", IN_KEY_OR_SCENE),
        ("commit", IN_KEY_OR_SCENE),
        ("outcome", IN_OUTCOME),
    ] {
        let old = row(&format!("{kind}-7-11"));
        let new = row(&format!("{kind}-rebound"));
        assert_eq!(old.accepted, Some((7, 11)), "{kind}");
        assert_eq!(new.accepted, Some((7, 12)), "{kind}");
        let mut moved = old.bytes;
        moved[at..at + 8].copy_from_slice(&12u64.to_le_bytes());
        assert_eq!(moved, new.bytes, "{kind}");
    }
}

#[test]
fn encoding_refuses_zero_and_the_generation_of_outputs() {
    for kind in ["open", "close", "opened", "closed", "outcome"] {
        let row = row(&format!("{kind}-7-11"));
        let head = header(&row.bytes);
        let frame = stream(&row).unwrap();
        let mut zero = frame.clone();
        zero.binding_generation = 0;
        assert_eq!(
            encode(head, &zero),
            Err(ShellFilePayloadError::Identity),
            "{kind}"
        );
        let mut facts = frame;
        match &mut facts.record {
            ShellFrameRecord::Open { key, .. }
            | ShellFrameRecord::Close { key, .. }
            | ShellFrameRecord::Opened { key, .. }
            | ShellFrameRecord::Closed { key, .. } => key.facts_generation = 11,
            ShellFrameRecord::Outcome {
                facts_generation, ..
            } => *facts_generation = 11,
            other => panic!("{other:?}"),
        }
        assert_eq!(
            encode(head, &facts),
            Err(ShellFilePayloadError::Value),
            "{kind}"
        );
    }

    let row = row("commit-popout");
    let head = header(&row.bytes);
    let good = decode_commit(&limits(), &row.bytes).unwrap();
    let refused = |change: fn(&mut BoundCommit)| {
        let mut bad = good.clone();
        change(&mut bad);
        encode_commit(head, &limits(), &bad).unwrap_err()
    };
    assert!(matches!(
        refused(|bad| bad.binding_generation = 0),
        CommitError::Record(_)
    ));
    let value = CommitError::Record(ShellFilePayloadError::Value);
    assert_eq!(
        refused(|bad| bad.commit.candidate.facts_generation = 11),
        value
    );
    // One allocation id with two generations.
    assert_eq!(
        refused(|bad| {
            let surfaces = &mut bad.commit.candidate.surfaces;
            surfaces[1].allocation.id = surfaces[0].allocation.id;
        }),
        value
    );
}

#[test]
fn a_record_without_a_binding_has_no_place_here() {
    let commit = row("commit-7-11");
    assert_eq!(
        decode(&commit.bytes, ShellFileClass::Candidate),
        Err(ShellFileCodecError::Kind.into())
    );
    let grant = limits().base.grant;
    let refused = ShellFrameRecord::Refused {
        transaction: TransactionId::from_raw(1),
        grant,
        output: ContentOutputId {
            id: 5,
            generation: 7,
        },
        stream_id: 1,
        candidate_generation: 0,
        request_kind: ShellFileKind::FrameStreamOpen,
        reason: 3,
    };
    let head = ShellFileHeader {
        kind: ShellFileKind::FrameRefused,
        connection_epoch: grant.connection_epoch,
        submission_id: 0,
        sequence: 1,
    };
    let bytes = encode_shell_frame_record(head, &refused, SHELL_FRAME_REVISION).unwrap();
    assert_eq!(
        decode(&bytes, ShellFileClass::Event),
        Err(ShellFileCodecError::Kind.into())
    );
    let bound = BoundFrame {
        record: refused,
        binding_generation: 11,
    };
    assert_eq!(encode(head, &bound), Err(ShellFileCodecError::Kind.into()));
}
