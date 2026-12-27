//! The shared pixel memory layout against its golden tables. Contract
//! and vector checks only: Sophia has no codec for these records yet, and
//! nothing negotiates them.
//!
//! The header of `protocol/golden/sophia-shared-pixel-memory-v1.tsv` says how
//! the rows are derived. This test derives them again from their names, and refuses a table
//! that lost the witness of a rule.
use kdl::{KdlDocument, KdlNode};
use std::collections::{BTreeMap, BTreeSet};

const CONTRACT: &str = include_str!("../../../protocol/sophia-shared-pixel-memory-v1.kdl");
const RECORDS: &str = include_str!("../../../protocol/golden/sophia-shared-pixel-memory-v1.tsv");
const LAYOUT: &str =
    include_str!("../../../protocol/golden/sophia-shared-pixel-memory-layout-v1.tsv");
const ADMISSION: &str =
    include_str!("../../../protocol/golden/sophia-shared-pixel-memory-admission-v1.tsv");

fn text<'a>(node: &'a KdlNode, key: &str) -> &'a str {
    node.get(key).unwrap().as_string().unwrap()
}

fn name(node: &KdlNode) -> &str {
    node.get(0).unwrap().as_string().unwrap()
}

fn int(node: &KdlNode, key: &str) -> Option<u64> {
    node.get(key)
        .map(|value| value.as_integer().unwrap().try_into().unwrap())
}

fn flag(node: &KdlNode, key: &str) -> bool {
    node.get(key).is_some_and(|value| value.as_bool().unwrap())
}

fn children<'a>(node: &'a KdlNode, kind: &str) -> Vec<&'a KdlNode> {
    node.children().map_or(Vec::new(), |doc| {
        doc.nodes()
            .iter()
            .filter(|child| child.name().value() == kind)
            .collect()
    })
}

fn full_role(role: &str) -> &str {
    if role == "app" { "application" } else { role }
}

/// One scalar field, or one run of bytes, at its offset in the record.
struct Field<'a> {
    name: &'a str,
    at: usize,
    size: usize,
    node: &'a KdlNode,
    /// The field that refers to the row this one came from.
    parent: Option<&'a KdlNode>,
    /// The bytes of an optional row.
    optional: Option<(usize, usize)>,
}

impl<'a> Field<'a> {
    fn value(&self, bytes: &[u8]) -> u64 {
        if self.size > 8 {
            // Only names and runs that must be zero are longer than a word.
            return bytes[self.at..self.at + self.size]
                .iter()
                .fold(0, |any, byte| any | u64::from(*byte));
        }
        let mut word = [0; 8];
        word[..self.size].copy_from_slice(&bytes[self.at..self.at + self.size]);
        u64::from_le_bytes(word)
    }

    /// Every rule that holds for this role and these bytes.
    fn rules(&self, record: &Record<'a>, role: &str, bytes: &[u8]) -> Vec<&'a KdlNode> {
        let mut rules = vec![self.node];
        for node in [Some(self.node), self.parent].into_iter().flatten() {
            rules.extend(
                children(node, "role")
                    .into_iter()
                    .filter(|rule| name(rule) == role),
            );
        }
        rules.extend(children(self.node, "when").into_iter().filter(|rule| {
            let other = record.field(name(rule));
            i128::from(other.value(bytes)) == rule.get(1).unwrap().as_integer().unwrap()
        }));
        rules
    }

    /// The length that this name has in these bytes, if the field is a name.
    fn name_length(&self, record: &Record<'a>, bytes: &[u8]) -> Option<usize> {
        self.node.get("length")?;
        Some(record.field(text(self.node, "length")).value(bytes) as usize)
    }

    /// The name uses only its characters, is no path, and zeros follow it.
    fn valid_name(&self, length: usize, bytes: &[u8]) -> bool {
        let allowed = |byte: u8| {
            text(self.node, "chars")
                .split(' ')
                .any(|part| match part.as_bytes() {
                    [one] => byte == *one,
                    [low, b'-', high] => (*low..=*high).contains(&byte),
                    other => panic!("unaccounted characters {other:?}"),
                })
        };
        let run = &bytes[self.at..self.at + self.size];
        run.split_at_checked(length).is_some_and(|(name, rest)| {
            name.iter().all(|byte| allowed(*byte))
                && !matches!(name, b"." | b"..")
                && rest.iter().all(|byte| *byte == 0)
        })
    }

    fn valid(&self, record: &Record<'a>, role: &str, bytes: &[u8]) -> bool {
        if let Some(length) = self.name_length(record, bytes)
            && !self.valid_name(length, bytes)
        {
            return false;
        }
        let value = self.value(bytes);
        let absent = self
            .optional
            .is_some_and(|(at, size)| bytes[at..at + size].iter().all(|byte| *byte == 0));
        self.rules(record, role, bytes).into_iter().all(|rule| {
            if absent {
                return int(rule, "value").is_none_or(|wanted| wanted == 0);
            }
            int(rule, "value").is_none_or(|wanted| value == wanted)
                && (!flag(rule, "nonzero") || value != 0)
                && (!flag(rule, "even") || value.is_multiple_of(2))
                && int(rule, "min").is_none_or(|min| value >= min)
                && int(rule, "max").is_none_or(|max| value <= max)
                && int(rule, "multiple-of").is_none_or(|unit| value.is_multiple_of(unit))
                && int(rule, "mask").is_none_or(|mask| value & !mask == 0)
                && int(rule, "required-mask").is_none_or(|mask| value & mask == mask)
        })
    }
}

struct Record<'a> {
    name: &'a str,
    family: &'a str,
    kind: u64,
    size: usize,
    roles: Vec<&'a str>,
    ring_framing: bool,
    magic: &'a [u8],
    fields: Vec<Field<'a>>,
}

