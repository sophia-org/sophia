//! Read the same pixel tables as the C SDK, directly from `spec/golden`.
//! Their digests are in `spec/SHA256SUMS`.
//!
//! A refused layout or admission row says `reject`. The result is compared as
//! it is: a success with zero bytes must not pass for a refusal.

use super::*;

const RECORDS: &str = include_str!("../../../../spec/golden/sophia-shared-pixel-memory-v1.tsv");
const LAYOUT: &str =
    include_str!("../../../../spec/golden/sophia-shared-pixel-memory-layout-v1.tsv");
const ADMISSION: &str =
    include_str!("../../../../spec/golden/sophia-shared-pixel-memory-admission-v1.tsv");

/// `None` where the table refuses, else a count above zero.
fn count(text: &str) -> Option<u64> {
    (text != "reject").then(|| {
        let count = number(text);
        assert_ne!(count, 0, "zero is not a refusal");
        count
    })
}

fn table_family(family: &str) -> Family {
    match family {
        "control" => Control,
        "source" => Source,
        "event" => Event,
        "frames" => Frames,
        "app" => App,
        "channel" => Family::Channel,
        other => panic!("family {other}"),
    }
}

#[test]
fn application_v2_matches_the_shared_corpus() {
    const RECORDS_V2: &str =
        include_str!("../../../../spec/golden/sophia-application-pixels-v2.tsv");
    let (mut accepted, mut refused) = (0, 0);
    for [name, who, family, verdict, hex, values] in rows(RECORDS_V2) {
        if family == "hello" {
            // The application client produces the Hello packet and checks these rows.
            continue;
        }
        let role = role(who);
        let family = table_family(family);
        let bytes = unhex(hex);
        let decoded = v2::Record::decode(role, family, &bytes);
        if verdict == "reject" {
            assert_eq!(values, "-", "{name}");
            assert!(decoded.is_err(), "{name}");
            refused += 1;
            continue;
        }
        assert_eq!(verdict, "ok", "{name}");
        assert_eq!(role, Application, "{name}");
        let decoded = decoded.unwrap_or_else(|error| panic!("{name}: {error:?}"));
        let mut fields: Vec<_> = values.split(',').map(number).collect();
        // Use v1's decimal field builder for the common fields. Only the
        // grant has a different body type. Restore its exact raw word.
        let grant = family == Event && fields[0] == 1;
        let mask = grant.then(|| std::mem::replace(&mut fields[11], 15));
        let common = build(role, family, &fields).unwrap();
        let expected = if let Record::RingGranted(g) = common {
            let g = v2::RingGranted {
                guarantees: mask.unwrap(),
                ..(*g).into()
            };
            v2::Checked::new(role, g).unwrap().encode()
        } else {
            let mut encoded = common.encode();
            if matches!(family, Control | Source | Event) {
                assert_eq!(encoded[7], b'1');
                encoded[7] = b'2';
            }
            encoded
        };
        assert_eq!(expected, bytes, "{name}");
        assert_eq!(decoded.encode(), bytes, "{name}");
        accepted += 1;
    }
    assert_eq!((accepted, refused), (49, 180));
}

