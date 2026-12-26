//! Draft 3 of the shared pixel memory corpus, written by the owner of the C
//! codec from the same manifest. The files are unchanged copies;
//! `fixtures/pixel-ring-d3/vectors.sha256` holds their digests. A mismatch is
//! a question for both owners, not a reason to edit either side here.

use Family::{App, Control, Event, Frames, Source};
use Role::{Application, Shell};
use sophia_shell_protocol::pixel_ring::*;

#[path = "pixel_ring_shared/mod.rs"]
mod shared;

const RECORDS: &str = include_str!("fixtures/pixel-ring-d3/pixel-records.tsv");
const LAYOUT: &str = include_str!("fixtures/pixel-ring-d3/pixel-layout.tsv");
const ADMISSION: &str = include_str!("fixtures/pixel-ring-d3/pixel-admission.tsv");

fn rows<const N: usize>(text: &str) -> Vec<[&str; N]> {
    text.lines()
        .filter(|line| !line.starts_with('#'))
        .map(|line| {
            let fields: Vec<&str> = line.split('\t').collect();
            fields.try_into().expect("column count")
        })
        .collect()
}

fn number(text: &str) -> u64 {
    text.parse().expect("decimal")
}

fn role(name: &str) -> Role {
    match name {
        "app" => Application,
        "shell" => Shell,
        other => panic!("role {other}"),
    }
}

fn unhex(text: &str) -> Vec<u8> {
    assert!(text.len().is_multiple_of(2));
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&text[at..at + 2], 16).expect("hex"))
        .collect()
}

fn finish(mismatches: Vec<String>) {
    assert!(
        mismatches.is_empty(),
        "{} mismatches:\n{}",
        mismatches.len(),
        mismatches.join("\n")
    );
}