impl<'a> Record<'a> {
    fn field(&self, name: &str) -> &Field<'a> {
        self.fields
            .iter()
            .find(|field| field.name == name)
            .unwrap_or_else(|| panic!("{} has no {name}", self.name))
    }
}

/// Reads every record, and requires its fields to cover it without a gap.
fn records(root: &KdlNode) -> Vec<Record<'_>> {
    let rows: BTreeMap<_, _> = children(root, "row")
        .into_iter()
        .map(|row| (name(row), row))
        .collect();
    let width = |field: &KdlNode| match text(field, "type") {
        "u16" => 2,
        "u32" => 4,
        "u64" => 8,
        "bytes" | "name" => int(field, "size").unwrap() as usize,
        other => panic!("unaccounted field type {other}"),
    };
    let offset = |field: &KdlNode| int(field, "offset").unwrap() as usize;
    let families = children(root, "family");
    children(root, "record")
        .into_iter()
        .map(|node| {
            let family = families
                .iter()
                .find(|family| name(family) == text(node, "family"))
                .unwrap();
            let mut end = 8;
            let mut fields = Vec::new();
            for field in children(node, "field") {
                assert_eq!(offset(field), end, "{} {}", name(node), name(field));
                let Some(row) = rows.get(text(field, "type")) else {
                    let size = width(field);
                    fields.push(Field {
                        name: name(field),
                        at: end,
                        size,
                        node: field,
                        parent: None,
                        optional: None,
                    });
                    end += size;
                    continue;
                };
                let (start, row_size) = (end, int(row, "size").unwrap() as usize);
                for part in children(row, "field") {
                    assert_eq!(start + offset(part), end, "{} {}", name(row), name(part));
                    let size = width(part);
                    fields.push(Field {
                        name: name(part),
                        at: end,
                        size,
                        node: part,
                        parent: Some(field),
                        optional: flag(field, "optional").then_some((start, row_size)),
                    });
                    end += size;
                }
                assert_eq!(end - start, row_size, "{}", name(row));
            }
            let size = int(node, "size").unwrap() as usize;
            assert_eq!(end, size, "{}", name(node));
            Record {
                name: name(node),
                family: name(family),
                kind: int(node, "kind").unwrap(),
                size,
                roles: text(node, "roles").split(' ').collect(),
                ring_framing: text(family, "framing") == "ring",
                magic: text(family, "magic").as_bytes(),
                fields,
            }
        })
        .collect()
}

/// The record that these bytes hold, if every rule of the contract is met.
fn accept<'r, 'a>(
    records: &'r [Record<'a>],
    role: &str,
    family: &str,
    bytes: &[u8],
) -> Option<&'r Record<'a>> {
    let candidate = records.iter().find(|record| {
        if record.family != family || record.size != bytes.len() {
            return false;
        }
        if record.ring_framing {
            bytes[..4] == (record.size as u32).to_le_bytes()
                && &bytes[4..8] == record.magic
                && bytes[8..16] == record.kind.to_le_bytes()
        } else {
            &bytes[..4] == record.magic
                && bytes[4..6] == (record.kind as u16).to_le_bytes()
                && bytes[6..8] == [0, 0]
        }
    })?;
    (candidate.roles.contains(&role)
        && candidate
            .fields
            .iter()
            .all(|field| field.valid(candidate, role, bytes)))
    .then_some(candidate)
}

