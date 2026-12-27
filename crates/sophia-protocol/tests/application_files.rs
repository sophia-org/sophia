//! The draft application records three ways: the KDL, the literal rows and the
//! codec must give the same verdict on every row.
use kdl::{KdlDocument, KdlNode};
use sophia_protocol::application_files::*;

const SCHEMA: &str = include_str!("../../../protocol/sophia-application-files-v1.kdl");
const PIXEL: &str = include_str!("../../../protocol/sophia-shared-pixel-memory-v1.kdl");
const TABLE: &str = include_str!("../../../protocol/golden/sophia-application-files-v1.tsv");
const PIXEL_TABLE: &str =
    include_str!("../../../protocol/golden/sophia-shared-pixel-memory-v1.tsv");

struct Row {
    name: &'static str,
    file: &'static str,
    writer: &'static str,
    ok: bool,
    bytes: Vec<u8>,
}

fn unhex(text: &str) -> Vec<u8> {
    let digits = if text == "-" { "" } else { text };
    (0..digits.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&digits[at..at + 2], 16).unwrap())
        .collect()
}

fn rows() -> Vec<Row> {
    TABLE
        .lines()
        .filter(|line| !line.starts_with('#'))
        .map(|line| {
            let [name, file, writer, verdict, hex] = line.split('\t').collect::<Vec<_>>()[..]
            else {
                panic!("{line}")
            };
            assert!(matches!(verdict, "ok" | "reject"), "{line}");
            Row {
                name,
                file,
                writer,
                ok: verdict == "ok",
                bytes: unhex(hex),
            }
        })
        .collect()
}

/// The record's bytes again, or `None` where the codec refuses them.
fn codec(row: &Row) -> Option<Vec<u8>> {
    let bytes = &row.bytes[..];
    let again = match (row.file, row.writer) {
        ("app-v1", "client") => AppRequest::decode(bytes).ok()?.encode(),
        ("app-v1", "session") => AppReply::decode(bytes).ok()?.encode(),
        ("events", "client") => WindowAck::decode(bytes).ok()?.encode(),
        ("events", "session") => WindowEvent::decode(bytes).ok()?.encode(),
        other => panic!("{other:?}"),
    };
    Some(again.expect("a decoded record encodes").to_vec())
}

fn text<'a>(node: &'a KdlNode, key: &str) -> Option<&'a str> {
    node.get(key).and_then(|value| value.as_string())
}

fn number(node: &KdlNode, key: &str) -> Option<i128> {
    node.get(key).and_then(|value| value.as_integer())
}

fn size(field: &KdlNode) -> usize {
    match text(field, "type").unwrap() {
        "u8" => 1,
        "u16" => 2,
        "u32" | "i32" => 4,
        "u64" => 8,
        _ => number(field, "size").unwrap() as usize,
    }
}

/// Whether `bytes` keep the one rule that `field` states.
fn keeps(field: &KdlNode, bytes: &[u8]) -> bool {
    let at = number(field, "offset").unwrap() as usize;
    let part = &bytes[at..at + size(field)];
    match text(field, "type").unwrap() {
        "ascii" => part == text(field, "value").unwrap().as_bytes(),
        "bytes" => part.iter().all(|b| *b == 0),
        "window-name" => {
            part.iter().all(|b| b"0123456789abcdef".contains(b)) && part.iter().any(|b| *b != b'0')
        }
        _ => {
            let value = part.iter().rev().fold(0, |n, b| n << 8 | i128::from(*b));
            number(field, "value").is_none_or(|fixed| value == fixed)
                && number(field, "min").is_none_or(|min| value >= min)
                && number(field, "max").is_none_or(|max| value <= max)
                && number(field, "mask").is_none_or(|mask| value & !mask == 0)
                && !(field.get("nonzero").is_some() && value == 0)
        }
    }
}

fn is_flags(field: &KdlNode) -> bool {
    field.entries()[0].value().as_string() == Some("flags")
}

struct Schema {
    header: Vec<KdlNode>,
    records: Vec<KdlNode>,
}

fn fields(node: &KdlNode) -> Vec<KdlNode> {
    node.children().unwrap().nodes().to_vec()
}

fn schema() -> Schema {
    let doc = KdlDocument::parse_v2(SCHEMA).unwrap();
    let root = doc.nodes()[0].clone();
    assert_eq!(text(&root, "status"), Some("draft"));
    let (header, records): (Vec<_>, Vec<_>) = fields(&root)
        .into_iter()
        .partition(|node| node.name().value() == "header");
    Schema {
        header: fields(&header[0]),
        records,
    }
}

impl Schema {
    /// The rules that a row must keep, or `None` if it selects no record.
    fn rules(&self, row: &Row) -> Option<Vec<(String, KdlNode)>> {
        if row.bytes.len() < 6 {
            return None;
        }
        let kind = i128::from(u16::from_le_bytes([row.bytes[4], row.bytes[5]]));
        let record = self.records.iter().find(|record| {
            text(record, "file") == Some(row.file)
                && text(record, "writer") == Some(row.writer)
                && number(record, "kind") == Some(kind)
                && [("body", 34), ("state", 35)].iter().all(|(key, at)| {
                    number(record, key).is_none_or(|fixed| {
                        row.bytes.get(*at).copied().map(i128::from) == Some(fixed)
                    })
                })
        })?;
        if number(record, "size") != Some(row.bytes.len() as i128) {
            return None;
        }
        let name = record.entries()[0].value().as_string().unwrap();
        let named = |owner: &str, field: &KdlNode| {
            let field_name = field.entries()[0].value().as_string().unwrap();
            (format!("{owner}.{field_name}"), field.clone())
        };
        let own_flags = fields(record).iter().any(is_flags);
        Some(
            (self.header.iter())
                .filter(|field| !(own_flags && is_flags(field)))
                .map(|field| named("header", field))
                .chain(fields(record).iter().map(|field| named(name, field)))
                .collect(),
        )
    }

