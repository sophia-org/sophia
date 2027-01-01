//! Draft shell revision 22 `OutputBindings`, kind 9. The bytes here are written
//! out by hand from the draft's layout, so neither codec half vouches for the
//! other.
#![cfg(feature = "experimental-shell-r22")]
use sophia_shell_protocol::shell_files::{ShellFileCodecError as Codec, ShellFilePayloadError};
use sophia_shell_protocol::shell_r22::{BindingState::*, UnboundReason::*, *};
use sophia_shell_protocol::{ContentGrant, ContentOutputId, TransactionId};

const ROW: usize = 80;

fn row(id: u64, state: BindingState) -> OutputBinding {
    let generation = 9;
    OutputBinding {
        output: ContentOutputId { id, generation },
        state,
    }
}

fn value(rows: Vec<OutputBinding>) -> OutputBindings {
    OutputBindings {
        transaction: TransactionId::from_raw(4),
        grant: ContentGrant {
            connection_epoch: 3,
            content_grant_epoch: 5,
        },
        facts_generation: 6,
        bindings_revision: 7,
        rows,
    }
}

/// One row in each state.
fn three() -> OutputBindings {
    value(vec![
        row(
            20,
            Bound {
                generation: 12,
                source: 2,
            },
        ),
        row(
            10,
            Retiring {
                generation: 11,
                source: 1,
            },
        ),
        row(30, Unbound(SourceSettling)),
    ])
}

fn three_bytes() -> Vec<u8> {
    let mut bytes = vec![0; ROW + 3 * 40];
    for (at, byte) in [
        (0, 200), // whole size
        (4, 1),   // API version
        (6, 9),   // kind
        (8, 3),   // connection epoch
        (32, 4),  // transaction
        (40, 3),  // grant connection epoch
        (48, 5),  // grant content epoch
        (56, 6),  // facts generation
        (64, 3),  // rows
        (72, 7),  // bindings revision
        (80, 20), // Bound: output, output generation, binding, state, source
        (88, 9),
        (96, 12),
        (104, 1),
        (108, 2),
        (120, 10), // Retiring
        (128, 9),
        (136, 11),
        (144, 2),
        (148, 1),
        (160, 30), // None, reason 4
        (168, 9),
        (184, 3),
        (186, 4),
    ] {
        bytes[at] = byte;
    }
    bytes
}

#[test]
fn every_state_has_its_exact_bytes() {
    assert_eq!(three().encode(3).unwrap(), three_bytes());
    assert_eq!(OutputBindings::decode(&three_bytes(), 3), Ok(three()));
    let empty = value(vec![]).encode(1).unwrap();
    assert_eq!(empty.len(), ROW);
    assert_eq!(OutputBindings::decode(&empty, 1), Ok(value(vec![])));
}

/// 16 outputs, and three bindings whose outputs have left: the largest file.
#[test]
fn the_largest_object_is_nineteen_rows() {
    let mut rows: Vec<_> = (1..=16).map(|id| row(id, Unbound(NoSource))).collect();
    rows.extend((1..=3).map(|n| {
        row(
            u64::MAX - n,
            Retiring {
                generation: n,
                source: n as u32,
            },
        )
    }));
    let full = value(rows.clone());
    let bytes = full.encode(3).unwrap();
    assert_eq!(bytes.len(), 840);
    assert_eq!(OutputBindings::decode(&bytes, 3), Ok(full));

    // 17 rows in Outputs are impossible, whatever the total.
    rows[16] = row(17, Unbound(NoSource));
    assert_eq!(
        value(rows.clone()).encode(3),
        Err(ShellFilePayloadError::Value)
    );
    rows.push(row(40, Unbound(NoSource)));
    assert_eq!(value(rows).encode(3), Err(Codec::Length.into()));
    let mut long = bytes;
    long.extend([0; 40]);
    long[..4].copy_from_slice(&880u32.to_le_bytes());
    long[64] = 20;
    assert_eq!(OutputBindings::decode(&long, 3), Err(Codec::Length.into()));
}

#[test]
fn the_number_of_sources_is_the_connections_own() {
    for max in [0, 4, u32::MAX] {
        assert!(
            OutputBindings::decode(&three_bytes(), max).is_err(),
            "{max}"
        );
        assert!(value(vec![]).encode(max).is_err(), "{max}");
    }
    assert!(OutputBindings::decode(&three_bytes(), 2).is_ok());
    assert!(OutputBindings::decode(&three_bytes(), 1).is_err());
    assert!(three().encode(1).is_err());
}

