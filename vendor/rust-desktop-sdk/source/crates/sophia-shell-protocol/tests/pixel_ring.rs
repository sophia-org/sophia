//! The version 1 shared pixel memory records. Every hex vector here was written by
//! hand from the field tables, never printed by the encoder. Each word of a
//! vector has a distinct value, so exchanged fields show.

// The byte ranges of a vector are lists of ranges, some with one entry.
#![allow(clippy::single_range_in_vec_init)]

use std::ops::Range;

use Family::{App, Control, Event, Frames, Source};
use Role::{Application, Shell};
use sophia_shell_protocol::pixel_ring::*;

const ROLES: [Role; 2] = [Application, Shell];
const FAMILIES: [Family; 5] = [Control, Source, Event, Frames, App];

const EPOCHS: Epochs = Epochs {
    connection_epoch: 0x0102_0304_0506_0708,
    content_grant_epoch: 0x1112_1314_1516_1718,
    channel_generation: 0x2122_2324_2526_2728,
};
const APP_RING: RingRef = RingRef {
    id: 0x3132_3334,
    generation: 0x4142_4344_4546_4748,
};
const SHELL_RING: RingRef = RingRef {
    id: 0x3132_3334_3536_3738,
    generation: 0x4142_4344_4546_4748,
};
const APP_GEOMETRY: RingGeometry = RingGeometry {
    slots: 3,
    capacity: 33_177_600,
};
const SHELL_GEOMETRY: RingGeometry = RingGeometry {
    slots: 2,
    capacity: 4_194_304,
};
const SEQUENCE: u64 = 0x5152_5354_5556_5758;
const REQUEST: u64 = 0x6162_6364_6566_6768;
const OFFER: u64 = 0x7172_7374_7576_7778;
const SLOT_GENERATION: u64 = 0x8182_8384_8586_8788;
const SERIAL: u64 = 0x0a0b_0c0d_0e0f_1011;
const FRAME: u64 = 0x1a1b_1c1d_1e1f_2021;
const SLOT_USE: SlotUse = SlotUse {
    ring: 0x3132_3334,
    slot: 3,
    generation: SLOT_GENERATION,
};

fn unhex(text: &str) -> Vec<u8> {
    let digits: Vec<u8> = text
        .bytes()
        .filter(|byte| !byte.is_ascii_whitespace())
        .map(|byte| (byte as char).to_digit(16).unwrap() as u8)
        .collect();
    assert_eq!(digits.len() % 2, 0);
    digits
        .chunks(2)
        .map(|pair| pair[0] << 4 | pair[1])
        .collect()
}

struct Vector {
    name: &'static str,
    role: Role,
    family: Family,
    /// The same bytes also have a valid shape for the other role.
    either_role: bool,
    bytes: Vec<u8>,
    record: Record,
    /// Bytes that must be zero: unused ones, and the high bytes of words
    /// whose largest value fits in fewer.
    zero: Vec<Range<usize>>,
    /// Offset and width of every field that must not be zero but is
    /// otherwise free.
    nonzero: Vec<(usize, usize)>,
}

fn vector<T>(
    name: &'static str,
    (role, family, either_role): (Role, Family, bool),
    hex: &str,
    record: Result<Checked<T>, PixelRingError>,
    zero: &[Range<usize>],
    nonzero: &[(usize, usize)],
) -> Vector
where
    Record: From<Checked<T>>,
{
    Vector {
        name,
        role,
        family,
        either_role,
        bytes: unhex(hex),
        record: record
            .unwrap_or_else(|error| panic!("{name}: {error}"))
            .into(),
        zero: zero.to_vec(),
        nonzero: nonzero.to_vec(),
    }
}

const PX_IDENTITY: [(usize, usize); 5] = [(16, 8), (24, 8), (32, 8), (40, 8), (48, 8)];

fn identity_and(more: &[(usize, usize)]) -> Vec<(usize, usize)> {
    [&PX_IDENTITY[..], more].concat()
}

fn control_vectors() -> Vec<Vector> {
    let epochs = EPOCHS;
    let (app_ring, shell_ring) = (APP_RING, SHELL_RING);
    vec![
        vector(
            "app RingRequest naming returned memory",
            (Application, Control, false),
            "60000000 50584331 0100000000000000
             0807060504030201 1817161514131211 2827262524232221
             6867666564636261 a100000000000000
             0300000000000000 0040fa0100000000 0200000000000000
             3433323100000000 4847464544434241",
            Checked::new(
                Application,
                RingRequest {
                    epochs,
                    request: REQUEST,
                    target: window_target(b"00000000000000a1").unwrap(),
                    geometry: APP_GEOMETRY,
                    format: PixelFormat::Bgrx,
                    returned: Some(app_ring),
                },
            ),
            &[57..64, 68..72, 73..80, 84..88],
            &identity_and(&[(80, 8), (88, 8)]),
        ),
        vector(
            "shell RingRequest",
            (Shell, Control, false),
            "60000000 50584331 0100000000000000
             0807060504030201 1817161514131211 2827262524232221
             6867666564636261 0000000000000000
             0200000000000000 0000400000000000 0100000000000000
             0000000000000000 0000000000000000",
            Checked::new(
                Shell,
                RingRequest {
                    epochs,
                    request: REQUEST,
                    target: 0,
                    geometry: SHELL_GEOMETRY,
                    format: PixelFormat::Bgra,
                    returned: None,
                },
            ),
            &[48..56, 57..64, 67..72, 73..80, 80..96],
            &[(16, 8), (24, 8), (32, 8), (40, 8)],
        ),
        vector(
            "shell Offer",
            (Shell, Control, false),
            "98000000 50584331 0200000000000000
             0807060504030201 1817161514131211 2827262524232221
             3837363534333231 4847464544434241
             7877767574737271 0300000000000000 8887868584838281
             9897969594939291 a8a7a6a5a4a3a2a1
             b8b7b6b5b4b3b2b1 c8c7c6c5c4c3c2c1
             d8d7d6d5d4d3d2d1 e8e7e6e5e4e3e2e1
             f8f7f6f5f4f3f2f1
             0403020100000000 0807060500000000",
            Checked::new(
                Shell,
                ShellOffer {
                    epochs,
                    ring: shell_ring,
                    offer: OFFER,
                    slot: 3,
                    slot_generation: SLOT_GENERATION,
                    resource: 0x9192_9394_9596_9798,
                    resource_generation: 0xa1a2_a3a4_a5a6_a7a8,
                    allocation: 0xb1b2_b3b4_b5b6_b7b8,
                    allocation_generation: 0xc1c2_c3c4_c5c6_c7c8,
                    output: 0xd1d2_d3d4_d5d6_d7d8,
                    output_generation: 0xe1e2_e3e4_e5e6_e7e8,
                    topology_generation: 0xf1f2_f3f4_f5f6_f7f8,
                    width: 0x0102_0304,
                    height: 0x0506_0708,
                },
            ),
            &[65..72, 140..144, 148..152],
            &identity_and(&[
                (56, 8),
                (80, 8),
                (88, 8),
                (96, 8),
                (104, 8),
                (112, 8),
                (120, 8),
                (128, 8),
                (136, 4),
                (144, 4),
            ]),
        ),
        vector(
            "app RingMapped",
            (Application, Control, true),
            "38000000 50584331 0300000000000000
             0807060504030201 1817161514131211 2827262524232221
             3433323100000000 4847464544434241",
            Checked::new(
                Application,
                RingMapped {
                    epochs,
                    ring: app_ring,
                },
            ),
            &[44..48],
            &PX_IDENTITY,
        ),
        vector(
            "shell RingMapped",
            (Shell, Control, false),
            "38000000 50584331 0300000000000000
             0807060504030201 1817161514131211 2827262524232221
             3837363534333231 4847464544434241",
            Checked::new(
                Shell,
                RingMapped {
                    epochs,
                    ring: shell_ring,
                },
            ),
            &[],
            &PX_IDENTITY,
        ),
        // The shell never returns a ring, so the other role is refused.
        vector(
            "app RingReturn",
            (Application, Control, false),
            "38000000 50584331 0400000000000000
             0807060504030201 1817161514131211 2827262524232221
             3433323100000000 4847464544434241",
            Checked::new(
                Application,
                RingReturn {
                    epochs,
                    ring: app_ring,
                },
            ),
            &[44..48],
            &PX_IDENTITY,
        ),
        vector(
            "app RingDiscard",
            (Application, Control, true),
            "38000000 50584331 0500000000000000
             0807060504030201 1817161514131211 2827262524232221
             3433323100000000 4847464544434241",
            Checked::new(
                Application,
                RingDiscard {
                    epochs,
                    ring: app_ring,
                },
            ),
            &[44..48],
            &PX_IDENTITY,
        ),
        vector(
            "shell RingDiscard",
            (Shell, Control, false),
            "38000000 50584331 0500000000000000
             0807060504030201 1817161514131211 2827262524232221
             3837363534333231 4847464544434241",
            Checked::new(
                Shell,
                RingDiscard {
                    epochs,
                    ring: shell_ring,
                },
            ),
            &[],
            &PX_IDENTITY,
        ),
    ]
}