    fn accepts(&self, row: &Row, without: Option<&str>) -> bool {
        self.rules(row).is_some_and(|rules| {
            rules
                .iter()
                .filter(|(name, _)| Some(name.as_str()) != without)
                .all(|(_, field)| keeps(field, &row.bytes))
        })
    }
}

#[test]
fn schema_rows_and_codec_agree_on_every_row() {
    let schema = schema();
    for row in rows() {
        assert_eq!(schema.accepts(&row, None), row.ok, "schema: {}", row.name);
        let again = codec(&row);
        assert_eq!(again.is_some(), row.ok, "codec: {}", row.name);
        if let Some(again) = again {
            assert_eq!(again, row.bytes, "{}", row.name);
        }
    }
}

/// The control: without any one stated rule, some row changes its verdict.
#[test]
fn every_stated_rule_has_a_row_that_breaks_only_it() {
    let (schema, rows) = (schema(), rows());
    for record in &schema.records {
        let owner = record.entries()[0].value().as_string().unwrap();
        for field in fields(record).iter().chain(&schema.header) {
            let free = ["value", "min", "max", "mask", "nonzero"]
                .iter()
                .all(|rule| field.get(*rule).is_none())
                && text(field, "type") != Some("window-name");
            if free {
                continue;
            }
            let name = field.entries()[0].value().as_string().unwrap();
            let owner = if schema.header.contains(field) {
                "header"
            } else {
                owner
            };
            let rule = format!("{owner}.{name}");
            assert!(
                rows.iter()
                    .any(|row| !row.ok && schema.accepts(row, Some(&rule))),
                "no row breaks only {rule}"
            );
        }
    }
}

#[test]
fn records_fill_their_size_without_gap_or_overlap() {
    let schema = schema();
    for record in &schema.records {
        let mut at = 8;
        for field in fields(record).into_iter().filter(|field| !is_flags(field)) {
            assert_eq!(number(&field, "offset"), Some(at), "{field}");
            at += size(&field) as i128;
        }
        assert_eq!(number(record, "size"), Some(at));
        assert_eq!(at as usize, APPLICATION_RECORD_BYTES);
    }
}

/// The pixel contract owns the Refused record, and both SDKs read it from there.
#[test]
fn refused_is_the_record_of_the_pixel_contract() {
    let doc = KdlDocument::parse_v2(PIXEL).unwrap();
    let theirs = fields(&doc.nodes()[0])
        .into_iter()
        .find(|node| {
            let name = node.entries().first().and_then(|e| e.value().as_string());
            node.name().value() == "record" && name == Some("CreateRefused")
        })
        .unwrap();
    let ours = schema()
        .records
        .into_iter()
        .find(|node| node.entries()[0].value().as_string() == Some("Refused"))
        .unwrap();
    for key in ["kind", "size"] {
        assert_eq!(number(&ours, key), number(&theirs, key));
    }
    let shape = |node: &KdlNode| {
        fields(node)
            .iter()
            .map(|field| {
                let name = field.entries()[0].value().as_string().unwrap().to_owned();
                let kind = text(field, "type").unwrap().to_owned();
                let rules = ["offset", "size", "min", "max", "value"].map(|k| number(field, k));
                (name, kind, rules, field.get("nonzero").is_some())
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(shape(&ours), shape(&theirs));

    // Its literal rows too, in both directions.
    let mut seen = [0, 0];
    for line in PIXEL_TABLE.lines().filter(|line| !line.starts_with('#')) {
        let columns: Vec<_> = line.split('\t').collect();
        // The connection decides the role; the record does not state it.
        if columns[1..3] != ["app", "app"] {
            continue;
        }
        let bytes = unhex(columns[4]);
        let ok = columns[3] == "ok";
        let read = AppReply::decode(&bytes)
            .ok()
            .filter(|reply| matches!(reply, AppReply::Refused { .. }));
        assert_eq!(read.is_some(), ok, "{}", columns[0]);
        if let Some(reply) = read {
            assert_eq!(reply.encode().unwrap()[..], bytes[..], "{}", columns[0]);
        }
        seen[usize::from(ok)] += 1;
    }
    assert!(seen.iter().all(|count| *count > 0), "{seen:?}");
}

#[test]
fn encoders_refuse_zero_identities_and_names_come_from_nonzero_numbers() {
    let window = WindowName::from_raw(0xa1b2c).unwrap();
    assert_eq!(window.as_bytes(), b"00000000000a1b2c");
    assert_eq!(WindowName::from_raw(0), None);
    let zero = AppRequest::Create {
        request: 0,
        width: 1,
        height: 1,
    };
    assert!(zero.encode().is_err());
    assert!(WindowAck { serial: 0 }.encode().is_err());
    let created = AppReply::Created {
        serial: 1,
        request: 0,
        window,
    };
    assert!(created.encode().is_err());
    let flat = WindowEvent::Configure {
        serial: 1,
        time: 0,
        width: 0,
        height: 1,
        scale: 120,
    };
    assert!(flat.encode().is_err());
    let key = |lease, code, pressed, repeat| WindowEvent::Input {
        serial: 1,
        lease,
        time: 0,
        input: WindowInput::Key {
            code,
            pressed,
            repeat,
            modifiers: WindowModifiers::default(),
        },
    };
    assert!(key(1, 767, true, true).encode().is_ok());
    assert!(key(0, 767, true, true).encode().is_err());
    assert!(key(1, 768, true, true).encode().is_err());
    assert!(key(1, 767, false, true).encode().is_err());
    assert_eq!(WindowModifiers::new(0x80), None);
}