struct Row<'t> {
    name: &'t str,
    role: &'t str,
    family: &'t str,
    accepted: bool,
    bytes: Vec<u8>,
    values: Vec<u64>,
}

fn columns<const N: usize>(table: &str) -> Vec<[&str; N]> {
    table
        .lines()
        .filter(|line| !line.starts_with('#'))
        .map(|line| {
            let fields: Vec<_> = line.split('\t').collect();
            fields.try_into().expect("column count")
        })
        .collect()
}

fn rows(table: &str) -> Vec<Row<'_>> {
    columns(table)
        .into_iter()
        .map(|[name, role, family, verdict, hex, values]| {
            assert!(hex.is_ascii() && hex.len().is_multiple_of(2), "{name}");
            assert!(matches!(verdict, "ok" | "reject"), "{name}");
            Row {
                name,
                role: full_role(role),
                family,
                accepted: verdict == "ok",
                bytes: (0..hex.len())
                    .step_by(2)
                    .map(|at| u8::from_str_radix(&hex[at..at + 2], 16).unwrap())
                    .collect(),
                values: values
                    .split(',')
                    .filter(|value| *value != "-")
                    .map(|value| value.parse().unwrap())
                    .collect(),
            }
        })
        .collect()
}

/// One edit `OFFSET.WIDTH=VALUE` from a derived row's name.
fn edit(text: &str) -> Option<(usize, usize, u64)> {
    let (place, value) = text.split_once('=')?;
    let (at, width) = place.split_once('.')?;
    Some((at.parse().ok()?, width.parse().ok()?, value.parse().ok()?))
}