fn source_vectors() -> Vec<Vector> {
    let epochs = EPOCHS;
    vec![
        vector(
            "app RingSource",
            (Application, Source, false),
            "48000000 50584631 0100000000000000
             0807060504030201 1817161514131211 2827262524232221
             3433323100000000 4847464544434241
             0300000000000000 0040fa0100000000",
            Checked::new(
                Application,
                RingSource {
                    epochs,
                    ring: APP_RING,
                    geometry: APP_GEOMETRY,
                },
            ),
            &[44..48, 57..64, 68..72],
            &PX_IDENTITY,
        ),
        vector(
            "shell RingSource",
            (Shell, Source, false),
            "48000000 50584631 0100000000000000
             0807060504030201 1817161514131211 2827262524232221
             3837363534333231 4847464544434241
             0200000000000000 0000400000000000",
            Checked::new(
                Shell,
                RingSource {
                    epochs,
                    ring: SHELL_RING,
                    geometry: SHELL_GEOMETRY,
                },
            ),
            &[57..64, 67..72],
            &PX_IDENTITY,
        ),
    ]
}

fn event_vectors() -> Vec<Vector> {
    let epochs = EPOCHS;
    let (sequence, request) = (SEQUENCE, REQUEST);
    let numbered = identity_and(&[(56, 8), (64, 8)]);
    vec![
        vector(
            "app RingGranted, reused, all guarantees",
            (Application, Event, false),
            "78000000 50584531 0100000000000000
             0807060504030201 1817161514131211 2827262524232221
             3433323100000000 4847464544434241
             5857565554535251 6867666564636261
             0300000000000000 0040fa0100000000 0200000000000000
             1f00000000000000 0000000000000000 0100000000000000",
            Checked::new(
                Application,
                RingGranted {
                    epochs,
                    ring: APP_RING,
                    sequence,
                    request,
                    geometry: APP_GEOMETRY,
                    format: PixelFormat::Bgrx,
                    reader_cannot_write: true,
                    reused: true,
                },
            ),
            &[44..48, 73..80, 84..88, 89..96, 97..104, 104..112, 113..120],
            &numbered,
        ),
        vector(
            "shell RingGranted, required guarantees",
            (Shell, Event, false),
            "78000000 50584531 0100000000000000
             0807060504030201 1817161514131211 2827262524232221
             3837363534333231 4847464544434241
             5857565554535251 6867666564636261
             0200000000000000 0000400000000000 0100000000000000
             0f00000000000000 0000000000000000 0000000000000000",
            Checked::new(
                Shell,
                RingGranted {
                    epochs,
                    ring: SHELL_RING,
                    sequence,
                    request,
                    geometry: SHELL_GEOMETRY,
                    format: PixelFormat::Bgra,
                    reader_cannot_write: false,
                    reused: false,
                },
            ),
            &[73..80, 83..88, 89..96, 97..104, 104..120],
            &numbered,
        ),
        vector(
            "app RingReady",
            (Application, Event, true),
            "78000000 50584531 0200000000000000
             0807060504030201 1817161514131211 2827262524232221
             3433323100000000 4847464544434241
             5857565554535251 6867666564636261
             0000000000000000 0000000000000000 0000000000000000
             0000000000000000 0000000000000000 0000000000000000",
            Checked::new(
                Application,
                RingReady {
                    epochs,
                    ring: APP_RING,
                    sequence,
                    request,
                },
            ),
            &[44..48, 72..120],
            &numbered,
        ),
        vector(
            "shell RingReady",
            (Shell, Event, false),
            "78000000 50584531 0200000000000000
             0807060504030201 1817161514131211 2827262524232221
             3837363534333231 4847464544434241
             5857565554535251 6867666564636261
             0000000000000000 0000000000000000 0000000000000000
             0000000000000000 0000000000000000 0000000000000000",
            Checked::new(
                Shell,
                RingReady {
                    epochs,
                    ring: SHELL_RING,
                    sequence,
                    request,
                },
            ),
            &[72..120],
            &numbered,
        ),
        vector(
            "app RingRefused before a grant",
            (Application, Event, true),
            "78000000 50584531 0300000000000000
             0807060504030201 1817161514131211 2827262524232221
             0000000000000000 0000000000000000
             5857565554535251 6867666564636261
             0000000000000000 0000000000000000 0000000000000000
             0000000000000000 0200000000000000 0000000000000000",
            Checked::new(
                Application,
                RingRefused {
                    epochs,
                    ring: None,
                    sequence,
                    request,
                    reason: RingRefusedReason::LimitPermanent,
                },
            ),
            // One nonzero byte in either ring word breaks the pair.
            &[40..56, 72..104, 105..112, 112..120],
            &[(16, 8), (24, 8), (32, 8), (56, 8), (64, 8)],
        ),
        vector(
            "app RingRefused after a grant",
            (Application, Event, true),
            "78000000 50584531 0300000000000000
             0807060504030201 1817161514131211 2827262524232221
             3433323100000000 4847464544434241
             5857565554535251 6867666564636261
             0000000000000000 0000000000000000 0000000000000000
             0000000000000000 0500000000000000 0000000000000000",
            Checked::new(
                Application,
                RingRefused {
                    epochs,
                    ring: Some(APP_RING),
                    sequence,
                    request,
                    reason: RingRefusedReason::Cancelled,
                },
            ),
            &[44..48, 72..104, 105..112, 112..120],
            &numbered,
        ),
        vector(
            "shell RingRefused after a grant",
            (Shell, Event, false),
            "78000000 50584531 0300000000000000
             0807060504030201 1817161514131211 2827262524232221
             3837363534333231 4847464544434241
             5857565554535251 6867666564636261
             0000000000000000 0000000000000000 0000000000000000
             0000000000000000 0400000000000000 0000000000000000",
            Checked::new(
                Shell,
                RingRefused {
                    epochs,
                    ring: Some(SHELL_RING),
                    sequence,
                    request,
                    reason: RingRefusedReason::Storage,
                },
            ),
            &[72..104, 105..112, 112..120],
            &numbered,
        ),
        vector(
            "shell SlotReleased",
            (Shell, Event, false),
            "78000000 50584531 0400000000000000
             0807060504030201 1817161514131211 2827262524232221
             3837363534333231 4847464544434241
             5857565554535251 7877767574737271
             0200000000000000 8887868584838281
             9897969594939291 a8a7a6a5a4a3a2a1
             feca000000000000 0100000000000000",
            Checked::new(
                Shell,
                SlotReleased {
                    epochs,
                    ring: SHELL_RING,
                    sequence,
                    offer: OFFER,
                    slot: 2,
                    slot_generation: SLOT_GENERATION,
                    resource: 0x9192_9394_9596_9798,
                    resource_generation: 0xa1a2_a3a4_a5a6_a7a8,
                    reason: 0xcafe,
                    changed_generation: true,
                },
            ),
            &[73..80, 106..112, 113..120],
            &identity_and(&[(56, 8), (64, 8), (88, 8), (96, 8), (104, 2)]),
        ),
        // Reason 1, returned, is not valid for the shell.
        vector(
            "app RingClosed",
            (Application, Event, false),
            "78000000 50584531 0500000000000000
             0807060504030201 1817161514131211 2827262524232221
             3433323100000000 4847464544434241
             5857565554535251 0000000000000000
             0000000000000000 0000000000000000 0000000000000000
             0000000000000000 0100000000000000 0000000000000000",
            Checked::new(
                Application,
                RingClosed {
                    epochs,
                    ring: APP_RING,
                    sequence,
                    reason: RingClosedReason::Returned,
                },
            ),
            &[44..48, 64..104, 105..112, 112..120],
            &identity_and(&[(56, 8)]),
        ),
        vector(
            "shell RingClosed",
            (Shell, Event, false),
            "78000000 50584531 0500000000000000
             0807060504030201 1817161514131211 2827262524232221
             3837363534333231 4847464544434241
             5857565554535251 0000000000000000
             0000000000000000 0000000000000000 0000000000000000
             0000000000000000 0400000000000000 0000000000000000",
            Checked::new(
                Shell,
                RingClosed {
                    epochs,
                    ring: SHELL_RING,
                    sequence,
                    reason: RingClosedReason::Discarded,
                },
            ),
            &[64..104, 105..112, 112..120],
            &identity_and(&[(56, 8)]),
        ),
    ]
}