#[test]
fn records_match_the_shared_corpus() {
    let (mut accepted, mut refused) = (0, 0);
    let mut mismatches = Vec::new();
    for [name, role_name, family, verdict, hex, values] in rows(RECORDS) {
        let role = role(role_name);
        let family = table_family(family);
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
    assert_eq!((accepted, refused), (254, 1501));
}

fn layout_mismatches(
    layout: impl Fn(RingGeometry, Role) -> Result<(u64, u64), PixelRingError>,
) -> Vec<String> {
    let (mut accepted, mut refused) = (0, 0);
    let mut mismatches = Vec::new();
    for [name, role_name, slots, capacity, extent, source] in rows(LAYOUT) {
        let expected = count(extent).map(|extent| (extent, count(source).expect("both or none")));
        if expected.is_some() {
            accepted += 1;
        } else {
            refused += 1;
            assert_eq!(source, "-", "{name}");
        }
        let Ok(slots) = u32::try_from(number(slots)) else {
            // A slot count beyond 32 bits cannot reach the layout.
            assert_eq!(expected, None, "{name}");
            continue;
        };
        let capacity = number(capacity);
        let got = layout(RingGeometry { slots, capacity }, role(role_name));
        if got.ok() != expected {
            mismatches.push(format!("{name}: expected {expected:?}, got {got:?}"));
        }
    }
    assert_eq!((accepted, refused), (17, 18));
    mismatches
}

fn layout(geometry: RingGeometry, role: Role) -> Result<(u64, u64), PixelRingError> {
    let layout = geometry.layout(role)?;
    Ok((layout.slot_extent(), layout.source_bytes()))
}

fn admission_mismatches(
    admit: impl Fn(FrameAdmission) -> Result<u64, PixelRingError>,
) -> Vec<String> {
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
        let expected = count(image_bytes);
        if expected.is_some() {
            accepted += 1;
        } else {
            refused += 1;
        }
        let got = admit(frame);
        if got.ok() != expected {
            mismatches.push(format!("{name}: expected {expected:?}, got {got:?}"));
        }
    }
    assert_eq!((accepted, refused), (19, 67));
    mismatches
}

#[test]
fn layouts_match_the_shared_corpus() {
    finish(layout_mismatches(layout));
}

#[test]
fn admissions_match_the_shared_corpus() {
    finish(admission_mismatches(|frame| frame.image_bytes()));
}

#[test]
fn a_success_with_zero_bytes_is_not_a_refusal() {
    let mismatches = admission_mismatches(|frame| Ok(frame.image_bytes().unwrap_or(0)));
    assert_eq!(mismatches.len(), 67);
    let mismatches = layout_mismatches(|geometry, role| layout(geometry, role).or(Ok((0, 0))));
    let refused = rows::<6>(LAYOUT)
        .into_iter()
        .filter(|row| row[4] == "reject" && number(row[2]) <= u32::MAX.into())
        .count();
    assert_eq!(mismatches.len(), refused);
}

#[test]
fn channel_encoder_requires_one_bounded_name() {
    let mut channel = Channel {
        serial: 1,
        epochs: Epochs {
            connection_epoch: 2,
            content_grant_epoch: 3,
            channel_generation: 4,
        },
        max_slot_bytes: 16,
        max_grant_bytes: 1024,
        max_width: 2,
        max_height: 2,
        max_slots: 3,
        hello_timeout_ms: 10,
        validation_timeout_ms: 15,
        endpoint_length: 64,
        endpoint: [b'x'; 64],
    };
    let bytes = Checked::new(Application, channel).unwrap().encode();
    assert_eq!(bytes.len(), 160);
    assert_eq!(&bytes[80..144], &[b'x'; 64]);
    assert!(Checked::new(Shell, channel).is_err());
    for n in [0, 63, 65, u32::MAX] {
        assert!(
            Checked::new(
                Application,
                Channel {
                    endpoint_length: n,
                    ..channel
                }
            )
            .is_err()
        );
    }
    for pos in 0..64 {
        for bad in [0, b'/', b' ', 0x80] {
            let mut changed = channel;
            changed.endpoint[pos] = bad;
            assert!(Checked::new(Application, changed).is_err());
        }
    }
    channel.endpoint.fill(0);
    for n in 1..=3 {
        channel.endpoint_length = n;
        channel.endpoint[n as usize - 1] = b'.';
        assert_eq!(Checked::new(Application, channel).is_ok(), n == 3);
    }
}

#[test]
fn every_valid_channel_record_needs_all_160_bytes() {
    let mut count = 0;
    for [name, role_name, family, verdict, hex, _] in rows(RECORDS) {
        if (family, verdict) != ("channel", "ok") {
            continue;
        }
        let bytes = unhex(hex);
        assert_eq!(bytes.len(), 160);
        for end in 0..160 {
            assert!(
                Record::decode(role(role_name), Family::Channel, &bytes[..end]).is_err(),
                "{name} at {end}"
            );
        }
        assert!(Record::decode(Shell, Family::Channel, &bytes).is_err());
        count += 1;
    }
    assert_eq!(count, 29);
}
