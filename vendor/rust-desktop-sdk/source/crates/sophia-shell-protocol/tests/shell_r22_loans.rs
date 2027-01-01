//! Loans of two pixel sources at draft shell revision 22: the records, then
//! the order of events. The C SDK runs both tables. A script wrote the records
//! from the layouts, and the answers to the events were written by hand.
#![cfg(feature = "experimental-shell-r22")]
use sophia_shell_protocol::shell_files::*;
use sophia_shell_protocol::shell_r22::discovery::TargetRole;
use sophia_shell_protocol::shell_r22::loans::*;
use sophia_shell_protocol::shell_r22::matching::{Held, Known};
use sophia_shell_protocol::shell_r22::record::{Connection, Record};
use sophia_shell_protocol::shell_r22::selection::Limits;
use sophia_shell_protocol::shell_r22::{BindingState, OutputBinding, OutputBindings};
use sophia_shell_protocol::*;

const GRANT: ContentGrant = ContentGrant {
    connection_epoch: 41,
    content_grant_epoch: 42,
};
const CHANNEL: u64 = 43;

fn loans(sources: u16, ids: u32, live: u32) -> Option<Loans> {
    Loans::new(&limits(sources, ids, live), CHANNEL)
}

fn limits(sources: u16, ids: u32, live: u32) -> Limits {
    let mut base = ContentLimits::prototype(GRANT);
    base.max_resource_ids = ids;
    base.max_live_resources = live;
    let base = shell_r20::Limits {
        base,
        hover_granted: false,
        press_granted: false,
        drag_granted: false,
        drag_axis_steps: 0,
        drag_max_rate_millihz: 0,
        max_overlays: 0,
        max_overlay_extent_px: 0,
        max_overlay_bytes: 0,
        overlay_lifetime_ms: 0,
    };
    Limits {
        base,
        max_bar_sources: sources,
    }
}