fn application_vectors() -> Vec<Vector> {
    let frames = (Application, Frames, false);
    let (serial, frame) = (SERIAL, FRAME);
    let outcome = |result| {
        Checked::new(
            Application,
            Outcome {
                serial,
                frame,
                result,
            },
        )
    };
    let presented = |result| {
        Checked::new(
            Application,
            Presented {
                serial,
                frame,
                result,
            },
        )
    };
    vec![
        vector(
            "FrameOffer",
            frames,
            "53415731 0100 0000 21201f1e1d1c1b1a
             38373635343332f1
             04030201 08070605 14131211 18171615 24232221 28272625
             34333231 03000000 8887868584838281
             0000000000000000 0000000000000000",
            Checked::new(
                Application,
                FrameOffer {
                    frame,
                    configure: 0xf132_3334_3536_3738,
                    width: 0x0102_0304,
                    height: 0x0506_0708,
                    damage: Damage {
                        x: 0x1112_1314,
                        y: 0x1516_1718,
                        width: 0x2122_2324,
                        height: 0x2526_2728,
                    },
                    source: SLOT_USE,
                },
            ),
            &[6..8, 53..56, 64..80],
            &[(8, 8), (16, 8), (24, 4), (28, 4), (48, 4)],
        ),
        vector(
            "Outcome refused",
            frames,
            "53415731 0200 0000 11100f0e0d0c0b0a
             21201f1e1d1c1b1a 03000000 05000000
             0000000000000000 0000000000000000
             0000000000000000 0000000000000000 0000000000000000 0000000000000000",
            outcome(OutcomeResult::Refused(OutcomeCause::GuaranteeBroken)),
            &[6..8, 25..28, 29..32, 32..80],
            &[(8, 8), (16, 8)],
        ),
        vector(
            "Outcome superseded",
            frames,
            "53415731 0200 0000 11100f0e0d0c0b0a
             21201f1e1d1c1b1a 02000000 00000000
             0000000000000000 0000000000000000
             0000000000000000 0000000000000000 0000000000000000 0000000000000000",
            outcome(OutcomeResult::Superseded),
            &[6..8, 25..28, 28..80],
            &[(8, 8), (16, 8)],
        ),
        vector(
            "Outcome accepted",
            frames,
            "53415731 0200 0000 11100f0e0d0c0b0a
             21201f1e1d1c1b1a 04000000 00000000
             0000000000000000 0000000000000000
             0000000000000000 0000000000000000 0000000000000000 0000000000000000",
            outcome(OutcomeResult::Accepted),
            &[6..8, 25..28, 28..80],
            &[(8, 8), (16, 8)],
        ),
        vector(
            "Released",
            frames,
            "53415731 0300 0000 11100f0e0d0c0b0a
             34333231 03000000 8887868584838281
             0000000000000000 0000000000000000 0000000000000000
             0000000000000000 0000000000000000 0000000000000000",
            Checked::new(
                Application,
                Released {
                    serial,
                    source: SLOT_USE,
                },
            ),
            &[6..8, 21..24, 32..80],
            &[(8, 8), (16, 4)],
        ),
        vector(
            "Presented, shown",
            frames,
            "53415731 0400 0000 11100f0e0d0c0b0a
             21201f1e1d1c1b1a 01000000 00000000
             5857565554535251 6867666564636261
             0000000000000000 0000000000000000 0000000000000000 0000000000000000",
            presented(PresentedResult::Shown {
                time_usec: 0x5152_5354_5556_5758,
                refresh_count: 0x6162_6364_6566_6768,
            }),
            &[6..8, 25..28, 28..32, 48..80],
            &[(8, 8), (16, 8)],
        ),
        vector(
            "Presented, never shown",
            frames,
            "53415731 0400 0000 11100f0e0d0c0b0a
             21201f1e1d1c1b1a 02000000 03000000
             0000000000000000 0000000000000000
             0000000000000000 0000000000000000 0000000000000000 0000000000000000",
            presented(PresentedResult::NeverShown(NeverShownCause::NotShowable)),
            &[6..8, 25..28, 29..32, 32..80],
            &[(8, 8), (16, 8)],
        ),
        vector(
            "CreateRefused",
            (Application, App, false),
            "53415731 0300 0000 11100f0e0d0c0b0a
             6867666564636261 04000000
             00000000 00000000 00000000 00000000 00000000",
            Checked::new(
                Application,
                CreateRefused {
                    serial,
                    request: REQUEST,
                    cause: CreateRefusedCause::NoPixelPath,
                },
            ),
            &[6..8, 25..28, 28..48],
            &[(8, 8), (16, 8)],
        ),
    ]
}

