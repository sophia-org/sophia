//! Draft shell revision 20: every row of the pinned selection and Limits
//! tables, then refusals the tables do not list. The C SDK runs the same cases
//! in `src/tests/shell_r20_test.c`.
#![cfg(feature = "experimental-shell-r20")]
use sophia_shell_protocol::shell_files::*;
use sophia_shell_protocol::shell_r20::*;
use sophia_shell_protocol::{
    ContentGrant, ContentLimits, ShellV1ClientHello, ShellV1ServerWelcome,
};

const H: usize = SHELL_FILE_HEADER_BYTES;
const BOTH: u64 = TARGET_POINTER | CONTENT_OVERLAY;
const HEADER: ShellFileHeader = ShellFileHeader {
    kind: ShellFileKind::Limits,
    connection_epoch: 7,
    submission_id: 0,
    sequence: 0,
};
const GRANTED: [u32; 13] = [
    296, 2048, 128, 1, 1, 1, 0, 256, 60000, 1, 1024, 1_048_576, 5000,
];
const DENIED: [u32; 13] = [296, 2048, 128, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];

fn base() -> ContentLimits {
    let mut base = ContentLimits::prototype(ContentGrant {
        connection_epoch: 7,
        content_grant_epoch: 8,
    });
    base.limits_generation = 9;
    base
}

fn put(bytes: &mut [u8], at: usize, value: u32, size: usize) {
    bytes[at..at + size].copy_from_slice(&value.to_le_bytes()[..size]);
}

/// One table row, from its size column on, over a valid revision 19 record.
fn row(v: &[u32; 13]) -> Vec<u8> {
    let mut bytes = encode_shell_file_limits(HEADER, base()).unwrap();
    assert_eq!(bytes.len(), H + 264);
    bytes.resize(H + 300, 0);
    let at = [
        (196, 4),
        (136, 4),
        (264, 2),
        (266, 2),
        (268, 2),
        (270, 2),
        (272, 4),
        (276, 4),
        (280, 4),
        (284, 4),
        (288, 4),
        (292, 4),
    ];
    for ((at, size), value) in at.into_iter().zip(&v[1..]) {
        put(&mut bytes, H + at, *value, size);
    }
    put(&mut bytes, 0, H as u32 + v[0], 4);
    bytes.truncate(H + v[0] as usize);
    bytes
}

fn hex(text: &str) -> u64 {
    u64::from_str_radix(text.trim_start_matches("0x"), 16).unwrap()
}

#[test]
fn every_limits_row() {
    let (mut rows, mut accepted) = (0, 0);
    for line in include_str!("../../../spec/golden/sophia-shell-r20-limits.tsv").lines() {
        if line.starts_with('#') {
            continue;
        }
        let f: Vec<_> = line.split('\t').collect();
        assert_eq!(f.len(), 16, "{line}");
        rows += 1;
        let (extensions, accept) = (hex(f[1]), f[15] == "accept");
        assert!(accept || f[15] == "close", "{line}");
        let v: [u32; 13] = std::array::from_fn(|i| f[i + 2].parse().unwrap());
        let bytes = row(&v);
        let decoded = Limits::decode(&bytes, extensions);
        assert_eq!(decoded.is_ok(), accept, "{line}");
        if let Ok(limits) = decoded {
            accepted += 1;
            assert_eq!(limits.base.max_popout_extent_px, v[1]);
            assert_eq!(limits.base.max_candidate_targets, v[2]);
            assert_eq!(limits.encode(HEADER, extensions).unwrap(), bytes);
        }
        // The encoder refuses the same values, where the struct can hold them.
        if v[0] == 296 && v[6] == 0 && v[3..6].iter().all(|granted| *granted <= 1) {
            let mut base = base();
            base.max_popout_extent_px = v[1];
            base.max_candidate_targets = v[2];
            let limits = Limits {
                base,
                hover_granted: v[3] == 1,
                press_granted: v[4] == 1,
                drag_granted: v[5] == 1,
                drag_axis_steps: v[7],
                drag_max_rate_millihz: v[8],
                max_overlays: v[9],
                max_overlay_extent_px: v[10],
                max_overlay_bytes: v[11],
                overlay_lifetime_ms: v[12],
            };
            assert_eq!(limits.encode(HEADER, extensions).is_ok(), accept, "{line}");
        }
    }
    assert_eq!((rows, accepted), (37, 11));
}