fn lines(table: &'static str) -> impl Iterator<Item = Vec<&'static str>> {
    table
        .lines()
        .filter(|line| !line.starts_with('#'))
        .map(|line| line.split('\t').collect())
}

fn number(bytes: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(std::array::from_fn(|i| bytes[at + i]))
}

#[test]
fn the_shared_records_read_as_listed() {
    let (mut seen, mut accepted) = (0, 0);
    for cells in lines(include_str!("fixtures/shell_r22_loan_records.tsv")) {
        let [name, kind, result, binding, loan, id, generation, hex] = cells[..] else {
            panic!("{cells:?}")
        };
        let bytes: Vec<u8> = (0..hex.len())
            .step_by(2)
            .map(|at| u8::from_str_radix(&hex[at..at + 2], 16).unwrap())
            .collect();
        let found = match kind {
            "SP1O" => Offer::decode(&bytes).ok().map(|offer| {
                assert_eq!(offer.encode().unwrap()[..], bytes, "{name}");
                (Some(offer.binding_generation), offer.number, offer.resource)
            }),
            "SP1Q" => {
                let sequence = number(&bytes, 32);
                assert!(Request::decode(&bytes, sequence ^ 1).is_err(), "{name}");
                Request::decode(&bytes, sequence)
                    .ok()
                    .map(|r| (None, r.number, r.resource))
            }
            "SP1R" => {
                let sequence = number(&bytes, 32);
                assert!(Release::decode(&bytes, sequence ^ 1).is_err(), "{name}");
                Release::decode(&bytes, sequence)
                    .ok()
                    .map(|r| (None, r.number, r.resource))
            }
            "ResourceStatus" => decode_shell_file_resource_status(&bytes).ok().map(|r| {
                let ShellContentRecord::ResourceStatus(s) = r.record else {
                    panic!("{name}")
                };
                (None, r.transaction.raw(), s.resource)
            }),
            "ResourceReleased" => decode_shell_file_resource_released(&bytes).ok().map(|r| {
                let ShellContentRecord::ResourceReleased(s) = r.record else {
                    panic!("{name}")
                };
                (None, r.transaction.raw(), s.resource)
            }),
            _ => panic!("{name}"),
        };
        let listed = (result == "accept").then(|| {
            let id = ContentResourceId {
                id: id.parse().unwrap(),
                generation: generation.parse().unwrap(),
            };
            (binding.parse().ok(), loan.parse().unwrap(), id)
        });
        assert_eq!(found, listed, "{name}");
        seen += 1;
        accepted += usize::from(found.is_some());
    }
    assert_eq!((seen, accepted), (99, 29));
}

fn two(text: &str) -> [u64; 2] {
    let (a, b) = text.split_once(['.', 'x', '/']).unwrap();
    [a.parse().unwrap(), b.parse().unwrap()]
}

fn resource(text: &str) -> ContentResourceId {
    let [id, generation] = two(text);
    ContentResourceId { id, generation }
}

/// A record of the one row, or of a bar and its child, read with such facts that
/// the last row is `row`.
fn record(args: &[&str], channel: u64, max_bar_sources: u16) -> Option<Record> {
    let [source, role, row, binding, allocation, output, size] = args[..] else {
        panic!("{args:?}")
    };
    let [width, height] = two(size);
    let [allocation, output] = [two(allocation), two(output)];
    let [source, generation]: [u64; 2] = [source, binding].map(|n| n.parse().unwrap());
    let role = match role {
        "bar" => TargetRole::Bar,
        "popout" => TargetRole::Popout,
        "overlay" => TargetRole::Overlay,
        _ => panic!("{role}"),
    };
    let held = |id, role| Held {
        allocation: ContentAllocationId {
            id,
            generation: allocation[1],
        },
        output: ContentOutputId {
            id: output[0],
            generation: output[1],
        },
        width: width as u32 + u32::from(row == "mismatch"),
        height: height as u32,
        binding_generation: generation,
        role,
    };
    let mut targets = vec![(allocation[0], role)];
    if role != TargetRole::Bar {
        targets.insert(0, (allocation[0] + 1000, TargetRole::Bar));
    }
    let mut bytes = b"SP2D".to_vec();
    bytes.extend((40 + 64 * targets.len() as u32).to_le_bytes());
    let mut words = vec![
        GRANT.connection_epoch,
        GRANT.content_grant_epoch,
        channel,
        targets.len() as u64,
    ];
    for (id, role) in &targets {
        let code = match role {
            TargetRole::Bar => 1,
            TargetRole::Popout => 2,
            TargetRole::Overlay => 4,
        };
        words.extend([*id, allocation[1], output[0], output[1], width, height]);
        words.extend([generation, source | code << 32]);
    }
    bytes.extend(words.iter().flat_map(|word| word.to_le_bytes()));
    let source = source as u32;
    let state = match row {
        "newer" | "stale" => None,
        "retiring" => Some(BindingState::Retiring { generation, source }),
        "held" | "ungranted" | "mismatch" => Some(BindingState::Bound { generation, source }),
        _ => panic!("{row}"),
    };
    let known = Known {
        outputs: &ContentOutputFacts {
            grant: GRANT,
            facts_generation: 1,
            outputs: vec![],
        },
        bindings: &OutputBindings {
            transaction: TransactionId::from_raw(1),
            grant: GRANT,
            facts_generation: 1,
            bindings_revision: 1,
            rows: state
                .map(|state| OutputBinding {
                    output: held(0, role).output,
                    state,
                })
                .into_iter()
                .collect(),
        },
        held: &targets
            .iter()
            .filter(|_| row != "ungranted")
            .map(|(id, role)| held(*id, *role))
            .collect::<Vec<_>>(),
        highest_binding: generation - u64::from(row == "newer"),
        highest_allocation: 0,
    };
    let connection = Connection {
        grant: GRANT,
        channel,
        max_bar_sources,
        overlay: true,
    };
    let read = Record::read(&bytes, connection, &known);
    assert_eq!(read.is_err(), row == "mismatch", "{args:?} {read:?}");
    let read = read.ok()?;
    let found = format!("{:?}", read.matching().rows.last().unwrap());
    assert_eq!(found.to_lowercase(), row);
    Some(read)
}

fn start(loans: &mut Loans, args: &[&str]) -> String {
    let (id, args) = args.split_last().unwrap();
    // A record that was read for another connection is never offered from.
    for (channel, sources) in [(CHANNEL + 1, 2), (CHANNEL, 3)] {
        if let Some(other) = record(args, channel, sources) {
            let last = other.discovery().targets.len() - 1;
            assert_eq!(loans.start(&other, last, resource(id)), None);
        }
    }
    let Some(record) = record(args, CHANNEL, 2) else {
        return "refused".into();
    };
    let at = record.discovery().targets.len() - 1;
    match loans.start(&record, at, resource(id)) {
        None => "refused".into(),
        Some(offer) => {
            let target = &record.discovery().targets[at];
            assert_eq!(offer.allocation, target.allocation);
            assert_eq!(offer.output, target.output);
            assert_eq!(offer.resource, resource(id));
            assert_eq!(offer.binding_generation, target.binding_generation);
            assert_eq!(Offer::decode(&offer.encode().unwrap()), Ok(offer));
            offer.number.to_string()
        }
    }
}

/// `SP1Q` or `SP1R` with the words after the sequence.
fn pixel(magic: &[u8; 4], sequence: u64, words: &[u64]) -> Vec<u8> {
    let mut bytes = magic.to_vec();
    bytes.extend(96u32.to_le_bytes());
    for word in [
        GRANT.connection_epoch,
        GRANT.content_grant_epoch,
        CHANNEL,
        sequence,
    ]
    .iter()
    .chain(words)
    {
        bytes.extend(word.to_le_bytes());
    }
    bytes
}

fn ordinary(kind: ShellFileKind, sequence: u64, tx: u64, record: ShellContentRecord) -> Vec<u8> {
    let header = ShellFileHeader {
        kind,
        connection_epoch: GRANT.connection_epoch,
        submission_id: 0,
        sequence,
    };
    let record = ShellFileTransactionRecord {
        transaction: TransactionId::from_raw(tx),
        record,
    };
    match kind {
        ShellFileKind::ResourceStatus => encode_shell_file_resource_status(header, &record),
        _ => encode_shell_file_resource_released(header, &record),
    }
    .unwrap()
}

fn event(action: &str, args: &[&str], sequence: u64) -> Vec<u8> {
    if action == "released" {
        let record = ShellContentRecord::ResourceReleased(ContentResourceReleased {
            grant: GRANT,
            resource: resource(args[0]),
            reason: args[1].parse().unwrap(),
        });
        return ordinary(ShellFileKind::ResourceReleased, sequence, 900, record);
    }
    let number: u64 = args[0].parse().unwrap();
    let id = resource(args[1]);
    match action {
        "request" => {
            let area: Vec<i32> = args[2].split(',').map(|n| n.parse().unwrap()).collect();
            let half = |a: i32, b: i32| u64::from(a as u32) | u64::from(b as u32) << 32;
            let words = [
                number,
                id.id,
                id.generation,
                half(area[0], area[1]),
                half(area[2], area[3]),
                args[3].parse().unwrap(),
                0,
            ];
            pixel(b"SP1Q", sequence, &words)
        }
        "release" => {
            let reason = args[2].parse().unwrap();
            let words = [number, id.id, id.generation, 0, 0, 0, reason];
            pixel(b"SP1R", sequence, &words)
        }
        "status" => {
            let [status, reason] = two(args[2]);
            let record = ShellContentRecord::ResourceStatus(ContentResourceStatus {
                grant: GRANT,
                resource: id,
                status: status as u16,
                reason: reason as u16,
                next_ordinal: 0,
                admitted_bytes: args[3].parse().unwrap(),
            });
            ordinary(ShellFileKind::ResourceStatus, sequence, number, record)
        }
        _ => panic!("{action}"),
    }
}

fn state(loans: &Loans, source: u32) -> String {
    let mut text = loans.loan(source).map_or("free".into(), |loan| {
        let phase = match loan.phase {
            Phase::Offered => "offered",
            Phase::Requested => "requested",
            Phase::Accepted => "accepted",
            Phase::Cancelled => "cancelled",
            Phase::Released => "released",
        };
        let owed = if loan.unanswered { "+w" } else { "" };
        let offer = loan.offer;
        format!(
            "{}/{}/{phase}{owed}",
            offer.number, offer.binding_generation
        )
    });
    for live in loans.live(source) {
        let ContentResourceId { id, generation } = live.resource;
        text += &format!(" live {id}.{generation}/{}", live.binding_generation);
    }
    text
}

/// Every step but an offer, which two tables spell in two ways.
fn answer(trial: &mut Loans, action: &str, args: &[&str], step: &str, name: &str) -> String {
    match action {
        "limits" => {
            let [ids, live] = [args[0], args[1]].map(|n| n.parse().unwrap());
            *trial = loans(2, ids, live).unwrap();
            "ok".into()
        }
        "written" => {
            let answer = match args[1] {
                "ok" => Written::Taken,
                "stale" => Written::Stale,
                "invalid" | "again" | "refused" => Written::Refused,
                other => panic!("{other}"),
            };
            match trial.written(args[0].parse().unwrap(), answer) {
                Err(_) => "fault".into(),
                Ok(()) if answer == Written::Taken => "ok".into(),
                Ok(()) => "freed".into(),
            }
        }
        _ => {
            let sequence = step.parse().unwrap();
            let bytes = event(action, args, sequence);
            let before = format!("{trial:?}");
            assert!(trial.event(&bytes, sequence + 1).is_err());
            let found = match trial.event(&bytes, sequence) {
                Ok(Progress::Noted) => "ok".into(),
                Ok(Progress::Settled { offer, cancelled }) => {
                    let end = if cancelled { "cancelled" } else { "accepted" };
                    format!("settled {} {end}", offer.binding_generation)
                }
                Ok(Progress::Released(live)) => format!("released {}", live.binding_generation),
                Err(_) => "fault".into(),
            };
            assert!(found != "fault" || format!("{trial:?}") == before, "{name}");
            found
        }
    }
}

/// The names that the SDK picks, and whether a popout is still in use.
#[test]
fn each_target_gets_its_two_names_as_listed() {
    let (mut case, mut steps, mut cases) = ("", 0, 0);
    let mut trial = loans(2, 64, 64).unwrap();
    for cells in lines(include_str!("fixtures/shell_r22_names.tsv")) {
        let [name, step, action, args, listed, first, second, popout] = cells[..] else {
            panic!("{cells:?}")
        };
        if name != case {
            (case, trial) = (name, loans(2, 64, 64).unwrap());
            cases += 1;
        }
        let args: Vec<_> = args.split(' ').collect();
        let found = if action == "offer" {
            let offer = record(&args, CHANNEL, 2).and_then(|record| {
                let at = record.discovery().targets.len() - 1;
                let name = trial.name(&record, at)?;
                trial.start(&record, at, name)
            });
            offer.map_or("refused".into(), |offer| {
                let ContentResourceId { id, generation } = offer.resource;
                format!("{} {id}.{generation}", offer.number)
            })
        } else {
            answer(&mut trial, action, &args, step, name)
        };
        let in_use = if trial.popout_in_use() { "popout" } else { "-" };
        let found = (found, state(&trial, 1), state(&trial, 2), in_use);
        let listed = (listed.into(), first.into(), second.into(), popout);
        assert_eq!(found, listed, "{name} step {step}");
        steps += 1;
    }
    assert_eq!((cases, steps), (18, 361));
}

/// The bar and the popout of one source share no name.
#[test]
fn a_name_stays_with_its_role() {
    for (role, resource, number) in [("bar", "1.2", "2"), ("popout", "1.2", "refused")] {
        let mut trial = loans(2, 64, 64).unwrap();
        let bar = ["1", "bar", "held", "11", "31.1", "5.7", "16x2", "1.1"];
        assert_eq!(start(&mut trial, &bar), "1");
        trial.written(1, Written::Taken).unwrap();
        for (at, action, args) in [
            (1, "status", vec!["1", "1.1", "4/11", "0"]),
            (2, "release", vec!["1", "1.1", "11"]),
        ] {
            trial.event(&event(action, &args, at), at).unwrap();
        }
        let next = ["1", role, "held", "11", "31.1", "5.7", "16x2", resource];
        assert_eq!(start(&mut trial, &next), number, "{role}");
    }
}

/// A picture may be smaller than its source, and no larger than Limits allows.
#[test]
fn a_picture_has_its_own_limit() {
    for (bytes, number) in [(16 * 2 * 4, "1"), (16 * 2 * 4 - 4, "refused")] {
        let mut limits = limits(2, 64, 64);
        limits.base.base.max_resource_bytes = bytes;
        let mut trial = Loans::new(&limits, CHANNEL).unwrap();
        let args = ["1", "bar", "held", "11", "31.1", "5.7", "16x2", "1.1"];
        assert_eq!(start(&mut trial, &args), number);
    }
}

#[test]
fn two_sources_settle_as_listed() {
    let (mut case, mut steps, mut cases) = ("", 0, 0);
    let fresh = || loans(2, 64, 64).unwrap();
    let mut trial = fresh();
    for cells in lines(include_str!("fixtures/shell_r22_loans.tsv")) {
        let [name, step, action, args, listed, first, second] = cells[..] else {
            panic!("{cells:?}")
        };
        if name != case {
            (case, trial) = (name, fresh());
            cases += 1;
        }
        let args: Vec<_> = args.split(' ').collect();
        let found = match action {
            // Older than the loans of a popout. It starts one now.
            "start" if (name, step) == ("bars-only", "1") => {
                assert_eq!(start(&mut trial.clone(), &args), "1");
                "refused".into()
            }
            "start" => start(&mut trial, &args),
            _ => answer(&mut trial, action, &args, step, name),
        };
        let found = (found, state(&trial, 1), state(&trial, 2));
        let listed = (listed.into(), first.into(), second.into());
        assert_eq!(found, listed, "{name} step {step}");
        steps += 1;
    }
    assert_eq!((cases, steps), (61, 353));
}

#[test]
fn the_limits_give_one_to_three_sources_and_enough_ids() {
    for (sources, ids, live, made) in [
        (0, 2, 2, false),
        (1, 2, 2, true),
        (3, 2, 2, true),
        (4, 2, 2, false),
        (2, 1, 2, false),
        (2, 2, 0, false),
    ] {
        assert_eq!(loans(sources, ids, live).is_some(), made);
    }
    let mut one = loans(1, 2, 2).unwrap();
    let args = "2 bar held 12 22.1 6.7 32x4 201.1";
    assert_eq!(
        start(&mut one, &args.split(' ').collect::<Vec<_>>()),
        "refused"
    );
    assert_eq!((one.loan(0), one.loan(2)), (None, None));
}

/// The sources that stay taken when the connection ends.
#[test]
fn a_source_is_taken_from_its_offer_to_its_release() {
    let mut seen = 0;
    for cells in lines(include_str!("fixtures/shell_r22_joined.tsv")) {
        let ["close", name, steps, listed] = cells[..] else {
            continue;
        };
        seen += 1;
        let (mut trial, mut sequence) = (loans(2, 64, 64).unwrap(), 0);
        for step in steps.split(' ') {
            let (action, args) = match step {
                "-" => continue,
                "offer" => {
                    let args = "1 bar held 11 21.1 5.7 64x2 101.1";
                    let args: Vec<_> = args.split(' ').collect();
                    assert_eq!(start(&mut trial, &args), "1", "{name}");
                    continue;
                }
                "written" | "refused" => {
                    let taken = step == "written";
                    let answer = [Written::Refused, Written::Taken][usize::from(taken)];
                    trial.written(1, answer).unwrap();
                    continue;
                }
                "request" => ("request", "1 101.1 0,0,64,2 512"),
                "accept" => ("status", "1 101.1 2/0 512"),
                "release" => ("release", "1 101.1 0"),
                _ => panic!("{step}"),
            };
            sequence += 1;
            let args: Vec<_> = args.split(' ').collect();
            let event = event(action, &args, sequence);
            trial.event(&event, sequence).unwrap();
        }
        assert_eq!(trial.loan(1).is_some(), listed == "taken", "{name}");
    }
    assert_eq!(seen, 8);
}