/// What the table must witness, each with the rows that do.
fn witnesses<'t>(records: &[Record], table: &[Row<'t>]) -> BTreeMap<String, BTreeSet<&'t str>> {
    let mut found: BTreeMap<String, BTreeSet<&str>> = BTreeMap::new();
    let literals: BTreeMap<_, _> = table
        .iter()
        .filter(|row| !row.name.contains('/'))
        .map(|row| (row.name, row))
        .collect();
    // Refused rows that differ from an accepted literal by one edit.
    let single: Vec<_> = table
        .iter()
        .filter(|row| !row.accepted)
        .filter_map(|row| {
            let (base, change) = row.name.split_once('/')?;
            let base = literals.get(base)?;
            let record = accept(records, base.role, base.family, &base.bytes)?;
            Some((row.name, *base, record, edit(change)?))
        })
        .collect();
    for record in records {
        let accepted: Vec<_> = table
            .iter()
            .filter(|row| {
                accept(records, row.role, row.family, &row.bytes)
                    .is_some_and(|found| std::ptr::eq(found, record))
            })
            .collect();
        let changes = || {
            single
                .iter()
                .filter(|(_, _, changed, _)| std::ptr::eq(*changed, record))
        };
        let mut note = |rule: String, rows: BTreeSet<&'t str>| {
            found.insert(format!("{} {rule}", record.name), rows);
        };

        // Rule 1. Each byte that must be zero is set alone.
        let mut must_be_zero: BTreeMap<String, (&KdlNode, &Field)> = BTreeMap::new();
        for field in &record.fields {
            let mut rules = vec![field.node];
            rules.extend(children(field.node, "when"));
            for node in [Some(field.node), field.parent].into_iter().flatten() {
                rules.extend(children(node, "role"));
            }
            for (index, rule) in rules.into_iter().enumerate() {
                if int(rule, "value") == Some(0) {
                    must_be_zero.insert(format!("{} rule {index}", field.name), (rule, field));
                }
            }
        }
        for (label, (rule, field)) in must_be_zero {
            for at in field.at..field.at + field.size {
                let rows = changes()
                    .filter(|(_, base, _, change)| {
                        (change.0, change.1) == (at, 1)
                            && field
                                .rules(record, base.role, &base.bytes)
                                .iter()
                                .any(|active| std::ptr::eq(*active, rule))
                    })
                    .map(|(name, ..)| *name)
                    .collect();
                note(format!("{label}: byte {at} zero"), rows);
            }
        }
        if !record.ring_framing {
            for at in [6, 7] {
                let rows = changes()
                    .filter(|(.., change)| (change.0, change.1) == (at, 1))
                    .map(|(name, ..)| *name)
                    .collect();
                note(format!("flags: byte {at} zero"), rows);
            }
        }

        // Rule 7. Each byte of a name is checked, and each byte after one.
        for field in &record.fields {
            if field.node.get("length").is_none() {
                continue;
            }
            for (at, inside) in (0..field.size).flat_map(|at| [(at, true), (at, false)]) {
                if !inside && at == 0 {
                    continue; // A name is never empty.
                }
                let rows = changes()
                    .filter(|(_, base, _, change)| {
                        let length = field.name_length(record, &base.bytes).unwrap();
                        (change.0, change.1) == (field.at + at, 1) && (at < length) == inside
                    })
                    .map(|(name, ..)| *name)
                    .collect();
                let place = if inside { "in" } else { "after" };
                note(format!("{}: byte {at} {place} the name", field.name), rows);
            }
        }

        // Rule 2. In one accepted row of each role no two words are equal.
        for role in &record.roles {
            let rows = accepted
                .iter()
                .filter(|row| row.role == *role)
                .filter(|row| {
                    let words: Vec<_> = record
                        .fields
                        .iter()
                        .filter(|field| {
                            field.name != "kind"
                                && !field
                                    .rules(record, role, &row.bytes)
                                    .iter()
                                    .any(|rule| int(rule, "value") == Some(0))
                        })
                        .map(|field| field.value(&row.bytes))
                        .collect();
                    let distinct: BTreeSet<_> = words.iter().collect();
                    distinct.len() == words.len() && !words.contains(&0)
                })
                .map(|row| row.name)
                .collect();
            note(format!("{role}: words distinct"), rows);
        }

        // Rule 3. A valid value with one bit more, which a narrow read loses.
        let mut narrow: Vec<(&str, usize, usize, u64)> = Vec::new();
        if record.ring_framing {
            narrow.push(("total_bytes", 0, 4, record.size as u64));
        } else {
            narrow.push(("kind", 4, 2, record.kind));
        }
        for field in record.fields.iter().filter(|field| field.size <= 8) {
            let bounds = [Some(field.node), field.parent].into_iter().flatten();
            let highest = bounds
                .flat_map(|node| std::iter::once(node).chain(children(node, "role")))
                .filter(|rule| rule.name().value() != "role" || record.roles.contains(&name(rule)))
                .chain(children(field.node, "when"))
                .filter_map(|rule| {
                    int(rule, "max")
                        .or(int(rule, "mask"))
                        .or(int(rule, "value").filter(|value| *value != 0))
                })
                .max();
            if let Some(highest) = highest {
                narrow.push((field.name, field.at, field.size, highest));
            }
        }
        for (label, at, size, highest) in narrow {
            for bits in [8, 16, 32] {
                if bits >= size * 8 || highest >> bits != 0 {
                    continue;
                }
                let rows = changes()
                    .filter(|(_, base, _, change)| {
                        let mut kept = base.bytes.clone();
                        let low = (change.2 & ((1 << bits) - 1)).to_le_bytes();
                        kept[at..at + size].copy_from_slice(&low[..size]);
                        (change.0, change.1) == (at, size)
                            && change.2 >> bits == 1
                            && accept(records, base.role, base.family, &kept).is_some()
                    })
                    .map(|(name, ..)| *name)
                    .collect();
                note(format!("{label}: read as {bits} bits"), rows);
            }
        }

        // Rule 4, in part. Zero is refused where a field must not be zero.
        for field in &record.fields {
            if flag(field.node, "nonzero") {
                let rows = changes()
                    .filter(|(.., change)| *change == (field.at, field.size, 0))
                    .map(|(name, ..)| *name)
                    .collect();
                note(format!("{}: zero refused", field.name), rows);
            }
        }

        // Rule 5. Half of a field that must not be zero is enough.
        for role in &record.roles {
            for field in &record.fields {
                let halves = |row: &Row| {
                    let rules = field.rules(record, role, &row.bytes);
                    if row.role != *role || !rules.iter().any(|rule| flag(rule, "nonzero")) {
                        return (false, false);
                    }
                    let top = rules
                        .iter()
                        .filter_map(|rule| int(rule, "max"))
                        .min()
                        .unwrap_or(u64::MAX >> (64 - 8 * field.size));
                    let half = (64 - top.leading_zeros()) / 2;
                    let value = field.value(&row.bytes);
                    let low = value & ((1 << half) - 1);
                    (value != 0 && value == low, value != 0 && low == 0)
                };
                let needed = [Some(field.node), field.parent]
                    .into_iter()
                    .flatten()
                    .flat_map(|node| std::iter::once(node).chain(children(node, "role")))
                    .filter(|rule| rule.name().value() != "role" || name(rule) == *role)
                    .fold((false, false), |(nonzero, zero), rule| {
                        (
                            nonzero || flag(rule, "nonzero"),
                            zero || int(rule, "value") == Some(0),
                        )
                    });
                if needed != (true, false) {
                    continue;
                }
                let pick = |low: bool| {
                    accepted
                        .iter()
                        .filter(|row| if low { halves(row).0 } else { halves(row).1 })
                        .map(|row| row.name)
                        .collect()
                };
                note(format!("{role} {}: low half only", field.name), pick(true));
                note(
                    format!("{role} {}: high half only", field.name),
                    pick(false),
                );
            }
        }
    }
    found
}