fn hello(minimum_revision: u16, maximum_revision: u16, required: u64) -> ShellV1ClientHello {
    ShellV1ClientHello {
        minimum_revision,
        maximum_revision,
        required_capabilities: required,
    }
}

fn reply(selected_revision: u16, capabilities: u64, limits_published: bool) -> ShellFileNegotiated {
    ShellFileNegotiated {
        welcome: ShellV1ServerWelcome {
            selected_revision,
            connection_epoch: 7,
            capabilities,
            max_descriptors: 16,
            max_label_bytes: 128,
            max_pending_activations: 16,
        },
        limits_published,
    }
}

#[test]
fn every_selection_row() {
    let (mut offers, mut replies) = (0, 0);
    for line in include_str!("../../../spec/golden/sophia-shell-r20-selection.tsv").lines() {
        let f: Vec<_> = line.split('\t').collect();
        match f[0] {
            "offer" => {
                offers += 1;
                let offer = hello(f[2].parse().unwrap(), f[3].parse().unwrap(), hex(f[4]));
                let expected = f[6].strip_prefix("welcome:20:").map(hex);
                assert!(expected.is_some() || f[6] == "end-attach", "{line}");
                assert_eq!(select(offer, hex(f[5])), expected, "{line}");
            }
            "reply" => {
                replies += 1;
                let offer = hello(20, 20, hex(f[2]));
                let (revision, capabilities) = (f[3].parse().unwrap(), hex(f[4]));
                assert!(f[5] == "accept" || f[5] == "close", "{line}");
                assert_eq!(
                    accepts(offer, &reply(revision, capabilities, true)),
                    f[5] == "accept",
                    "{line}"
                );
                assert!(!accepts(offer, &reply(revision, capabilities, false)));
            }
            _ => assert!(line.starts_with('#'), "{line}"),
        }
    }
    assert_eq!((offers, replies), (18, 11));
}

#[test]
fn only_the_four_offers_exist() {
    assert_eq!(offer(1 << 32), None);
    for extensions in [0, TARGET_POINTER, CONTENT_OVERLAY, BOTH] {
        let offer = offer(extensions).unwrap();
        assert_eq!(select(offer, BOTH), Some(0x3004_0783 | extensions));
    }
    // A client never accepts an answer to an offer it could not have made.
    let wrong = hello(19, 20, BASE | BOTH);
    assert!(!accepts(wrong, &reply(20, BASE | BOTH | 2, true)));
    assert_eq!(select(offer(0).unwrap(), 1 << 32), None);
}

#[test]
fn granted_values_arrive_unchanged() {
    let limits = Limits::decode(&row(&GRANTED), BOTH).unwrap();
    let mut base = base();
    base.max_popout_extent_px = 2048;
    base.max_candidate_targets = 128;
    assert_eq!(
        limits,
        Limits {
            base,
            hover_granted: true,
            press_granted: true,
            drag_granted: true,
            drag_axis_steps: 256,
            drag_max_rate_millihz: 60_000,
            max_overlays: 1,
            max_overlay_extent_px: 1024,
            max_overlay_bytes: 1_048_576,
            overlay_lifetime_ms: 5000,
        }
    );
}

