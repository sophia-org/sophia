//! Matching `SP2D` with what a client has read at draft shell revision 22, from
//! the rows that both SDKs share. The answers in them were written by hand.
//! Then the whole record: one wrong row refuses it.
#![cfg(feature = "experimental-shell-r22")]
use sophia_shell_protocol::shell_r22::{
    BindingState, OutputBindings,
    discovery::{TargetRole, decode},
    matching::*,
    record::{Connection, Record, Refused},
};
use sophia_shell_protocol::{
    ContentAllocationId, ContentGrant, ContentOutputFacts, ContentOutputFactsEntry, ContentOutputId,
};

const GRANT: ContentGrant = ContentGrant {
    connection_epoch: 41,
    content_grant_epoch: 42,
};

const CONNECTION: Connection = Connection {
    grant: GRANT,
    channel: 43,
    max_bar_sources: 3,
    overlay: true,
};

fn bytes(hex: &str) -> Vec<u8> {
    (0..hex.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&hex[at..at + 2], 16).unwrap())
        .collect()
}

fn numbers(text: &str) -> Vec<u64> {
    text.split(['.', '/', 'x', ','])
        .map(|number| number.parse().unwrap())
        .collect()
}

fn list(text: &str) -> impl Iterator<Item = &str> {
    text.split(',').filter(|item| !matches!(*item, "" | "-"))
}

fn outputs(text: &str) -> ContentOutputFacts {
    let (facts, rows) = text.split_once(':').unwrap();
    ContentOutputFacts {
        grant: GRANT,
        facts_generation: facts.parse().unwrap(),
        outputs: list(rows)
            .map(|row| {
                let [id, generation] = numbers(row)[..] else {
                    panic!("{row}")
                };
                ContentOutputFactsEntry {
                    output: ContentOutputId { id, generation },
                    local_width: 1,
                    local_height: 1,
                    scale_numerator: 1,
                    scale_denominator: 1,
                    scale_generation: 1,
                }
            })
            .collect(),
    }
}

fn held(row: &str) -> Held {
    let [
        id,
        generation,
        output,
        output_generation,
        width,
        height,
        binding_generation,
        role,
    ] = numbers(row)[..]
    else {
        panic!("{row}")
    };
    Held {
        allocation: ContentAllocationId { id, generation },
        output: ContentOutputId {
            id: output,
            generation: output_generation,
        },
        width: width.try_into().unwrap(),
        height: height.try_into().unwrap(),
        binding_generation,
        role: match role {
            1 => TargetRole::Bar,
            2 => TargetRole::Popout,
            4 => TargetRole::Overlay,
            _ => panic!("{row}"),
        },
    }
}

fn row(word: &str) -> Row {
    match word {
        "held" => Row::Held,
        "ungranted" => Row::Ungranted,
        "newer" => Row::Newer,
        "stale" => Row::Stale,
        "retiring" => Row::Retiring,
        "mismatch" => Row::Mismatch,
        _ => panic!("{word}"),
    }
}

#[test]
fn every_shared_row_gets_the_answers_of_the_table() {
    let mut seen = 0;
    for line in include_str!("fixtures/shell_r22_matching.tsv").lines() {
        if line.starts_with('#') {
            continue;
        }
        let cells: Vec<_> = line.split('\t').collect();
        let [
            name,
            record,
            pair,
            rows,
            absent,
            without_bar,
            highest,
            facts,
            bindings,
            grants,
            sp2d,
        ] = cells[..]
        else {
            panic!("{line}")
        };
        seen += 1;
        let [highest_binding, highest_allocation] = numbers(highest)[..] else {
            panic!("{name}")
        };
        let known = Known {
            outputs: &outputs(facts),
            bindings: &OutputBindings::decode(&bytes(bindings), 3).unwrap(),
            held: &list(grants).map(held).collect::<Vec<_>>(),
            highest_binding,
            highest_allocation,
        };
        let judged = Record::read(&bytes(sp2d), CONNECTION, &known);
        let Ok(discovery) = decode(&bytes(sp2d), true) else {
            assert_eq!(record, "malformed", "{name}");
            assert!(matches!(judged, Err(Refused::Malformed(_))), "{name}");
            continue;
        };
        let matching = match_discovery(&discovery, GRANT, 43, &known);
        let expected = match record {
            "ok" => Some(Matching {
                pair: match pair {
                    "same" => Pair::Same,
                    "differs" => Pair::Differs,
                    "mismatch" => Pair::Mismatch,
                    _ => panic!("{name}"),
                },
                rows: list(rows).map(row).collect(),
                absent: list(absent).map(|id| id.parse().unwrap()).collect(),
                without_bar: list(without_bar).map(|id| id.parse().unwrap()).collect(),
            }),
            "foreign" => None,
            _ => panic!("{name}: {record}"),
        };
        assert_eq!(matching, expected, "{name}");
        // The record gives the same answers, and is refused for one mismatch.
        match expected {
            None => assert_eq!(judged, Err(Refused::Foreign), "{name}"),
            Some(m) if m.rows.contains(&Row::Mismatch) => {
                assert_eq!(judged, Err(Refused::Contradicts(m)), "{name}");
            }
            Some(m) => {
                let judged = judged.expect(name);
                assert_eq!(judged.matching(), &m, "{name}");
                for (at, target) in discovery.targets.iter().enumerate() {
                    let usable = (m.rows[at] == Row::Held).then_some(target);
                    assert_eq!(judged.usable(at), usable, "{name}");
                }
                assert_eq!(judged.usable(m.rows.len()), None, "{name}");
            }
        }
    }
    assert_eq!(seen, 78);
}

