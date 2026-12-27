//! Reuse the frozen v1 reader. Check every inherited field and rule, even
//! those for which this smaller table has no separate negative example.
use super::*;
const SCHEMA: &str = include_str!("../../../../protocol/sophia-application-pixels-v2.kdl");
const VECTORS: &str = include_str!("../../../../protocol/golden/sophia-application-pixels-v2.tsv");

fn application(node: &mut KdlNode) -> bool {
    let kind = node.name().value();
    if (matches!(kind, "role" | "carrier") && name(node) == "shell")
        || (kind == "record" && text(node, "roles") == "shell")
    {
        return false;
    }
    match kind {
        "protocol" => {
            node[0] = "sophia_application_pixels_v2".into();
            node["version"] = 2.into();
        }
        "family" => {
            let magic = match name(node) {
                "control" => "PXC2",
                "source" => "PXF2",
                "event" => "PXE2",
                _ => "SAW1",
            };
            node["magic"] = magic.into();
        }
        "carrier" => match node.get("file").and_then(|v| v.as_string()) {
            Some("pixel-channel-v1") => node["file"] = "pixel-channel-v2".into(),
            Some("windows/<name>/pixel-ring-v1") => {
                node["file"] = "windows/<name>/pixel-ring-v2".into()
            }
            _ => {}
        },
        "field" if name(node) == "guarantees" => node["required-mask"] = 0.into(),
        "guarantee" => node["required"] = false.into(),
        _ => {}
    }
    if node.get("roles").is_some() {
        node["roles"] = "application".into();
    }
    if let Some(doc) = node.children_mut() {
        doc.nodes_mut().retain_mut(application);
        if doc.nodes().is_empty() {
            *node.children_mut() = None;
        }
    }
    true
}

fn without_hello(schema: &str) -> KdlDocument {
    let mut actual = KdlDocument::parse_v2(schema).unwrap();
    let nodes = actual.nodes_mut()[0]
        .children_mut()
        .as_mut()
        .unwrap()
        .nodes_mut();
    assert_eq!(nodes.remove(0).name().value(), "packet");
    actual.clear_format_recursive();
    actual
}

#[test]
fn only_the_named_changes_distinguish_the_application_schema() {
    let mut expected = KdlDocument::parse_v2(CONTRACT).unwrap();
    assert!(application(&mut expected.nodes_mut()[0]));
    expected.clear_format_recursive();
    assert_eq!(expected, without_hello(SCHEMA));
    assert_ne!(
        expected,
        without_hello(&SCHEMA.replace("required-mask=0", "required-mask=15"))
    );
    assert_ne!(expected, without_hello(&SCHEMA.replace("PXF2", "PXF1")));
}

fn hello(node: &KdlNode, row: &Row) -> Option<Vec<u64>> {
    if row.role != "application" || row.bytes.len() != 40 {
        return None;
    }
    let fields = children(node, "field");
    let mut values = vec![];
    let mut start = 0;
    for field in fields {
        let size = match text(field, "type") {
            "u16" => 2,
            "u32" => 4,
            "u64" => 8,
            _ => panic!("header field"),
        };
        assert_eq!(int(field, "offset"), Some(start as u64));
        let mut word = [0; 8];
        word[..size].copy_from_slice(&row.bytes[start..start + size]);
        let n = u64::from_le_bytes(word);
        if int(field, "value").is_some_and(|v| v != n) || (flag(field, "nonzero") && n == 0) {
            return None;
        }
        values.push(n);
        start += size;
    }
    assert_eq!(start, 40);
    Some(values)
}

#[test]
fn v2_packets_and_records_match_their_fields() {
    let doc = KdlDocument::parse_v2(SCHEMA).unwrap();
    let root = &doc.nodes()[0];
    let packet = children(root, "packet")[0];
    assert_eq!(name(packet), "Hello");
    for (key, value) in [
        ("family", "hello"),
        ("roles", "application"),
        ("writer", "client"),
        ("channel", "image"),
    ] {
        assert_eq!(text(packet, key), value);
    }
    assert_eq!(int(packet, "size"), Some(40));
    assert_eq!(int(packet, "rights"), Some(0));
    let records = records(root);
    let mut masks = BTreeSet::new();
    let mut bad = BTreeSet::new();
    let mut kinds = BTreeSet::new();
    let mut inputs = BTreeSet::new();
    let mut names = BTreeSet::new();
    let mut accepted = 0;
    let table = rows(VECTORS);
    for row in &table {
        assert!(names.insert(row.name));
        assert!(inputs.insert((row.role, row.family, &row.bytes)));
        let values = if row.family == "hello" {
            hello(packet, row)
        } else {
            let record = accept(&records, row.role, row.family, &row.bytes);
            if row.role == "application"
                && row.family == "event"
                && row.bytes.len() == 120
                && &row.bytes[4..8] == b"PXE2"
                && row.bytes[8..16] == 1u64.to_le_bytes()
            {
                let bits = u64::from_le_bytes(row.bytes[96..104].try_into().unwrap());
                if record.is_some() {
                    masks.insert(bits);
                } else {
                    bad.insert(bits);
                }
            }
            record.map(|r| {
                kinds.insert(r.name);
                let mut words = Vec::new();
                if !r.ring_framing {
                    words.push(r.kind);
                }
                for field in &r.fields {
                    if field.name == "reserved" && !r.ring_framing {
                        continue;
                    }
                    for part in row.bytes[field.at..field.at + field.size].chunks(8) {
                        let mut word = [0; 8];
                        word[..part.len()].copy_from_slice(part);
                        words.push(u64::from_le_bytes(word));
                    }
                }
                words
            })
        };
        assert_eq!(values.is_some(), row.accepted, "{}", row.name);
        assert_eq!(values.unwrap_or_default(), row.values, "{}", row.name);
        accepted += usize::from(row.accepted);
    }
    assert_eq!(kinds.len(), records.len());
    assert_eq!(masks, (0..32).collect());
    assert_eq!(
        bad,
        (5..64).flat_map(|i| [1u64 << i, (1u64 << i) | 7]).collect()
    );
    assert_eq!((accepted, table.len()), (50, 245));
}