fn vectors() -> Vec<Vector> {
    let mut all = control_vectors();
    all.extend(source_vectors());
    all.extend(event_vectors());
    all.extend(application_vectors());
    all
}

fn find(name: &str) -> Vector {
    vectors()
        .into_iter()
        .find(|vector| vector.name == name)
        .unwrap_or_else(|| panic!("no vector {name}"))
}

fn patched(bytes: &[u8], offset: usize, width: usize, value: u64) -> Vec<u8> {
    let mut bytes = bytes.to_vec();
    bytes[offset..offset + width].copy_from_slice(&value.to_le_bytes()[..width]);
    bytes
}

/// Every accepted record must encode to the bytes it came from.
fn decode_same(role: Role, family: Family, bytes: &[u8]) -> Result<Record, PixelRingError> {
    let record = Record::decode(role, family, bytes)?;
    assert_eq!(record.encode(), bytes, "{role:?} {family:?} {record:?}");
    Ok(record)
}

#[test]
fn hand_written_vectors_decode_and_encode_exactly() {
    for vector in vectors() {
        let decoded = Record::decode(vector.role, vector.family, &vector.bytes);
        assert_eq!(decoded, Ok(vector.record), "{}", vector.name);
        assert_eq!(vector.record.encode(), vector.bytes, "{}", vector.name);
    }
}

#[test]
fn every_other_length_is_refused() {
    for vector in vectors() {
        let bytes = &vector.bytes;
        let px = matches!(vector.family, Control | Source | Event);
        let mut others: Vec<Vec<u8>> = (0..bytes.len()).map(|n| bytes[..n].to_vec()).collect();
        others.push([&bytes[..], &[0]].concat());
        for mut other in others {
            let result = Record::decode(vector.role, vector.family, &other);
            assert!(result.is_err(), "{} at {}", vector.name, other.len());
            // Also when the length word agrees with the wrong size.
            if px && other.len() >= 4 {
                let total = (other.len() as u32).to_le_bytes();
                other[..4].copy_from_slice(&total);
                let result = Record::decode(vector.role, vector.family, &other);
                assert!(result.is_err(), "{} at {}", vector.name, other.len());
            }
        }
    }
}

#[test]
fn every_byte_that_must_be_zero_is_verified() {
    for vector in vectors() {
        for offset in vector.zero.iter().cloned().flatten() {
            assert_eq!(vector.bytes[offset], 0, "{} at {offset}", vector.name);
            for value in [1, 0x80, 0xff] {
                let bytes = patched(&vector.bytes, offset, 1, value);
                assert!(
                    Record::decode(vector.role, vector.family, &bytes).is_err(),
                    "{} accepts {value:#x} at {offset}",
                    vector.name
                );
            }
        }
    }
}

#[test]
fn every_nonzero_field_is_verified() {
    for vector in vectors() {
        // An application's ring ids: the identity, and the returned ring.
        let narrow = |offset| {
            vector.role == Application
                && match vector.family {
                    Control if vector.bytes[8] == 1 => offset == 80,
                    Control | Source | Event => offset == 40,
                    Frames | App | Family::Channel => false,
                }
        };
        for &(offset, width) in &vector.nonzero {
            let with = |value| {
                let bytes = patched(&vector.bytes, offset, width, value);
                decode_same(vector.role, vector.family, &bytes)
            };
            assert!(with(0).is_err(), "{} at {offset}", vector.name);
            assert!(with(1).is_ok(), "{} at {offset}", vector.name);
            if narrow(offset) {
                assert!(with(u64::from(u32::MAX)).is_ok(), "{}", vector.name);
                assert!(with(u64::from(u32::MAX) + 1).is_err(), "{}", vector.name);
            } else {
                assert!(with(u64::MAX).is_ok(), "{} at {offset}", vector.name);
            }
        }
    }
}