fn unmet(records: &[Record], table: &[Row]) -> Vec<String> {
    witnesses(records, table)
        .into_iter()
        .filter(|(_, rows)| rows.is_empty())
        .map(|(rule, _)| rule)
        .collect()
}

#[test]
fn contract_is_frozen_and_claims_no_allocation() {
    let doc = KdlDocument::parse_v2(CONTRACT).unwrap();
    let root = &doc.nodes()[0];
    assert_eq!(text(root, "status"), "frozen");
    assert!(root.get("shell-revision").is_none());
    assert!(root.get("capability-bit").is_none());
    let records = records(root);
    assert_eq!(records.len(), 19);
    let kinds: BTreeSet<_> = records.iter().map(|r| (r.family, r.kind)).collect();
    assert_eq!(kinds.len(), 19);
    assert_eq!(names(root), NAMES);
    // Each list of codes is the exact range that its field allows.
    for (record, field, list) in [
        ("RingRequest", "format", "format"),
        ("RingGranted", "format", "format"),
        ("RingRefused", "reason", "refused-reason"),
        ("RingClosed", "reason", "closed-reason"),
        ("Outcome", "result", "outcome-result"),
        ("Outcome", "cause", "outcome-cause"),
        ("Presented", "result", "presented-result"),
        ("Presented", "cause", "never-shown-cause"),
        ("CreateRefused", "cause", "create-refused-cause"),
        ("Closed", "reason", "channel-closed-reason"),
    ] {
        let record = records.iter().find(|r| r.name == record).unwrap();
        let node = record.field(field).node;
        let range = std::iter::once(node)
            .chain(children(node, "when"))
            .find(|rule| rule.get("max").is_some())
            .unwrap();
        let codes: Vec<_> = children(root, list)
            .into_iter()
            .map(|code| int(code, "value").unwrap())
            .collect();
        let allowed: Vec<_> = (int(range, "min").unwrap()..=int(range, "max").unwrap()).collect();
        assert_eq!(codes, allowed, "{} {field}", record.name);
    }
    let masks = records
        .iter()
        .find(|r| r.name == "RingGranted")
        .unwrap()
        .field("guarantees")
        .node;
    assert_eq!(
        (int(masks, "required-mask"), int(masks, "mask")),
        (Some(0b0_1111), Some(0b1_1111))
    );
}

