//! Draft shell revision 22 selection and Limits, with the first Linux host's
//! choices. The C SDK runs the same table, whose bytes neither codec wrote.
#![cfg(feature = "experimental-shell-r22")]
use sophia_shell_protocol::shell_files::*;
use sophia_shell_protocol::shell_r22::selection::*;
use sophia_shell_protocol::{ShellV1ClientHello, ShellV1ServerWelcome};

const TABLE: &str = include_str!("fixtures/shell_r22_selection.tsv");
const HEADER: ShellFileHeader = ShellFileHeader {
    kind: ShellFileKind::Limits,
    connection_epoch: 7,
    submission_id: 0,
    sequence: 0,
};

fn rows(kind: &str) -> impl Iterator<Item = Vec<&'static str>> {
    let kind = kind.to_owned();
    TABLE
        .lines()
        .map(|line| line.split('\t').collect::<Vec<_>>())
        .filter(move |fields| fields[0] == kind)
}

fn mask(text: &str) -> u64 {
    u64::from_str_radix(text.strip_prefix("0x").unwrap(), 16).unwrap()
}

fn bytes(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&text[at..at + 2], 16).unwrap())
        .collect()
}

fn accepted(text: &str) -> bool {
    assert!(matches!(text, "accept" | "close"), "{text}");
    text == "accept"
}

fn file(name: &str) -> Vec<u8> {
    bytes(rows("limits").find(|f| f[1] == name).unwrap()[5])
}

#[test]
fn every_offer_row() {
    let (mut count, mut welcomed) = (0, 0);
    for f in rows("offer") {
        let hello = ShellV1ClientHello {
            minimum_revision: f[3].parse().unwrap(),
            maximum_revision: f[4].parse().unwrap(),
            required_capabilities: mask(f[5]),
        };
        let expected = f[7].strip_prefix("welcome:22:").map(mask);
        assert!(expected.is_some() || f[7] == "end-attach", "{}", f[1]);
        assert_eq!(select(hello, mask(f[6])), expected, "{}", f[1]);
        // The client can make exactly the offers that some host accepts.
        let ours = [0, TARGET_POINTER].map(|e| offer(e).unwrap());
        assert_eq!(
            ours.contains(&hello),
            select(hello, TARGET_POINTER).is_some(),
            "{}",
            f[1]
        );
        count += 1;
        welcomed += usize::from(expected.is_some());
    }
    assert_eq!((count, welcomed), (25, 3));
}

#[test]
fn every_reply_row() {
    let (mut count, mut taken) = (0, 0);
    for f in rows("reply") {
        let hello = offer(mask(f[3]) & !BASE).unwrap();
        assert_eq!(hello.required_capabilities, mask(f[3]));
        let reply = ShellFileNegotiated {
            welcome: ShellV1ServerWelcome {
                selected_revision: f[4].parse().unwrap(),
                connection_epoch: 7,
                capabilities: mask(f[5]),
                max_descriptors: 16,
                max_label_bytes: 128,
                max_pending_activations: 16,
            },
            limits_published: f[6] == "1",
        };
        assert_eq!(accepts(hello, &reply), accepted(f[7]), "{}", f[1]);
        count += 1;
        taken += usize::from(f[7] == "accept");
    }
    assert_eq!((count, taken), (12, 2));
}

#[test]
fn every_limits_row() {
    let (mut count, mut taken) = (0, 0);
    for f in rows("limits") {
        let (extensions, file) = (mask(f[3]), bytes(f[5]));
        let decoded = Limits::decode(&file, extensions);
        assert_eq!(decoded.is_ok(), accepted(f[4]), "{} {decoded:?}", f[1]);
        if let Ok(limits) = decoded {
            assert_eq!(limits.encode(HEADER, extensions).unwrap(), file, "{}", f[1]);
            taken += 1;
        }
        count += 1;
    }
    assert_eq!((count, taken), (49, 7));
}

#[test]
fn no_other_extension_can_be_named() {
    let (file, limits) = (
        file("two-sources"),
        Limits::decode(&file("two-sources"), 0).unwrap(),
    );
    assert_eq!(limits.max_bar_sources, 2);
    for bit in (0..64).filter(|bit| *bit != 30) {
        let other = 1 << bit;
        assert_eq!(offer(other), None, "bit {bit}");
        assert_eq!(select(offer(0).unwrap(), other), None, "bit {bit}");
        assert!(Limits::decode(&file, other).is_err(), "bit {bit}");
        assert!(limits.encode(HEADER, other).is_err(), "bit {bit}");
    }
}

#[test]
fn the_encoder_refuses_what_the_decoder_does() {
    let good = Limits::decode(&file("pointer-granted"), TARGET_POINTER).unwrap();
    assert!(good.encode(HEADER, 0).is_err());
    let edits: [fn(&mut Limits); 7] = [
        |v| v.max_bar_sources = 0,
        |v| v.max_bar_sources = 4,
        |v| v.base.max_overlays = 1,
        |v| v.base.base.max_panels_per_output = 0,
        |v| v.base.base.max_panels_per_output = 2,
        |v| v.base.base.max_candidate_targets = 129,
        |v| v.base.base.grant.connection_epoch = 6,
    ];
    for (at, edit) in edits.into_iter().enumerate() {
        let mut limits = good.clone();
        edit(&mut limits);
        assert!(limits.encode(HEADER, TARGET_POINTER).is_err(), "edit {at}");
    }
}

#[test]
fn any_changed_byte_after_revision_20_is_refused_or_kept() {
    let good = file("two-sources");
    for at in 328..360 {
        for bit in 0..8 {
            let mut changed = good.clone();
            changed[at] ^= 1 << bit;
            // 2 becomes 3 by its lowest bit. Nothing else is another valid file.
            let valid = (at, bit) == (344, 0);
            assert_eq!(Limits::decode(&changed, 0).is_ok(), valid, "{at} {bit}");
        }
    }
    for length in 0..good.len() {
        assert!(Limits::decode(&good[..length], 0).is_err(), "{length}");
    }
}

#[test]
fn neither_revision_reads_the_others_limits() {
    use sophia_shell_protocol::shell_r20;
    let ours = file("two-sources");
    assert!(shell_r20::Limits::decode(&ours, 0).is_err());
    let old = Limits::decode(&ours, 0)
        .unwrap()
        .base
        .encode(HEADER, 0)
        .unwrap();
    assert!(shell_r20::Limits::decode(&old, 0).is_ok());
    assert!(Limits::decode(&old, 0).is_err());
}