#[test]
fn magic_kind_and_total_are_exact() {
    for vector in vectors() {
        let refused = |bytes: &[u8]| Record::decode(vector.role, vector.family, bytes).is_err();
        let saw = matches!(vector.family, Frames | App);
        for offset in 0..8 {
            // The kind at 4 of a SAW1 record is checked below: the frames
            // kinds share one length, so another kind is another record.
            if saw && offset == 4 {
                continue;
            }
            for bit in 0..8 {
                let mut bytes = vector.bytes.clone();
                bytes[offset] ^= 1 << bit;
                assert!(refused(&bytes), "{} bit {bit} of {offset}", vector.name);
            }
        }
        let (offset, width, last) = match vector.family {
            Control | Event => (8, 8, 5),
            Source => (8, 8, 1),
            Frames => (4, 2, 4),
            App | Family::Channel => (4, 2, 3),
        };
        let original = u64::from(vector.bytes[offset]);
        // The last value would pass if the word were narrowed first.
        for kind in [0, last + 1, u64::MAX, 0x100 | original] {
            let bytes = patched(&vector.bytes, offset, width, kind);
            assert!(refused(&bytes), "{} as kind {kind}", vector.name);
        }
        if !saw {
            let wide = original | 1 << 32;
            assert!(refused(&patched(&vector.bytes, offset, width, wide)));
        }
    }
    for kind in [1, 2, 4, 5] {
        let bytes = patched(&find("CreateRefused").bytes, 4, 2, kind);
        assert!(Record::decode(Application, App, &bytes).is_err());
    }
}

#[test]
fn the_expected_role_and_family_are_enforced() {
    for vector in vectors() {
        for family in FAMILIES {
            for role in ROLES {
                let expected =
                    family == vector.family && (role == vector.role || vector.either_role);
                assert_eq!(
                    Record::decode(role, family, &vector.bytes).is_ok(),
                    expected,
                    "{} as {role:?} {family:?}",
                    vector.name
                );
            }
        }
    }
}

/// Reuse of returned memory is for applications only. In each pair the bytes
/// differ only in what the role allows.
#[test]
fn the_shell_has_no_memory_reuse() {
    let field = |role, family, bytes: &[u8]| {
        decode_same(role, family, bytes)
            .map(|_| ())
            .map_err(PixelRingError::field)
    };

    let shell_request = find("shell RingRequest").bytes;
    let mut named = patched(&shell_request, 80, 8, 7);
    named = patched(&named, 88, 8, 9);
    assert_eq!(field(Shell, Control, &shell_request), Ok(()));
    assert_eq!(field(Shell, Control, &named), Err("returned_ring"));
    let app_named = patched(&named, 48, 8, 0xa1);
    assert_eq!(field(Application, Control, &app_named), Ok(()));

    let granted = find("shell RingGranted, required guarantees").bytes;
    let granted = patched(&granted, 40, 8, 7);
    let reused = patched(&granted, 112, 8, 1);
    assert_eq!(field(Shell, Event, &granted), Ok(()));
    assert_eq!(field(Shell, Event, &reused), Err("reused"));
    assert_eq!(field(Application, Event, &granted), Ok(()));
    assert_eq!(field(Application, Event, &reused), Ok(()));

    let returned = find("app RingReturn").bytes;
    assert_eq!(field(Application, Control, &returned), Ok(()));
    assert_eq!(field(Shell, Control, &returned), Err("role"));
    let discarded = find("app RingDiscard").bytes;
    assert_eq!(field(Application, Control, &discarded), Ok(()));
    assert_eq!(field(Shell, Control, &discarded), Ok(()));

    let closed = find("app RingClosed").bytes;
    for reason in 1..=5 {
        let bytes = patched(&closed, 104, 8, reason);
        assert_eq!(field(Application, Event, &bytes), Ok(()));
        let shell = if reason == 1 { Err("reason") } else { Ok(()) };
        assert_eq!(field(Shell, Event, &bytes), shell);
    }
}

#[test]
fn bounded_values_are_checked_on_both_sides() {
    const BIG: u64 = 1 << 32;
    const MAX32: u64 = u32::MAX as u64;
    type Values = (&'static [u64], &'static [u64]);
    // Accepted values, then refused values.
    let slots: Values = (&[2, 3, 4], &[0, 1, 5, BIG + 2, u64::MAX]);
    let app_capacity: Values = (
        &[4, 8, 4_194_308, 33_177_596, 33_177_600],
        &[
            0,
            1,
            3,
            5,
            6,
            7,
            33_177_598,
            33_177_601,
            33_177_604,
            BIG + 4,
            u64::MAX - 3,
        ],
    );
    let shell_capacity: Values = (
        &[4, 4_194_300, 4_194_304],
        &[0, 2, 4_194_302, 4_194_305, 4_194_308, 33_177_600, BIG + 4],
    );
    let format: Values = (&[1, 2], &[0, 3, BIG + 1]);
    let five: Values = (&[1, 2, 3, 4, 5], &[0, 6, BIG + 1]);
    let five32: Values = (&[1, 2, 3, 4, 5], &[0, 6, MAX32]);
    let slot: Values = (&[0, 1, 2, 3], &[4, BIG, u64::MAX]);
    let slot32: Values = (&[0, 1, 2, 3], &[4, MAX32]);
    let generation: Values = (&[2, 4, u64::MAX - 1], &[0, 1, 3, u64::MAX]);
    let extent: Values = (&[1, MAX32], &[0, BIG, BIG + 1, u64::MAX]);
    let guarantees: Values = (
        &[15, 31],
        &[0, 7, 11, 13, 14, 16, 30, 32, 47, 63, BIG + 15, 1 << 63 | 15],
    );
    let any: Values = (&[0, 1, u64::MAX], &[]);
    let any32: Values = (&[0, 1, MAX32], &[]);
    let no_cause: Values = (&[0], &[1, 5, MAX32]);

    let app_request = "app RingRequest naming returned memory";
    let app_granted = "app RingGranted, reused, all guarantees";
    let shell_granted = "shell RingGranted, required guarantees";
    // Vector, offset, width, values, the field that a refusal names.
    let rows: &[(&str, usize, usize, Values, &str)] = &[
        (app_request, 48, 8, (&[1, u64::MAX], &[0]), "target"),
        ("shell RingRequest", 48, 8, (&[0], &[1, u64::MAX]), "target"),
        (app_request, 56, 8, slots, "slots"),
        (app_request, 64, 8, app_capacity, "capacity"),
        ("shell RingRequest", 64, 8, shell_capacity, "capacity"),
        (app_request, 72, 8, format, "format"),
        (app_request, 80, 8, (&[1, MAX32], &[0, BIG]), "ring_id"),
        (
            app_request,
            88,
            8,
            (&[1, u64::MAX], &[0]),
            "ring_generation",
        ),
        ("shell Offer", 64, 8, slot, "slot"),
        ("shell Offer", 72, 8, generation, "slot_generation"),
        ("shell Offer", 136, 8, extent, "width"),
        ("shell Offer", 144, 8, extent, "height"),
        ("app RingSource", 56, 8, slots, "slots"),
        ("app RingSource", 64, 8, app_capacity, "capacity"),
        ("shell RingSource", 64, 8, shell_capacity, "capacity"),
        (app_granted, 72, 8, slots, "slots"),
        (app_granted, 80, 8, app_capacity, "capacity"),
        (shell_granted, 80, 8, shell_capacity, "capacity"),
        (app_granted, 88, 8, format, "format"),
        (app_granted, 96, 8, guarantees, "guarantees"),
        (app_granted, 112, 8, (&[0, 1], &[2, BIG, BIG + 1]), "reused"),
        ("app RingRefused after a grant", 104, 8, five, "reason"),
        ("app RingClosed", 104, 8, five, "reason"),
        ("shell SlotReleased", 72, 8, slot, "slot"),
        ("shell SlotReleased", 80, 8, generation, "slot_generation"),
        (
            "shell SlotReleased",
            104,
            8,
            (&[1, 65_535], &[0, 65_536, BIG + 1]),
            "reason",
        ),
        (
            "shell SlotReleased",
            112,
            8,
            (&[0, 1], &[2, BIG + 1]),
            "changed_generation",
        ),
        ("FrameOffer", 32, 4, any32, "damage"),
        ("FrameOffer", 36, 4, any32, "damage"),
        ("FrameOffer", 40, 4, any32, "damage"),
        ("FrameOffer", 44, 4, any32, "damage"),
        ("FrameOffer", 52, 4, slot32, "slot"),
        ("FrameOffer", 56, 8, generation, "slot_generation"),
        ("Released", 20, 4, slot32, "slot"),
        ("Released", 24, 8, generation, "slot_generation"),
        ("Outcome accepted", 24, 4, (&[2, 4], &[0, 1, 5]), "result"),
        ("Outcome accepted", 24, 4, (&[], &[3]), "cause"),
        ("Outcome accepted", 28, 4, no_cause, "cause"),
        ("Outcome superseded", 28, 4, no_cause, "cause"),
        ("Outcome refused", 28, 4, five32, "cause"),
        ("Presented, shown", 24, 4, (&[1], &[0, 3, 4]), "result"),
        ("Presented, shown", 28, 4, no_cause, "cause"),
        ("Presented, shown", 32, 8, any, "time"),
        ("Presented, shown", 40, 8, any, "refresh"),
        (
            "Presented, never shown",
            28,
            4,
            (&[1, 2, 3], &[0, 4]),
            "cause",
        ),
        ("CreateRefused", 24, 4, five32, "cause"),
    ];
    for &(name, offset, width, (accepted, refused), field) in rows {
        let vector = find(name);
        for &value in accepted {
            let bytes = patched(&vector.bytes, offset, width, value);
            let result = decode_same(vector.role, vector.family, &bytes);
            assert!(result.is_ok(), "{name} {field} {value}: {result:?}");
        }
        for &value in refused {
            let bytes = patched(&vector.bytes, offset, width, value);
            match Record::decode(vector.role, vector.family, &bytes) {
                Ok(_) => panic!("{name} accepts {field} {value}"),
                Err(error) => assert_eq!(error.field(), field, "{name} {value}"),
            }
        }
    }
    // A zero release reason is valid only when the generation held.
    let released = patched(&find("shell SlotReleased").bytes, 104, 8, 0);
    assert!(decode_same(Shell, Event, &patched(&released, 112, 8, 0)).is_ok());
    // A shown frame may carry two zero counters.
    let shown = patched(&find("Presented, shown").bytes, 32, 8, 0);
    assert!(decode_same(Application, Frames, &patched(&shown, 40, 8, 0)).is_ok());
}