/// Every name in the contract that stands for a number, a place or a magic.
const NAMES: &[&str] = &[
    "family control framing=ring magic=PXC1 roles=application shell",
    "- carrier application file=windows/<name>/pixel-ring-v1 access=read-write",
    "- carrier shell file=pixel-ring-v1 access=write",
    "family source framing=ring magic=PXF1 roles=application shell",
    "- carrier application channel=image rights=1",
    "- carrier shell channel=image rights=1",
    "family event framing=ring magic=PXE1 roles=application shell",
    "- carrier application file=windows/<name>/pixel-ring-v1 access=read-write sequence=file",
    "- carrier shell file=events access=read sequence=shell-journal magic-before-envelope=#true",
    "family frames framing=window magic=SAW1 roles=application",
    "- carrier application file=windows/<name>/frames access=read-write",
    "family app framing=window magic=SAW1 roles=application",
    "- carrier application file=app-v1 access=read-write",
    "family channel framing=window magic=SAW1 roles=application",
    "- carrier application file=pixel-channel-v1 access=read sequence=file",
    "framing ring size=8",
    "- field total_bytes type=u32 offset=0",
    "- field magic type=ascii offset=4 size=4",
    "framing window size=8",
    "- field magic type=ascii offset=0 size=4",
    "- field kind type=u16 offset=4",
    "- field flags type=u16 offset=6 value=0",
    "record RingRequest family=control writer=client kind=1 size=96 roles=application shell",
    "record ShellOffer family=control writer=client kind=2 size=152 roles=shell",
    "record RingMapped family=control writer=client kind=3 size=56 roles=application shell",
    "record RingReturn family=control writer=client kind=4 size=56 roles=application",
    "record RingDiscard family=control writer=client kind=5 size=56 roles=application shell",
    "record RingSource family=source writer=session kind=1 size=72 roles=application shell",
    "record RingGranted family=event writer=session kind=1 size=120 roles=application shell",
    "record RingReady family=event writer=session kind=2 size=120 roles=application shell",
    "record RingRefused family=event writer=session kind=3 size=120 roles=application shell",
    "record SlotReleased family=event writer=session kind=4 size=120 roles=shell",
    "record RingClosed family=event writer=session kind=5 size=120 roles=application shell",
    "record FrameOffer family=frames writer=client kind=1 size=80 roles=application",
    "record Outcome family=frames writer=session kind=2 size=80 roles=application",
    "record Released family=frames writer=session kind=3 size=80 roles=application",
    "record Presented family=frames writer=session kind=4 size=80 roles=application",
    "record CreateRefused family=app writer=session kind=3 size=48 roles=application",
    "record Channel family=channel writer=session kind=1 size=160 roles=application",
    "record Ready family=channel writer=session kind=2 size=160 roles=application",
    "record Closed family=channel writer=session kind=3 size=160 roles=application",
    "format premultiplied_bgra8 value=1",
    "format opaque_bgrx8 value=2",
    "guarantee SIZE_FIXED bit=0 required=#true",
    "guarantee PAGES_FIXED bit=1 required=#true",
    "guarantee READ_CANNOT_FAULT bit=2 required=#true",
    "guarantee PEER_CANNOT_BLOCK bit=3 required=#true",
    "guarantee READER_CANNOT_WRITE bit=4 required=#false",
    "refused-reason limit_reached value=1",
    "refused-reason limit_until_session_ends value=2",
    "refused-reason deadline value=3",
    "refused-reason storage value=4",
    "refused-reason cancelled value=5",
    "closed-reason returned value=1 roles=application",
    "closed-reason grant_or_channel_ended value=2",
    "closed-reason guarantee_broken value=3",
    "closed-reason discarded value=4",
    "closed-reason session value=5",
    "outcome-result superseded value=2",
    "outcome-result refused value=3",
    "outcome-result accepted value=4",
    "outcome-cause generation_changed value=1",
    "outcome-cause pixel_format value=2",
    "outcome-cause deadline value=3",
    "outcome-cause cancelled value=4",
    "outcome-cause guarantee_broken value=5",
    "presented-result shown value=1",
    "presented-result never_shown value=2",
    "never-shown-cause withdrawn value=1",
    "never-shown-cause engine_ended value=2",
    "never-shown-cause not_showable value=3",
    "create-refused-cause window_limit value=1",
    "create-refused-cause budget value=2",
    "create-refused-cause not_permitted value=3",
    "create-refused-cause no_pixel_path value=4",
    "create-refused-cause budget_until_session_ends value=5",
    "channel-closed-reason peer_disconnect value=1",
    "channel-closed-reason protocol_fault value=2",
    "channel-closed-reason hello_timeout value=3",
    "channel-closed-reason grant_revoked value=4",
];

/// Writes the named nodes out, so that one comparison covers all of them.
fn names(root: &KdlNode) -> Vec<String> {
    let line = |node: &KdlNode| {
        node.entries()
            .iter()
            .fold(node.name().value().to_string(), |line, entry| {
                let value = entry.value();
                let value = value.as_string().map_or(value.to_string(), str::to_string);
                match entry.name() {
                    Some(key) => format!("{line} {}={value}", key.value()),
                    None => format!("{line} {value}"),
                }
            })
    };
    let mut lines = Vec::new();
    for node in root.children().unwrap().nodes() {
        match node.name().value() {
            "row" | "layout" | "admission" => {}
            // Their fields are checked against the rows.
            "record" => lines.push(line(node)),
            _ => {
                lines.push(line(node));
                lines.extend(
                    node.children()
                        .iter()
                        .flat_map(|inner| inner.nodes())
                        .map(|inner| format!("- {}", line(inner))),
                );
            }
        }
    }
    lines
}