#[test]
fn malformed_bytes_are_refused() {
    let bytes = row(&GRANTED);
    // Offset in the body, width, value, accepted.
    for (at, size, value, accept) in [
        (272, 4, 15, false),
        (272, 4, 16, true),
        (272, 4, 4096, true),
        (272, 4, 4097, false),
        (276, 4, 999, false),
        (276, 4, 1000, true),
        (276, 4, 1001, false),
        (276, 4, 60_500, false),
        (276, 4, 240_000, true),
        (276, 4, 241_000, false),
        (284, 4, 1, true),
        (288, 4, 1, true),
        (260, 4, 1, false),
        (264, 2, 2, false),
        (266, 2, 2, false),
        (268, 2, 2, false),
        (270, 2, 1, false),
        (228, 4, 2001, false),
        (24, 4, 0, false),
        (0, 4, 0, false),
        (168, 4, 2, false),
    ] {
        let mut changed = bytes.clone();
        put(&mut changed, H + at, value, size);
        assert_eq!(
            Limits::decode(&changed, BOTH).is_ok(),
            accept,
            "{at} = {value}"
        );
    }
    // Every length but the right one, with and without a matching length field.
    for length in (0..=H + 300).filter(|n| *n != LIMITS_BYTES) {
        let mut changed = bytes.clone();
        changed.resize(length, 0);
        assert!(Limits::decode(&changed, BOTH).is_err());
        if length >= 4 {
            put(&mut changed, 0, length as u32, 4);
            assert!(Limits::decode(&changed, BOTH).is_err());
        }
        let mut changed = bytes.clone();
        put(&mut changed, 0, length as u32, 4);
        assert!(Limits::decode(&changed, BOTH).is_err());
    }
    // The header: version, kind, epoch, submission and sequence.
    for (at, size, value) in [(4, 2, 2), (6, 2, 2), (8, 4, 0), (16, 4, 2), (24, 4, 2)] {
        let mut changed = bytes.clone();
        put(&mut changed, at, value, size);
        assert!(Limits::decode(&changed, BOTH).is_err(), "header {at}");
    }
    // With no extension, every byte after the old body is zero.
    let denied = row(&DENIED);
    assert!(Limits::decode(&denied, 0).is_ok());
    for at in 264..296 {
        let mut changed = denied.clone();
        changed[H + at] = 1;
        assert!(Limits::decode(&changed, 0).is_err(), "byte {at}");
    }
    assert!(Limits::decode(&denied, 1 << 32).is_err());
}

#[test]
fn neither_revision_reads_the_others_record() {
    assert!(decode_shell_file_limits(&row(&DENIED)).is_err());
    assert_eq!(
        encode_shell_file_record_at_revision(HEADER, &[], 20),
        Err(ShellFileCodecError::Version)
    );
    let old = encode_shell_file_limits(HEADER, base()).unwrap();
    assert!(decode_shell_file_limits(&old).is_ok());
    assert!(Limits::decode(&old, 0).is_err());
    for (at, value) in [(136, 65), (196, 1025)] {
        let mut raised = old.clone();
        put(&mut raised, H + at, value, 4);
        assert!(decode_shell_file_limits(&raised).is_err());
    }
}

/// `validate` takes the raised ceilings and nothing else that revision 19
/// refuses. The revision 19 check stays as it was.
#[test]
fn validate_raises_two_ceilings_only() {
    let offered = Limits::decode(&row(&GRANTED), BOTH).unwrap();
    assert_eq!(offered.validate(), Ok(()));
    assert!(offered.base.validate().is_err());
    let edits: [fn(&mut Limits); 7] = [
        |v| v.base.max_candidate_targets = 129,
        |v| v.base.max_popout_extent_px = 2049,
        |v| v.base.max_panel_extent = 513,
        |v| v.base.max_width_px = 0,
        |v| v.base.grant.connection_epoch = 0,
        |v| v.drag_axis_steps = 15,
        |v| v.max_overlays = 2,
    ];
    for (at, edit) in edits.into_iter().enumerate() {
        let mut changed = offered.clone();
        edit(&mut changed);
        assert!(changed.validate().is_err(), "edit {at}");
    }
    for (targets, popout, accept) in [(64, 1024, true), (65, 1024, false), (64, 1025, false)] {
        let mut old = base();
        old.max_candidate_targets = targets;
        old.max_popout_extent_px = popout;
        assert_eq!(old.validate().is_ok(), accept);
    }
}