#[test]
fn construction_refuses_what_decoding_refuses() {
    let request = RingRequest {
        epochs: EPOCHS,
        request: REQUEST,
        target: 0xa1,
        geometry: APP_GEOMETRY,
        format: PixelFormat::Bgra,
        returned: None,
    };
    let error = |role, request| Checked::new(role, request).unwrap_err().field();
    let untargeted = RingRequest {
        target: 0,
        ..request
    };
    assert_eq!(error(Shell, request), "target");
    assert_eq!(error(Shell, untargeted), "capacity");
    assert_eq!(error(Application, untargeted), "target");
    // `Some` of two zero words would read back as `None`.
    let returned = Some(RingRef {
        id: 0,
        generation: 0,
    });
    let zero_pair = RingRequest {
        returned,
        ..request
    };
    assert_eq!(error(Application, zero_pair), "ring_id");

    let accepted = Outcome {
        serial: 1,
        frame: 1,
        result: OutcomeResult::Accepted,
    };
    assert_eq!(Checked::new(Shell, accepted).unwrap_err().field(), "role");
}

#[test]
fn window_names_read_first_digit_most_significant() {
    assert_eq!(window_target(b"00000000000000a1"), Ok(161));
    assert_eq!(window_target(b"a100000000000000"), Ok(0xa1 << 56));
    assert_eq!(
        window_target(b"0123456789abcdef"),
        Ok(0x0123_4567_89ab_cdef)
    );
    assert_eq!(window_target(b"ffffffffffffffff"), Ok(u64::MAX));
    for name in [
        b"0000000000000000",
        b"00000000000000A1",
        b"00000000000000g1",
        b" 0000000000000a1",
        b"+0000000000000a1",
        b"00000000000000:1",
        b"0000000000000/a1",
        b"0000000000000`a1",
    ] {
        assert!(window_target(name).is_err(), "{name:?}");
    }
}

#[test]
fn layout_matches_hand_computed_extents() {
    // Role, slots, capacity, slot extent, source bytes.
    for (role, slots, capacity, extent, source) in [
        (Application, 2, 4, 8192, 16_384),
        (Application, 2, 4092, 8192, 16_384),
        (Application, 3, 4096, 8192, 24_576),
        (Application, 4, 4100, 12_288, 49_152),
        // 1920x1080, then 3840x2160.
        (Application, 3, 8_294_400, 8_298_496, 24_895_488),
        (Application, 2, 33_177_600, 33_181_696, 66_363_392),
        (Application, 4, 33_177_600, 33_181_696, 132_726_784),
        (Shell, 2, 4_194_304, 4_198_400, 8_396_800),
        (Shell, 4, 4_194_300, 4_198_400, 16_793_600),
    ] {
        let layout = RingGeometry { slots, capacity }.layout(role).unwrap();
        assert_eq!(layout.slot_extent(), extent, "{slots} {capacity}");
        assert_eq!(layout.source_bytes(), source, "{slots} {capacity}");
        for slot in 0..slots {
            let offset = extent * u64::from(slot);
            assert_eq!(layout.slot_offset(slot), Ok(offset));
            assert_eq!(layout.pixel_offset(slot), Ok(offset + 4096));
        }
        assert!(layout.slot_offset(slots).is_err());
        assert!(layout.pixel_offset(u32::MAX).is_err());
    }
    for (role, slots, capacity) in [
        (Application, 0, 4096),
        (Application, 1, 4096),
        (Application, 5, 4096),
        (Application, 2, 0),
        (Application, 2, 4098),
        (Application, 2, 33_177_604),
        (Application, 2, u64::MAX - 3),
        (Shell, 2, 4_194_308),
    ] {
        let geometry = RingGeometry { slots, capacity };
        assert!(geometry.layout(role).is_err(), "{role:?} {geometry:?}");
    }
}