#[test]
fn an_altered_code_is_noticed() {
    for (from, to) in [
        (
            "refused-reason \"storage\" value=4",
            "refused-reason \"storage\" value=5",
        ),
        (
            "outcome-cause \"deadline\" value=3",
            "outcome-cause \"deadline\" value=2",
        ),
        (
            "\"READER_CANNOT_WRITE\" bit=4",
            "\"READER_CANNOT_WRITE\" bit=5",
        ),
        (
            "\"flags\" type=\"u16\" offset=6",
            "\"flags\" type=\"u16\" offset=4",
        ),
        (
            "channel-closed-reason \"hello_timeout\" value=3",
            "channel-closed-reason \"hello_timeout\" value=2",
        ),
        (
            "file=\"pixel-channel-v1\" access=\"read\"",
            "file=\"pixel-channel-v1\" access=\"read-write\"",
        ),
        ("file=\"events\"", "file=\"pixel-ring-v1\""),
        (
            "\"FrameOffer\" family=\"frames\" writer=\"client\"",
            "\"FrameOffer\" family=\"frames\" writer=\"session\"",
        ),
    ] {
        assert_eq!(CONTRACT.matches(from).count(), 1, "{from}");
        let doc = KdlDocument::parse_v2(&CONTRACT.replace(from, to)).unwrap();
        assert_ne!(names(&doc.nodes()[0]), NAMES, "{to}");
    }
}

#[test]
fn every_record_row_follows_from_the_contract_and_its_name() {
    let doc = KdlDocument::parse_v2(CONTRACT).unwrap();
    let records = records(&doc.nodes()[0]);
    let table = rows(RECORDS);
    let literals: BTreeMap<_, _> = table
        .iter()
        .filter(|row| !row.name.contains('/'))
        .map(|row| (row.name, row))
        .collect();
    let (mut names, mut inputs) = (BTreeSet::new(), BTreeSet::new());
    for row in &table {
        assert!(names.insert(row.name), "{} twice", row.name);
        assert!(
            inputs.insert((row.role, row.family, &row.bytes)),
            "{}",
            row.name
        );
        let record = accept(&records, row.role, row.family, &row.bytes);
        assert_eq!(record.is_some(), row.accepted, "{}", row.name);
        if let Some(record) = record {
            let mut values: Vec<_> = record
                .fields
                .iter()
                .filter(|field| record.ring_framing || field.name != "reserved")
                // A longer run is listed word by word.
                .flat_map(|field| row.bytes[field.at..field.at + field.size].chunks(8))
                .map(|part| {
                    let mut word = [0; 8];
                    word[..part.len()].copy_from_slice(part);
                    u64::from_le_bytes(word)
                })
                .collect();
            if !record.ring_framing {
                values.insert(0, record.kind);
            }
            assert_eq!(values, row.values, "{}", row.name);
        }
        let mut edits = row.name.split('/');
        let base = literals[edits.next().unwrap()];
        assert!(base.accepted, "{}", base.name);
        let (mut role, mut family, mut bytes) = (base.role, base.family, base.bytes.clone());
        for change in edits {
            if let Some((at, width, value)) = edit(change) {
                bytes[at..at + width].copy_from_slice(&value.to_le_bytes()[..width]);
            } else if let Some(length) = change.strip_prefix("len=") {
                bytes.resize(length.parse().unwrap(), 0);
            } else {
                let place = change.strip_prefix("as=").expect("known edit");
                let (new_role, new_family) = place.split_once('.').unwrap();
                (role, family) = (full_role(new_role), new_family);
            }
        }
        assert_eq!(
            (role, family, &bytes),
            (row.role, row.family, &row.bytes),
            "{}",
            row.name
        );
    }
    let accepted = table.iter().filter(|row| row.accepted).count();
    assert_eq!(literals.len(), 136);
    assert_eq!((accepted, table.len() - accepted), (254, 1501));
}

#[test]
fn every_rule_has_its_rows_and_a_lost_row_is_noticed() {
    let doc = KdlDocument::parse_v2(CONTRACT).unwrap();
    let records = records(&doc.nodes()[0]);
    let table = rows(RECORDS);
    assert_eq!(unmet(&records, &table), Vec::<String>::new());
    let found = witnesses(&records, &table);
    assert_eq!(found.len(), 1373);
    // Take out the witnesses of one rule of each sort: that rule is then unmet.
    for sort in [
        ": byte",
        ": words distinct",
        ": read as",
        ": zero refused",
        "low half",
        "high half",
        "in the name",
        "after the name",
    ] {
        let (rule, lost) = found
            .iter()
            .filter(|(rule, _)| rule.contains(sort))
            .min_by_key(|(_, rows)| rows.len())
            .unwrap();
        let kept: Vec<_> = rows(RECORDS)
            .into_iter()
            .filter(|row| !lost.contains(row.name))
            .collect();
        assert!(unmet(&records, &kept).contains(rule), "{rule}");
    }
}