#[test]
fn repeated_identities_are_refused_both_ways() {
    for (at, from) in [(120, 80), (136, 96), (148, 108)] {
        let mut bytes = three_bytes();
        bytes[at] = bytes[from];
        let refused = OutputBindings::decode(&bytes, 3);
        assert_eq!(refused, Err(ShellFilePayloadError::Value), "{at}");
    }
    let bound = Bound {
        generation: 1,
        source: 1,
    };
    for other in [
        row(1, Unbound(LeftOut)),
        row(
            2,
            Bound {
                generation: 1,
                source: 2,
            },
        ),
        row(
            2,
            Retiring {
                generation: 2,
                source: 1,
            },
        ),
    ] {
        assert!(value(vec![row(1, bound), other]).encode(3).is_err());
    }
}

/// No bytes that decode may lose anything: what is accepted is written back
/// the same. That covers every reserved field and every length.
#[test]
fn whatever_is_accepted_is_written_back_the_same() {
    let good = three_bytes();
    for at in 0..good.len() {
        assert!(OutputBindings::decode(&good[..at], 3).is_err(), "{at}");
        for bit in 0..8 {
            let mut bytes = good.clone();
            bytes[at] ^= 1 << bit;
            if let Ok(value) = OutputBindings::decode(&bytes, 3) {
                assert_eq!(value.encode(3).unwrap(), bytes, "{at} {bit}");
            }
        }
    }
    for at in [4, 6, 16, 24, 68, 112, 152, 176, 188, 192] {
        let mut bytes = good.clone();
        bytes[at] ^= 0x10;
        assert!(OutputBindings::decode(&bytes, 3).is_err(), "{at}");
    }
}

/// The C SDK's independent table, kept as a byte copy of its
/// `src/tests/shell_r22_bindings.tsv`. Both SDKs must accept and refuse the
/// same files and write the same bytes.
#[test]
fn the_table_shared_with_the_c_sdk_agrees() {
    let (mut accepted, mut refused) = (0, 0);
    for line in include_str!("fixtures/shell_r22_bindings.tsv").lines() {
        if line.starts_with('#') {
            continue;
        }
        let cells: Vec<_> = line.split('\t').collect();
        let [name, _, max, result, hex] = cells[..] else {
            panic!("{line}");
        };
        let max = max.parse().unwrap();
        let bytes: Vec<u8> = (0..hex.len())
            .step_by(2)
            .map(|at| u8::from_str_radix(&hex[at..at + 2], 16).unwrap())
            .collect();
        let decoded = OutputBindings::decode(&bytes, max);
        match result {
            "accept" => {
                let value = decoded.unwrap_or_else(|error| panic!("{name}: {error:?}"));
                assert_eq!(value.encode(max).unwrap(), bytes, "{name}");
                accepted += 1;
            }
            "refuse" => {
                assert!(decoded.is_err(), "{name}");
                refused += 1;
            }
            _ => panic!("{line}"),
        }
    }
    assert_eq!((accepted, refused), (12, 44));
}

/// Each shared announcement at the revision of its session. What needs the
/// connection (its epoch) is checked by the client's tests.
#[test]
fn only_revision_22_can_announce_kind_nine() {
    use sophia_shell_protocol::shell_files::{
        ShellFileKind, decode_shell_file_object_published_at_revision as decode,
        encode_shell_file_object_published_body_at_revision as encode,
    };
    let mut seen = 0;
    for line in include_str!("fixtures/shell_r22_objects.tsv").lines() {
        let cells: Vec<_> = line.split('\t').collect();
        let [name, _, "announce", session, result, hex] = cells[..] else {
            continue;
        };
        if name == "say-wrong-epoch" {
            continue;
        }
        seen += 1;
        let bytes: Vec<u8> = (0..hex.len())
            .step_by(2)
            .map(|at| u8::from_str_radix(&hex[at..at + 2], 16).unwrap())
            .collect();
        let revision = match session {
            "bar-22" => 22,
            "bar-20" => 20,
            _ => 19,
        };
        let read = decode(&bytes, revision);
        assert_eq!(read.is_ok(), result == "accept", "{name}");
        if let Ok(value) = read {
            assert_eq!(encode(value, 22).unwrap(), bytes[32..], "{name}");
            let bindings = value.object == ShellFileKind::OutputBindings;
            for older in 1..22 {
                assert_eq!(decode(&bytes, older).is_err(), bindings, "{name} {older}");
                assert_eq!(encode(value, older).is_err(), bindings, "{name} {older}");
            }
        }
    }
    assert_eq!(seen, 13);
}