#[test]
fn an_accepted_record_is_judged_again_and_a_refused_one_is_gone() {
    let table = include_str!("fixtures/shell_r22_matching.tsv");
    let line = table.lines().find(|l| l.starts_with("two-bars-held\t"));
    let cells: Vec<_> = line.unwrap().split('\t').collect();
    let (facts, sp2d) = (outputs(cells[7]), bytes(cells[10]));
    let mut bindings = OutputBindings::decode(&bytes(cells[8]), 3).unwrap();
    let mut grants: Vec<_> = list(cells[9]).map(held).collect();
    fn known<'a>(
        outputs: &'a ContentOutputFacts,
        bindings: &'a OutputBindings,
        held: &'a [Held],
    ) -> Known<'a> {
        Known {
            outputs,
            bindings,
            held,
            highest_binding: 4,
            highest_allocation: 15,
        }
    }
    let record = Record::read(&sp2d, CONNECTION, &known(&facts, &bindings, &grants)).unwrap();
    let usable = |r: &Record| [0, 1].map(|at| r.usable(at).is_some());
    assert_eq!(usable(&record), [true, true]);
    let first = record.discovery().targets[0];
    for row in &mut bindings.rows {
        if let BindingState::Bound { generation, source } = row.state
            && generation == first.binding_generation
        {
            row.state = BindingState::Retiring { generation, source };
        }
    }
    // The other bar is not held up by the one that goes.
    let record = record.again(&known(&facts, &bindings, &grants)).unwrap();
    assert_eq!(usable(&record), [false, true]);
    let other = grants.iter_mut().find(|h| h.allocation != first.allocation);
    other.unwrap().height += 1;
    let refused = record.again(&known(&facts, &bindings, &grants));
    assert!(matches!(refused, Err(Refused::Contradicts(_))));
}

#[test]
fn every_shared_record_is_used_or_refused_as_a_whole() {
    let mut seen = [0; 4];
    for line in include_str!("fixtures/shell_r22_records.tsv").lines() {
        if line.starts_with('#') {
            continue;
        }
        let cells: Vec<_> = line.split('\t').collect();
        let [
            name,
            verdict,
            rows,
            usable,
            overlay,
            max_bar_sources,
            highest,
            facts,
            bindings,
            grants,
            sp2d,
        ] = cells[..]
        else {
            panic!("{line}")
        };
        let [highest_binding, highest_allocation] = numbers(highest)[..] else {
            panic!("{name}")
        };
        let known = Known {
            outputs: &outputs(facts),
            bindings: &OutputBindings::decode(&bytes(bindings), 3).unwrap(),
            held: &list(grants).map(held).collect::<Vec<_>>(),
            highest_binding,
            highest_allocation,
        };
        let connection = Connection {
            max_bar_sources: max_bar_sources.parse().unwrap(),
            overlay: overlay == "1",
            ..CONNECTION
        };
        let rows: Vec<_> = list(rows).map(row).collect();
        let kind = match Record::read(&bytes(sp2d), connection, &known) {
            Ok(record) => {
                assert_eq!(record.matching().rows, rows, "{name}");
                let found: Vec<_> = (0..=rows.len())
                    .filter_map(|at| record.usable(at))
                    .map(|target| target.allocation.id.to_string())
                    .collect();
                assert_eq!(found, list(usable).collect::<Vec<_>>(), "{name}");
                "accepted"
            }
            Err(Refused::Contradicts(matching)) => {
                assert_eq!(matching.rows, rows, "{name}");
                "contradicts"
            }
            Err(Refused::Foreign) => "foreign",
            Err(Refused::Malformed(_)) => "malformed",
        };
        assert_eq!(kind, verdict, "{name}");
        let kinds = ["accepted", "contradicts", "foreign", "malformed"];
        seen[kinds.iter().position(|k| *k == kind).unwrap()] += 1;
    }
    assert_eq!(seen, [36, 37, 5, 28]);
}