const ADMISSIBLE: FrameAdmission = FrameAdmission {
    capacity: 24_000,
    width: 100,
    height: 60,
    damage: Damage {
        x: 10,
        y: 20,
        width: 30,
        height: 40,
    },
    first_after_configure: false,
    previous_generation: 6,
    offered_generation: 8,
};

fn admit(frame: FrameAdmission) -> Result<u64, &'static str> {
    frame.image_bytes().map_err(PixelRingError::field)
}

#[test]
fn admission_checks_the_image_size() {
    assert_eq!(admit(ADMISSIBLE), Ok(24_000));
    // The last three products do not fit 32 bits; the first two of those
    // reach or pass 64 bits.
    for (capacity, width, height, refused) in [
        (23_996, 100, 60, "image_bytes"),
        (24_000, 101, 60, "image_bytes"),
        (24_000, 100, 61, "image_bytes"),
        (24_000, 0, 60, "width"),
        (24_000, 100, 0, "height"),
        (24_000, u32::MAX, u32::MAX, "image_bytes"),
        (24_000, 1 << 31, 1 << 31, "image_bytes"),
        (24_000, 1 << 30, 1, "image_bytes"),
    ] {
        let frame = FrameAdmission {
            capacity,
            width,
            height,
            ..ADMISSIBLE
        };
        assert_eq!(admit(frame), Err(refused), "{width}x{height}");
    }
}

#[test]
fn admission_checks_the_damage() {
    const BIG: u32 = u32::MAX;
    // x, y, width, height; valid later; valid first after a Configure.
    for (x, y, width, height, later, first) in [
        (0, 0, 100, 60, true, true),
        (0, 0, 99, 60, true, false),
        (0, 0, 100, 59, true, false),
        (1, 0, 99, 60, true, false),
        (70, 20, 30, 40, true, false),
        (71, 20, 30, 40, false, false),
        (70, 21, 30, 40, false, false),
        (0, 0, 101, 60, false, false),
        (0, 0, 100, 61, false, false),
        // Empty means no change, and must still lie within the image.
        (0, 0, 0, 0, true, false),
        (100, 60, 0, 0, true, false),
        (101, 0, 0, 0, false, false),
        (0, 61, 0, 0, false, false),
        // These sums wrap 32 bits into range.
        (BIG, 0, 2, 1, false, false),
        (0, BIG, 1, 2, false, false),
        (1, 1, BIG, 1, false, false),
        (1, 1, 1, BIG, false, false),
    ] {
        for (first_after_configure, valid) in [(false, later), (true, first)] {
            let frame = FrameAdmission {
                damage: Damage {
                    x,
                    y,
                    width,
                    height,
                },
                first_after_configure,
                ..ADMISSIBLE
            };
            let expected = if valid { Ok(24_000) } else { Err("damage") };
            assert_eq!(admit(frame), expected, "{frame:?}");
        }
    }
}

#[test]
fn admission_checks_the_slot_generation() {
    for (previous_generation, offered_generation, valid) in [
        (0, 2, true),
        (6, 8, true),
        (6, 100, true),
        (u64::MAX - 3, u64::MAX - 1, true),
        (0, 0, false),
        (0, 1, false),
        (6, 6, false),
        (6, 4, false),
        (6, 7, false),
        (6, 9, false),
        (u64::MAX - 1, 0, false),
        (u64::MAX - 1, 2, false),
        (u64::MAX - 1, u64::MAX, false),
    ] {
        let frame = FrameAdmission {
            previous_generation,
            offered_generation,
            ..ADMISSIBLE
        };
        let expected = if valid {
            Ok(24_000)
        } else {
            Err("slot_generation")
        };
        assert_eq!(admit(frame), expected, "{frame:?}");
    }
}

/// xorshift64*, seeded, so a failure repeats.
struct Random(u64);