/// The rows whose result is not the one that the contract gives.
fn layout_mismatches<'t>(root: &KdlNode, table: &'t str) -> Vec<&'t str> {
    let records = records(root);
    let source = records.iter().find(|r| r.name == "RingSource").unwrap();
    let header = int(children(root, "layout")[0], "header-bytes").unwrap();
    columns::<6>(table)
        .into_iter()
        .filter(|[_, role, slots, capacity, extent, total]| {
            let [slots, capacity]: [u64; 2] = [slots, capacity].map(|field| field.parse().unwrap());
            let mut bytes = vec![0; source.size];
            bytes[source.field("slots").at..][..8].copy_from_slice(&slots.to_le_bytes());
            bytes[source.field("capacity").at..][..8].copy_from_slice(&capacity.to_le_bytes());
            let valid = ["slots", "capacity"]
                .iter()
                .all(|field| source.field(field).valid(source, full_role(role), &bytes));
            if !valid {
                return (*extent, *total) != ("reject", "-");
            }
            let slot = header + capacity.next_multiple_of(header);
            *extent != slot.to_string() || *total != (slot * slots).to_string()
        })
        .map(|row| row[0])
        .collect()
}

fn admission_mismatches<'t>(root: &KdlNode, table: &'t str) -> Vec<&'t str> {
    let pixel = u128::from(int(children(root, "admission")[0], "bytes-per-pixel").unwrap());
    columns::<12>(table)
        .into_iter()
        .filter(|row| {
            let number = |at: usize| row[at].parse::<u128>().unwrap();
            let [capacity, width, height, x, y] = [1, 2, 3, 4, 5].map(number);
            let [damage_width, damage_height, first, previous, offered] =
                [6, 7, 8, 9, 10].map(number);
            let bytes = width * height * pixel;
            let valid = width != 0
                && height != 0
                && bytes <= capacity
                && x + damage_width <= width
                && y + damage_height <= height
                && (first == 0 || (damage_width, damage_height) == (width, height))
                && offered != 0
                && offered.is_multiple_of(2)
                && offered > previous;
            if valid {
                row[11] != bytes.to_string()
            } else {
                row[11] != "reject"
            }
        })
        .map(|row| row[0])
        .collect()
}

/// Accepted and refused rows of the layout or admission table.
fn count_rows(table: &str) -> (usize, usize) {
    let rows = table.lines().filter(|line| !line.starts_with('#'));
    let refused = rows
        .clone()
        .filter(|line| line.contains("\treject"))
        .count();
    (rows.count() - refused, refused)
}

#[test]
fn layout_table_follows_from_the_contract() {
    let doc = KdlDocument::parse_v2(CONTRACT).unwrap();
    let root = &doc.nodes()[0];
    assert_eq!(layout_mismatches(root, LAYOUT), Vec::<&str>::new());
    assert_eq!(count_rows(LAYOUT), (17, 18));
    // Zeros do not stand for a refusal.
    let zeros = LAYOUT.replace("\treject\t-", "\t0\t0");
    assert_eq!(layout_mismatches(root, &zeros).len(), 18);
}

#[test]
fn admission_table_follows_from_the_contract() {
    let doc = KdlDocument::parse_v2(CONTRACT).unwrap();
    let root = &doc.nodes()[0];
    let checks: Vec<_> = children(children(root, "admission")[0], "check")
        .into_iter()
        .map(name)
        .collect();
    assert_eq!(
        checks,
        [
            "width_and_height_nonzero",
            "image_bytes_within_capacity",
            "damage_inside_image",
            "damage_covers_image",
            "generation_nonzero_and_even",
            "generation_above_previous",
        ]
    );
    assert_eq!(admission_mismatches(root, ADMISSION), Vec::<&str>::new());
    assert_eq!(count_rows(ADMISSION), (19, 67));
    // A zero does not stand for a refusal.
    let zeros = ADMISSION.replace("\treject", "\t0");
    assert_eq!(admission_mismatches(root, &zeros).len(), 67);
}

#[path = "support/application_pixels_v2.rs"]
mod application_pixels_v2;
