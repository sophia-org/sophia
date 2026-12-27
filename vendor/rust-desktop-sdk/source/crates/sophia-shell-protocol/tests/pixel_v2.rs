//! Application pixels v2. Shape only. Admission belongs to each caller.
use sophia_shell_protocol::pixel_ring::{
    Checked, Family, Record,
    Role::{Application, Shell},
    v2,
};

fn grant(mask: u64, version: u8) -> Vec<u8> {
    // Distinct values for the identity, sequence and request.
    let mut bytes = b"\x78\0\0\0PXE".to_vec();
    bytes.push(version);
    for word in [1, 101, 102, 103, 37, 31, 9, 7, 2, 1_710_720, 1, mask, 0, 0] {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    bytes
}

#[test]
fn assigned_bits_remain_distinct_even_when_none_are_set() {
    for mask in 0..32 {
        let bytes = grant(mask, b'2');
        let v1 = grant(mask, b'1');
        let v2::Record::RingGranted(g) =
            v2::Record::decode(Application, Family::Event, &bytes).unwrap()
        else {
            panic!()
        };
        assert_eq!(g.guarantees, mask);
        assert_eq!(g.encode(), bytes);
        assert!(v2::Checked::new(Shell, *g).is_err());
        assert!(Checked::new(Application, *g).is_err());
        assert!(Record::decode(Application, Family::Event, &bytes).is_err());
        assert!(v2::Record::decode(Application, Family::Event, &v1).is_err());
        let old = Record::decode(Application, Family::Event, &v1);
        assert_eq!(old.is_ok(), matches!(mask, 15 | 31));
        if let Ok(Record::RingGranted(old)) = old {
            assert!(v2::Checked::new(Application, *old).is_err());
            assert_eq!(old.encode(), v1);
        }
    }
}

#[test]
fn each_unknown_bit_is_refused_in_both_directions() {
    let v2::Record::RingGranted(g) =
        v2::Record::decode(Application, Family::Event, &grant(7, b'2')).unwrap()
    else {
        panic!()
    };
    for bit in 5..64 {
        for low in [0, 7] {
            let guarantees = low | (1u64 << bit);
            let bytes = grant(guarantees, b'2');
            assert!(v2::Record::decode(Application, Family::Event, &bytes).is_err());
            assert!(v2::Checked::new(Application, v2::RingGranted { guarantees, ..*g }).is_err());
        }
    }
}

#[test]
fn application_only_and_no_implicit_version_switch() {
    for line in include_str!("../../../spec/golden/sophia-shared-pixel-memory-v1.tsv").lines() {
        if line.starts_with('#') || line.is_empty() {
            continue;
        }
        let mut fields = line.split('\t');
        let name = fields.next().unwrap();
        let role = fields.next().unwrap();
        let family = match fields.next().unwrap() {
            "control" => Family::Control,
            "source" => Family::Source,
            "event" => Family::Event,
            "frames" => Family::Frames,
            "app" => Family::App,
            "channel" => Family::Channel,
            _ => panic!(),
        };
        if fields.next() != Some("ok") {
            continue;
        }
        let hex = fields.next().unwrap();
        let mut bytes: Vec<_> = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect();
        if matches!(family, Family::Control | Family::Event | Family::Source) {
            assert!(
                v2::Record::decode(Application, family, &bytes).is_err(),
                "{name}"
            );
            bytes[7] = b'2';
            assert!(
                Record::decode(Application, family, &bytes).is_err(),
                "{name}"
            );
        }
        assert!(v2::Record::decode(Shell, family, &bytes).is_err(), "{name}");
        if role == "app" {
            let rec = v2::Record::decode(Application, family, &bytes).unwrap();
            assert_eq!(rec.encode(), bytes, "{name}");
        }
    }
}