fn valid<T>(record: Result<Checked<T>, PixelRingError>) -> Record
where
    Record: From<Checked<T>>,
{
    record.expect("generated record is valid").into()
}

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn below(&mut self, bound: usize) -> usize {
        (self.next() % bound as u64) as usize
    }

    /// Nonzero, of any magnitude.
    fn id(&mut self) -> u64 {
        let shift = self.below(64);
        (self.next() >> shift).max(1)
    }

    fn id32(&mut self) -> u32 {
        (self.id() as u32).max(1)
    }

    fn flag(&mut self) -> bool {
        self.next() >> 63 == 1
    }

    fn pick<T: Copy>(&mut self, values: &[T]) -> T {
        values[self.below(values.len())]
    }

    fn slot_generation(&mut self) -> u64 {
        (self.id() & !1).max(2)
    }

    fn geometry(&mut self, role: Role) -> RingGeometry {
        RingGeometry {
            slots: 2 + self.below(3) as u32,
            capacity: 4 * (1 + self.next() % (role.max_capacity() / 4)),
        }
    }

    fn slot_use(&mut self) -> SlotUse {
        SlotUse {
            ring: self.id32(),
            slot: self.below(4) as u32,
            generation: self.slot_generation(),
        }
    }

    /// One valid ring record of a random kind that `role` has.
    fn ring_record(&mut self, role: Role) -> (Family, Record) {
        let app = role == Application;
        let epochs = Epochs {
            connection_epoch: self.id(),
            content_grant_epoch: self.id(),
            channel_generation: self.id(),
        };
        let ring = RingRef {
            id: if app { self.id32().into() } else { self.id() },
            generation: self.id(),
        };
        let (sequence, request) = (self.id(), self.id());
        let geometry = self.geometry(role);
        let format = self.pick(&[PixelFormat::Bgra, PixelFormat::Bgrx]);
        match self.below(11) {
            0 => {
                let record = RingRequest {
                    epochs,
                    request,
                    target: if app { self.id() } else { 0 },
                    geometry,
                    format,
                    returned: (app && self.flag()).then_some(ring),
                };
                (Control, valid(Checked::new(role, record)))
            }
            1 => (
                Control,
                valid(Checked::new(role, RingMapped { epochs, ring })),
            ),
            2 if app => (
                Control,
                valid(Checked::new(role, RingReturn { epochs, ring })),
            ),
            2 | 3 => (
                Control,
                valid(Checked::new(role, RingDiscard { epochs, ring })),
            ),
            4 => {
                let record = RingSource {
                    epochs,
                    ring,
                    geometry,
                };
                (Source, valid(Checked::new(role, record)))
            }
            5 => {
                let record = RingGranted {
                    epochs,
                    ring,
                    sequence,
                    request,
                    geometry,
                    format,
                    reader_cannot_write: self.flag(),
                    reused: app && self.flag(),
                };
                (Event, valid(Checked::new(role, record)))
            }
            6 => {
                let record = RingReady {
                    epochs,
                    ring,
                    sequence,
                    request,
                };
                (Event, valid(Checked::new(role, record)))
            }
            7 => {
                let record = RingRefused {
                    epochs,
                    ring: self.flag().then_some(ring),
                    sequence,
                    request,
                    reason: self.pick(&[
                        RingRefusedReason::LimitReached,
                        RingRefusedReason::LimitPermanent,
                        RingRefusedReason::Deadline,
                        RingRefusedReason::Storage,
                        RingRefusedReason::Cancelled,
                    ]),
                };
                (Event, valid(Checked::new(role, record)))
            }
            9 if !app => {
                let record = ShellOffer {
                    epochs,
                    ring,
                    offer: self.id(),
                    slot: self.below(4) as u32,
                    slot_generation: self.slot_generation(),
                    resource: self.id(),
                    resource_generation: self.id(),
                    allocation: self.id(),
                    allocation_generation: self.id(),
                    output: self.id(),
                    output_generation: self.id(),
                    topology_generation: self.id(),
                    width: self.id32(),
                    height: self.id32(),
                };
                (Control, valid(Checked::new(role, record)))
            }
            10 if !app => {
                let reason = self.pick(&[0, 1, 5, u16::MAX]);
                let record = SlotReleased {
                    epochs,
                    ring,
                    sequence,
                    offer: self.id(),
                    slot: self.below(4) as u32,
                    slot_generation: self.slot_generation(),
                    resource: self.id(),
                    resource_generation: self.id(),
                    reason,
                    changed_generation: reason != 0 && self.flag(),
                };
                (Event, valid(Checked::new(role, record)))
            }
            _ => {
                let first = if app {
                    RingClosedReason::Returned
                } else {
                    RingClosedReason::Discarded
                };
                let record = RingClosed {
                    epochs,
                    ring,
                    sequence,
                    reason: self.pick(&[
                        first,
                        RingClosedReason::GrantEnded,
                        RingClosedReason::GuaranteeBroken,
                        RingClosedReason::Discarded,
                        RingClosedReason::Session,
                    ]),
                };
                (Event, valid(Checked::new(role, record)))
            }
        }
    }

    /// One valid record of a random application-only `SAW1` kind.
    fn application_record(&mut self) -> (Family, Record) {
        let (serial, frame, request) = (self.id(), self.id(), self.id());
        let source = self.slot_use();
        let new = Application;
        match self.below(5) {
            0 => {
                let record = FrameOffer {
                    frame,
                    configure: self.id(),
                    width: self.id32(),
                    height: self.id32(),
                    damage: Damage {
                        x: self.next() as u32,
                        y: self.next() as u32,
                        width: self.next() as u32,
                        height: self.next() as u32,
                    },
                    source,
                };
                (Frames, valid(Checked::new(new, record)))
            }
            1 => {
                let record = Outcome {
                    serial,
                    frame,
                    result: self.pick(&[
                        OutcomeResult::Superseded,
                        OutcomeResult::Accepted,
                        OutcomeResult::Refused(OutcomeCause::GenerationChanged),
                        OutcomeResult::Refused(OutcomeCause::PixelFormat),
                        OutcomeResult::Refused(OutcomeCause::Deadline),
                        OutcomeResult::Refused(OutcomeCause::Cancelled),
                        OutcomeResult::Refused(OutcomeCause::GuaranteeBroken),
                    ]),
                };
                (Frames, valid(Checked::new(new, record)))
            }
            2 => {
                let record = Released { serial, source };
                (Frames, valid(Checked::new(new, record)))
            }
            3 => {
                let shown = PresentedResult::Shown {
                    time_usec: self.next(),
                    refresh_count: self.next(),
                };
                let record = Presented {
                    serial,
                    frame,
                    result: self.pick(&[
                        shown,
                        PresentedResult::NeverShown(NeverShownCause::Withdrawn),
                        PresentedResult::NeverShown(NeverShownCause::EngineEnded),
                        PresentedResult::NeverShown(NeverShownCause::NotShowable),
                    ]),
                };
                (Frames, valid(Checked::new(new, record)))
            }
            _ => {
                let record = CreateRefused {
                    serial,
                    request,
                    cause: self.pick(&[
                        CreateRefusedCause::WindowLimit,
                        CreateRefusedCause::Budget,
                        CreateRefusedCause::NotPermitted,
                        CreateRefusedCause::NoPixelPath,
                        CreateRefusedCause::BudgetPermanent,
                    ]),
                };
                (App, valid(Checked::new(new, record)))
            }
        }
    }
}

#[test]
fn generated_records_round_trip() {
    let mut random = Random(0x7434_3434_0000_0001);
    for _ in 0..5_000 {
        for role in ROLES {
            let (family, record) = random.ring_record(role);
            assert_eq!(
                Record::decode(role, family, &record.encode()),
                Ok(record),
                "{role:?}"
            );
        }
        let (family, record) = random.application_record();
        assert_eq!(
            Record::decode(Application, family, &record.encode()),
            Ok(record)
        );
    }
}

#[test]
fn arbitrary_bytes_never_panic_and_accepted_bytes_are_canonical() {
    let mut random = Random(0x7434_3434_0000_0002);
    let vectors = vectors();
    let mut accepted = 0;
    for round in 0..100_000 {
        let vector = &vectors[random.below(vectors.len())];
        let mut bytes = vector.bytes.clone();
        if round % 4 == 0 {
            // Random bytes behind a good header, and sometimes no good length.
            let header = if matches!(vector.family, Frames | App) {
                8
            } else {
                16
            };
            for byte in &mut bytes[header..] {
                *byte = random.next() as u8;
            }
            if random.flag() {
                bytes.resize(random.below(200), random.next() as u8);
            }
        } else {
            for _ in 0..=random.below(3) {
                let offset = random.below(bytes.len());
                bytes[offset] = if random.flag() {
                    random.next() as u8
                } else {
                    random.pick(&[0, 1, 2, 3, 4, 5, 6, 0xff])
                };
            }
        }
        for role in ROLES {
            for family in FAMILIES {
                accepted += usize::from(decode_same(role, family, &bytes).is_ok());
            }
        }
    }
    // The loop is worth nothing if it only ever meets refusals.
    assert!(accepted > 10_000, "{accepted}");
}