/// Builds the record that a row's values describe, without its bytes.
fn build(role: Role, family: Family, values: &[u64]) -> Result<Record, PixelRingError> {
    fn done<T>(record: Result<Checked<T>, PixelRingError>) -> Result<Record, PixelRingError>
    where
        Record: From<Checked<T>>,
    {
        record.map(Record::from)
    }
    fn code<T: Copy>(value: u64, codes: &[T]) -> T {
        codes[usize::try_from(value).unwrap() - 1]
    }
    let narrow = |value: u64| u32::try_from(value).expect("32-bit value");
    let flag = |value: u64| match value {
        0 => false,
        1 => true,
        other => panic!("flag {other}"),
    };
    let zeros = |values: &[u64]| assert!(values.iter().all(|value| *value == 0));
    let epochs = |v: &[u64]| Epochs {
        connection_epoch: v[0],
        content_grant_epoch: v[1],
        channel_generation: v[2],
    };
    let ring = |v: &[u64]| RingRef {
        id: v[0],
        generation: v[1],
    };
    let pair = |v: &[u64]| (v != [0, 0]).then(|| ring(v));
    let geometry = |v: &[u64]| RingGeometry {
        slots: narrow(v[0]),
        capacity: v[1],
    };
    let format = |value| code(value, &[PixelFormat::Bgra, PixelFormat::Bgrx]);
    let slot_use = |v: &[u64]| SlotUse {
        ring: narrow(v[0]),
        slot: narrow(v[1]),
        generation: v[2],
    };

    let (kind, v) = values.split_first().expect("kind");
    let count = match (family, kind) {
        (Control, 1) => 10,
        (Control, 2) => 17,
        (Control, 3..=5) => 5,
        (Source, 1) => 7,
        (Event, 1..=5) => 13,
        (Frames, 1) => 11,
        (Frames, 2 | 4) => 6,
        (Frames, 3) => 4,
        (App, 3) => 3,
        (Family::Channel, 1) => 20,
        (Family::Channel, 2) => 2,
        (Family::Channel, 3) => 3,
        other => panic!("record {other:?}"),
    };
    assert_eq!(v.len(), count, "value count of {family:?} {kind}");
    match (family, kind) {
        (Control, 1) => done(Checked::new(
            role,
            RingRequest {
                epochs: epochs(v),
                request: v[3],
                target: v[4],
                geometry: geometry(&v[5..]),
                format: format(v[7]),
                returned: pair(&v[8..10]),
            },
        )),
        (Control, 2) => done(Checked::new(
            role,
            ShellOffer {
                epochs: epochs(v),
                ring: ring(&v[3..]),
                offer: v[5],
                slot: narrow(v[6]),
                slot_generation: v[7],
                resource: v[8],
                resource_generation: v[9],
                allocation: v[10],
                allocation_generation: v[11],
                output: v[12],
                output_generation: v[13],
                topology_generation: v[14],
                width: narrow(v[15]),
                height: narrow(v[16]),
            },
        )),
        (Control, 3) => done(Checked::new(
            role,
            RingMapped {
                epochs: epochs(v),
                ring: ring(&v[3..]),
            },
        )),
        (Control, 4) => done(Checked::new(
            role,
            RingReturn {
                epochs: epochs(v),
                ring: ring(&v[3..]),
            },
        )),
        (Control, _) => done(Checked::new(
            role,
            RingDiscard {
                epochs: epochs(v),
                ring: ring(&v[3..]),
            },
        )),
        (Source, _) => done(Checked::new(
            role,
            RingSource {
                epochs: epochs(v),
                ring: ring(&v[3..]),
                geometry: geometry(&v[5..]),
            },
        )),
        (Event, 1) => {
            assert!(matches!(v[10], 15 | 31));
            zeros(&v[11..12]);
            let record = RingGranted {
                epochs: epochs(v),
                ring: ring(&v[3..]),
                sequence: v[5],
                request: v[6],
                geometry: geometry(&v[7..]),
                format: format(v[9]),
                reader_cannot_write: v[10] == 31,
                reused: flag(v[12]),
            };
            done(Checked::new(role, record))
        }
        (Event, 2) => {
            zeros(&v[7..]);
            let record = RingReady {
                epochs: epochs(v),
                ring: ring(&v[3..]),
                sequence: v[5],
                request: v[6],
            };
            done(Checked::new(role, record))
        }
        (Event, 3) => {
            zeros(&v[7..11]);
            zeros(&v[12..]);
            let reasons = [
                RingRefusedReason::LimitReached,
                RingRefusedReason::LimitPermanent,
                RingRefusedReason::Deadline,
                RingRefusedReason::Storage,
                RingRefusedReason::Cancelled,
            ];
            let record = RingRefused {
                epochs: epochs(v),
                ring: pair(&v[3..5]),
                sequence: v[5],
                request: v[6],
                reason: code(v[11], &reasons),
            };
            done(Checked::new(role, record))
        }
        (Event, 4) => done(Checked::new(
            role,
            SlotReleased {
                epochs: epochs(v),
                ring: ring(&v[3..]),
                sequence: v[5],
                offer: v[6],
                slot: narrow(v[7]),
                slot_generation: v[8],
                resource: v[9],
                resource_generation: v[10],
                reason: u16::try_from(v[11]).expect("reason"),
                changed_generation: flag(v[12]),
            },
        )),
        (Event, _) => {
            zeros(&v[6..11]);
            zeros(&v[12..]);
            let reasons = [
                RingClosedReason::Returned,
                RingClosedReason::GrantEnded,
                RingClosedReason::GuaranteeBroken,
                RingClosedReason::Discarded,
                RingClosedReason::Session,
            ];
            let record = RingClosed {
                epochs: epochs(v),
                ring: ring(&v[3..]),
                sequence: v[5],
                reason: code(v[11], &reasons),
            };
            done(Checked::new(role, record))
        }
        (Frames, 1) => done(Checked::new(
            role,
            FrameOffer {
                frame: v[0],
                configure: v[1],
                width: narrow(v[2]),
                height: narrow(v[3]),
                damage: Damage {
                    x: narrow(v[4]),
                    y: narrow(v[5]),
                    width: narrow(v[6]),
                    height: narrow(v[7]),
                },
                source: slot_use(&v[8..]),
            },
        )),
        (Frames, 2) => {
            zeros(&v[4..]);
            let causes = [
                OutcomeCause::GenerationChanged,
                OutcomeCause::PixelFormat,
                OutcomeCause::Deadline,
                OutcomeCause::Cancelled,
                OutcomeCause::GuaranteeBroken,
            ];
            let result = match (v[2], v[3]) {
                (2, 0) => OutcomeResult::Superseded,
                (3, cause) => OutcomeResult::Refused(code(cause, &causes)),
                (4, 0) => OutcomeResult::Accepted,
                other => panic!("outcome {other:?}"),
            };
            let record = Outcome {
                serial: v[0],
                frame: v[1],
                result,
            };
            done(Checked::new(role, record))
        }
        (Frames, 3) => done(Checked::new(
            role,
            Released {
                serial: v[0],
                source: slot_use(&v[1..]),
            },
        )),
        (Frames, _) => {
            let causes = [
                NeverShownCause::Withdrawn,
                NeverShownCause::EngineEnded,
                NeverShownCause::NotShowable,
            ];
            let result = match (v[2], v[3]) {
                (1, 0) => PresentedResult::Shown {
                    time_usec: v[4],
                    refresh_count: v[5],
                },
                (2, cause) => {
                    zeros(&v[4..]);
                    PresentedResult::NeverShown(code(cause, &causes))
                }
                other => panic!("presented {other:?}"),
            };
            let record = Presented {
                serial: v[0],
                frame: v[1],
                result,
            };
            done(Checked::new(role, record))
        }
        (Family::Channel, 1) => {
            let mut endpoint = [0; 64];
            for (chunk, word) in endpoint.chunks_exact_mut(8).zip(&v[12..]) {
                chunk.copy_from_slice(&word.to_le_bytes());
            }
            done(Checked::new(
                role,
                Channel {
                    serial: v[0],
                    epochs: epochs(&v[1..]),
                    max_slot_bytes: v[4],
                    max_grant_bytes: v[5],
                    max_width: narrow(v[6]),
                    max_height: narrow(v[7]),
                    max_slots: narrow(v[8]),
                    hello_timeout_ms: narrow(v[9]),
                    validation_timeout_ms: narrow(v[10]),
                    endpoint_length: narrow(v[11]),
                    endpoint,
                },
            ))
        }
        (Family::Channel, 2) => done(Checked::new(
            role,
            ChannelReady {
                serial: v[0],
                channel_generation: v[1],
            },
        )),
        (Family::Channel, _) => done(Checked::new(
            role,
            ChannelClosed {
                serial: v[0],
                channel_generation: v[1],
                reason: code(
                    v[2],
                    &[
                        ChannelClosedReason::PeerDisconnect,
                        ChannelClosedReason::ProtocolFault,
                        ChannelClosedReason::HelloTimeout,
                        ChannelClosedReason::GrantRevoked,
                    ],
                ),
            },
        )),
        (App, _) => {
            let causes = [
                CreateRefusedCause::WindowLimit,
                CreateRefusedCause::Budget,
                CreateRefusedCause::NotPermitted,
                CreateRefusedCause::NoPixelPath,
                CreateRefusedCause::BudgetPermanent,
            ];
            let record = CreateRefused {
                serial: v[0],
                request: v[1],
                cause: code(v[2], &causes),
            };
            done(Checked::new(role, record))
        }
    }
}

#[test]
fn records_match_the_shared_corpus() {
    let (mut accepted, mut refused) = (0, 0);
    let mut mismatches = Vec::new();
    for [name, role_name, family, verdict, hex, values] in rows(RECORDS) {
        let role = role(role_name);
        let family = match family {
            "control" => Control,
            "source" => Source,
            "event" => Event,
            "frames" => Frames,
            "app" => App,
            other => panic!("family {other}"),
        };
        let bytes = unhex(hex);
        let decoded = Record::decode(role, family, &bytes);
        match verdict {
            "ok" => {
                accepted += 1;
                let values: Vec<u64> = values.split(',').map(number).collect();
                let expected = build(role, family, &values);
                if expected.is_err() || decoded != expected {
                    mismatches.push(format!("{name}: expected {expected:?}, got {decoded:?}"));
                }
                if let Ok(record) = expected
                    && record.encode() != bytes
                {
                    mismatches.push(format!("{name}: encoded {:02x?}", record.encode()));
                }
            }
            "reject" => {
                refused += 1;
                assert_eq!(values, "-", "{name}");
                if let Ok(record) = decoded {
                    mismatches.push(format!("{name}: expected refusal, got {record:?}"));
                }
            }
            other => panic!("verdict {other}"),
        }
    }
    finish(mismatches);
    assert_eq!((accepted, refused), (70, 634));
}

#[test]
fn layouts_match_the_shared_corpus() {
    let (mut accepted, mut refused) = (0, 0);
    let mut mismatches = Vec::new();
    for [name, role_name, slots, capacity, extent, source] in rows(LAYOUT) {
        let expected = (number(extent), number(source));
        // A slot count beyond 32 bits cannot reach the layout.
        let got = u32::try_from(number(slots))
            .ok()
            .and_then(|slots| {
                let capacity = number(capacity);
                let geometry = RingGeometry { slots, capacity };
                geometry.layout(role(role_name)).ok()
            })
            .map_or((0, 0), |layout| {
                (layout.slot_extent(), layout.source_bytes())
            });
        if expected == (0, 0) {
            refused += 1;
        } else {
            accepted += 1;
        }
        if got != expected {
            mismatches.push(format!("{name}: expected {expected:?}, got {got:?}"));
        }
    }
    finish(mismatches);
    assert_eq!((accepted, refused), (11, 11));
}

#[test]
fn admissions_match_the_shared_corpus() {
    let (mut accepted, mut refused) = (0, 0);
    let mut mismatches = Vec::new();
    for [
        name,
        capacity,
        width,
        height,
        x,
        y,
        damage_width,
        damage_height,
        first,
        previous,
        offered,
        image_bytes,
    ] in rows(ADMISSION)
    {
        let narrow = |text| u32::try_from(number(text)).expect("32-bit value");
        let frame = FrameAdmission {
            capacity: number(capacity),
            width: narrow(width),
            height: narrow(height),
            damage: Damage {
                x: narrow(x),
                y: narrow(y),
                width: narrow(damage_width),
                height: narrow(damage_height),
            },
            first_after_configure: match first {
                "0" => false,
                "1" => true,
                other => panic!("first {other}"),
            },
            previous_generation: number(previous),
            offered_generation: number(offered),
        };
        let expected = number(image_bytes);
        let got = frame.image_bytes();
        if expected == 0 {
            refused += 1;
        } else {
            accepted += 1;
        }
        if got.unwrap_or(0) != expected {
            mismatches.push(format!("{name}: expected {expected}, got {got:?}"));
        }
    }
    finish(mismatches);
    assert_eq!((accepted, refused), (6, 23));
}
