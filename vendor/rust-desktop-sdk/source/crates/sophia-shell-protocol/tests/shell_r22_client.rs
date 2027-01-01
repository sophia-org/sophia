//! The client state of the revision 22 trial. The C SDK runs both tables: whole
//! states with their answers, and the same kind of answers step by step from
//! real bytes. The answers were written by hand.
#![cfg(feature = "experimental-shell-r22")]
use sophia_shell_protocol::shell_files::*;
use sophia_shell_protocol::shell_r22::{
    BindingState, OutputBinding, OutputBindings,
    allocation::{self, encode_request},
    client::{Ask, Client, Ended, File, NotAsked, Pin, Want},
    discovery::{TargetRole, decode},
    loans::{Loans, Progress, Written},
    matching::Row,
    selection::{Limits, REVISION},
};
use sophia_shell_protocol::*;

const GRANT: ContentGrant = ContentGrant {
    connection_epoch: 41,
    content_grant_epoch: 42,
};
const CHANNEL: u64 = 43;

fn bytes(hex: &str) -> Vec<u8> {
    (0..hex.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&hex[at..at + 2], 16).unwrap())
        .collect()
}

fn numbers(text: &str) -> Vec<u64> {
    text.split(['.', '/', 'x', ',', ' '])
        .filter(|number| !matches!(*number, "" | "-"))
        .map(|number| number.parse().unwrap())
        .collect()
}

fn list(text: &str) -> impl Iterator<Item = &str> {
    text.split(',').filter(|item| !matches!(*item, "" | "-"))
}

fn role(code: u64) -> TargetRole {
    match code {
        1 => TargetRole::Bar,
        2 => TargetRole::Popout,
        4 => TargetRole::Overlay,
        _ => panic!("{code}"),
    }
}

/// With three sources and no overlay.
fn limits() -> Limits {
    let mut base = ContentLimits::prototype(GRANT);
    (base.max_resource_ids, base.max_live_resources) = (64, 64);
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
        max_bar_sources: 3,
    }
}

fn loans() -> Loans {
    Loans::new(&limits(), CHANNEL).unwrap()
}

fn new_client() -> Client {
    Client::new(&limits(), CHANNEL).unwrap()
}

fn joined<T: ToString>(items: impl Iterator<Item = T>) -> String {
    let items: Vec<_> = items.map(|item| item.to_string()).collect();
    if items.is_empty() {
        "-".into()
    } else {
        items.join(",")
    }
}

fn usable(client: &Client) -> String {
    joined(client.record().into_iter().flat_map(|record| {
        (0..record.discovery().targets.len())
            .filter_map(|at| record.usable(at))
            .map(|target| target.allocation.id)
    }))
}

fn start(client: &Client, loans: &mut Loans, args: &str) -> String {
    let [id, resource, generation] = numbers(&args.replace(' ', ","))[..] else {
        panic!("{args}")
    };
    let resource = ContentResourceId {
        id: resource,
        generation,
    };
    let offer = client.record().and_then(|record| {
        let targets = &record.discovery().targets;
        let at = targets.iter().position(|t| t.allocation.id == id)?;
        loans.start(record, at, resource)
    });
    offer.map_or("refused".into(), |offer| offer.number.to_string())
}

fn settle(loans: &mut Loans, sequence: &str, event: &[u8]) -> String {
    match loans.event(event, sequence.parse().unwrap()).unwrap() {
        Progress::Noted => "ok",
        Progress::Settled {
            cancelled: true, ..
        } => "settled cancelled",
        Progress::Settled { .. } => "settled accepted",
        Progress::Released(_) => "returned",
    }
    .into()
}

#[test]
fn a_client_goes_through_the_shared_steps_as_listed() {
    let table = include_str!("fixtures/shell_r22_client.tsv");
    assert_eq!(go_through(table), (88, 1044));
}

#[test]
fn a_binding_keeps_its_identity_and_never_returns() {
    let table = include_str!("fixtures/shell_r22_identity.tsv");
    assert_eq!(go_through(table), (48, 458));
    let more = include_str!("fixtures/shell_r22_identity_more.tsv");
    assert_eq!(go_through(more), (6, 60));
}

#[test]
fn no_more_is_held_than_was_negotiated() {
    let table = include_str!("fixtures/shell_r22_held.tsv");
    assert_eq!(go_through(table), (35, 428));
}

/// Cases and steps.
fn go_through(table: &'static str) -> (usize, usize) {
    let (mut case, mut cases, mut steps) = ("", 0, 0);
    let (mut client, mut trial) = (new_client(), loans());
    let mut pins: [Option<Pin>; 2] = [None, None];
    // Steps whose listed answers are replaced.
    let mut past_rule = 0;
    for line in table.lines() {
        if line.starts_with('#') {
            continue;
        }
        let cells: Vec<_> = line.split('\t').collect();
        let [
            name,
            what,
            action,
            args,
            hex,
            state,
            ask,
            change,
            use_now,
            listed,
        ] = cells[..]
        else {
            panic!("{line}")
        };
        if name != case {
            (case, client, trial) = (name, new_client(), loans());
            pins = [None, None];
            cases += 1;
        }
        steps += 1;
        // This case is older than the rule of one popout. Its fourth grant is a
        // second one, so it ends there, and not at the sixth as listed.
        let old = name == "a-sixth-live-allocation";
        if old && (past_rule != 0 || what == "grant 24.1 B 16x16 2 role=popout") {
            past_rule += 1;
        }
        let expected = if old && past_rule != 0 {
            ["end", "-", "-", "-", "-"]
        } else {
            [state, ask, change, use_now, listed]
        };
        let at = format!("{name}: {what}");
        let data = if hex == "-" { vec![] } else { bytes(hex) };
        let file = |name: &str| match name {
            "outputs" => File::Outputs,
            "output-bindings" => File::OutputBindings,
            _ => panic!("{name}"),
        };
        let mut result = "-".to_string();
        let input = match action {
            "negotiated" => {
                let [sources, total, per_output, popouts, overlays] = numbers(args)[..] else {
                    panic!("{at}")
                };
                let mut limits = limits();
                limits.max_bar_sources = sources as u16;
                limits.base.max_overlays = overlays as u32;
                let content = &mut limits.base.base;
                content.max_allocations_total = total as u32;
                content.max_allocations_per_output = per_output as u32;
                content.max_popouts_per_output = popouts as u32;
                client = Client::new(&limits, CHANNEL).unwrap();
                continue;
            }
            "announced" => Some(client.announced(&data)),
            "opened" => {
                let (name, qid) = args.split_once(' ').unwrap();
                pins[file(name) as usize] = Some(client.opened(file(name), qid.parse().unwrap()));
                continue;
            }
            "read" => Some(client.read(pins[file(args) as usize].take().unwrap(), &data)),
            "allocated" => {
                let role = match args {
                    "bar" => TargetRole::Bar,
                    "popout" => TargetRole::Popout,
                    "overlay" => TargetRole::Overlay,
                    _ => panic!("{args}"),
                };
                Some(client.allocated(&data, role))
            }
            "discovered" => Some(client.discovered(&data)),
            "start" => {
                result = start(&client, &mut trial, args);
                None
            }
            "written" => {
                let (number, answer) = args.split_once(' ').unwrap();
                let (answer, word) = match answer {
                    "ok" => (Written::Taken, "ok"),
                    "again" => (Written::Refused, "freed"),
                    _ => panic!("{args}"),
                };
                trial.written(number.parse().unwrap(), answer).unwrap();
                result = word.into();
                None
            }
            "loan-event" => {
                result = settle(&mut trial, args, &data);
                None
            }
            "source" => {
                let taken = trial.loan(args.parse().unwrap()).is_some();
                result = if taken { "taken" } else { "free" }.into();
                None
            }
            _ => panic!("{at}"),
        };
        if let Some(input) = input {
            assert_eq!(input.err().as_ref(), client.ended(), "{at}");
        }
        let found = match (client.ended(), client.to_read()) {
            (Some(_), _) => "end",
            (None, Some(_)) => "wait",
            (None, None) => "go",
        };
        // Every binding and allocation that the table uses.
        let asks = joined((1..=9).filter(|binding| client.may_ask(*binding)));
        let changes = joined((21..=39).filter(|id| client.may_change(*id)));
        assert_eq!(
            [found, &asks, &changes, &usable(&client), &result],
            expected,
            "{at}"
        );
        assert_eq!(client.may_request(), found == "go", "{at}");
    }
    // Five in that file, and none in another.
    let old = table.contains("\na-sixth-live-allocation\t");
    assert_eq!(past_rule, if old { 5 } else { 0 });
    (cases, steps)
}

fn header(kind: ShellFileKind) -> ShellFileHeader {
    ShellFileHeader {
        kind,
        connection_epoch: GRANT.connection_epoch,
        submission_id: 0,
        // Only an event has one.
        sequence: u64::from(!matches!(
            kind,
            ShellFileKind::Outputs | ShellFileKind::Limits
        )),
    }
}

/// `facts` and then `id.generation` of each output.
fn outputs_file(text: &str) -> Vec<u8> {
    let (facts, rows) = text.split_once(':').unwrap();
    let outputs = list(rows)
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
        .collect();
    let record = ShellFileTransactionRecord {
        transaction: TransactionId::from_raw(1),
        record: ShellContentRecord::OutputFacts(ContentOutputFacts {
            grant: GRANT,
            facts_generation: facts.parse().unwrap(),
            outputs,
        }),
    };
    encode_shell_file_outputs(header(ShellFileKind::Outputs), &record).unwrap()
}

/// A granted result for `id.gen/output.gen/WxH/binding/role`, or its end.
fn result(held: &str, granted: bool) -> (Vec<u8>, TargetRole) {
    let [id, generation, output, of, width, height, binding, code] = numbers(held)[..] else {
        panic!("{held}")
    };
    let one = u32::from(granted);
    let size = [width as u32 * one, height as u32 * one];
    let value = ContentAllocationResult {
        grant: GRANT,
        allocation_request_id: one.into(),
        status: if granted { 1 } else { 4 },
        reason: if granted { 0 } else { 8 },
        output: ContentOutputId {
            id: output,
            generation: of,
        },
        allocation: ContentAllocationId { id, generation },
        parent: ContentAllocationId::default(),
        scale_generation: one.into(),
        logical: ContentLogicalRect {
            x: 0,
            y: 0,
            width: size[0],
            height: size[1],
        },
        pixel: ContentPixelRect {
            x: 0,
            y: 0,
            width: size[0],
            height: size[1],
        },
        scale_numerator: one,
        scale_denominator: one,
        allowed_reservation_extent: 0,
        margins: ContentMargins::default(),
        acknowledged_anchor: ContentPixelRect::default(),
    };
    let record = allocation::BoundRecord {
        value: ShellFileTransactionRecord {
            transaction: TransactionId::from_raw(1),
            record: ShellContentRecord::AllocationResult(value),
        },
        binding_generation: binding,
    };
    let header = header(ShellFileKind::AllocationResult);
    (
        allocation::encode_result(header, &record).unwrap(),
        role(code),
    )
}

/// Brings a new client to a whole state of the table, through its real inputs.
fn arrive(cells: &[&str]) -> Result<Client, Ended> {
    let [overlay, sources, highest, outputs, bindings, held, sp2d] = cells[..] else {
        panic!("{cells:?}")
    };
    let mut limits = limits();
    limits.max_bar_sources = sources.parse().unwrap();
    limits.base.max_overlays = overlay.parse().unwrap();
    let mut client = Client::new(&limits, CHANNEL).unwrap();
    let [highest_binding, highest_allocation] = numbers(highest)[..] else {
        panic!("{highest}")
    };
    let mut held: Vec<_> = list(held).collect();
    held.sort_by_key(|held| numbers(held)[0]);
    // An allocation that has come and gone, for the highest id. Between its two
    // results nothing is listed that could contradict it.
    if highest_allocation > held.last().map_or(0, |held| numbers(held)[0]) {
        let gone = format!("{highest_allocation}.1/99.1/1x1/99/1");
        for held in &held {
            let (event, role) = result(held, true);
            client.allocated(&event, role)?;
        }
        for granted in [true, false] {
            let (event, role) = result(&gone, granted);
            client.allocated(&event, role)?;
        }
    } else {
        for held in &held {
            let (event, role) = result(held, true);
            client.allocated(&event, role)?;
        }
    }
    if bindings != "-" {
        // An older file with the highest generation, if the real one lacks it.
        let file = bytes(bindings);
        let sp2d = if sp2d == "-" { "" } else { sp2d };
        let listed = OutputBindings::decode(&file, 3).ok().is_some_and(|b| {
            let mut rows = b.rows.iter().filter_map(|row| row.state.held());
            rows.any(|(generation, _)| generation == highest_binding)
        });
        if !listed && highest_binding != 0 {
            let mut older = OutputBindings::decode(&bytes(OLDER), 3).unwrap();
            // All that was live then: what the real file still lists, and the
            // highest one as the record or a grant names it.
            let real = OutputBindings::decode(&file, 3).map_or(vec![], |b| b.rows);
            let named = decode(&bytes(sp2d), true).ok().and_then(|d| {
                let mut targets = d.targets.into_iter();
                targets.find(|t| t.binding_generation == highest_binding)
            });
            let granted = held.iter().map(|h| numbers(h));
            let granted = granted.filter(|h| h[6] == highest_binding);
            let mut granted = granted.map(|h| ContentOutputId {
                id: h[2],
                generation: h[3],
            });
            let used = |source| {
                let mut rows = real.iter().filter_map(|row| row.state.held());
                rows.any(|(_, s)| s == source)
            };
            older.rows[0] = OutputBinding {
                output: named
                    .map(|t| t.output)
                    .or(granted.next_back())
                    .unwrap_or(older.rows[0].output),
                state: BindingState::Bound {
                    generation: highest_binding,
                    source: named
                        .map_or_else(|| (1..=3).find(|s| !used(*s)).unwrap(), |t| t.source),
                },
            };
            let live = real.into_iter().filter_map(|row| {
                let (generation, source) = row.state.held()?;
                let state = BindingState::Bound { generation, source };
                (generation < highest_binding).then_some(OutputBinding { state, ..row })
            });
            older.rows.extend(live);
            let pin = client.opened(File::OutputBindings, 1);
            client.read(pin, &older.encode(3).unwrap())?;
        }
        let pin = client.opened(File::OutputBindings, 2);
        client.read(pin, &file)?;
    }
    if outputs != "-" {
        let pin = client.opened(File::Outputs, 3);
        client.read(pin, &outputs_file(outputs))?;
    }
    if sp2d != "-" {
        client.discovered(&bytes(sp2d))?;
    }
    Ok(client)
}

/// Facts 1, revision 1 and one row, which is replaced.
const OLDER: &str = "780000000100090029000000000000000000000000000000000000000000000001000000000000002900000000000000\
2a00000000000000010000000000000001000000000000000100000000000000630000000000000001000000000000000100000000000000\
01000000010000000000000000000000";

/// An `ObjectPublished` event, or `None` where the facts would be 0.
fn announcement(file: File, facts: u64, qid: u64) -> Vec<u8> {
    let object = match file {
        File::Outputs => ShellFileKind::Outputs,
        File::OutputBindings => ShellFileKind::OutputBindings,
    };
    let value = ShellFileObjectPublished {
        object,
        generation: facts,
        qid,
    };
    let body = encode_shell_file_object_published_body_at_revision(value, REVISION).unwrap();
    encode_shell_file_record(header(ShellFileKind::ObjectPublished), &body).unwrap()
}

/// The steps of one order of announcements, opens and reads.
fn follow(name: &str, steps: &str) {
    let mut client = new_client();
    let mut open: [Option<(Pin, Vec<u8>, u64)>; 2] = [None, None];
    let mut announced = [0, 0];
    for (at, step) in steps.split(", ").enumerate() {
        let words: Vec<_> = step.split(' ').collect();
        let file = [File::Outputs, File::OutputBindings][usize::from(words[1] == "b")];
        let listed = words.last().unwrap();
        let (input, older) = match words[0] {
            "announce" => {
                let facts = words[2].parse().unwrap();
                announced[file as usize] = facts;
                // No row says which object it is, so each has a qid of its own.
                let event = announcement(file, facts, 1000 + at as u64);
                (client.announced(&event), false)
            }
            "open" => {
                let text = words[2];
                let mut at = numbers(text.trim_end_matches(char::is_alphabetic));
                at.resize(2, 0);
                let other = text.ends_with('x');
                let qid = at[0] * 10 + at[1] + u64::from(other) * 500;
                let data = match (file, text) {
                    (_, "malformed") => vec![0; 8],
                    (_, "foreign") => {
                        let mut file = outputs_file("9:1.3");
                        // The content epoch of the grant.
                        file[48] += 1;
                        file
                    }
                    (File::Outputs, _) => outputs_file(&format!("{}:", at[0])),
                    (File::OutputBindings, _) => {
                        let mut value = OutputBindings::decode(&bytes(OLDER), 3).unwrap();
                        value.rows.truncate(usize::from(other));
                        (value.facts_generation, value.bindings_revision) = (at[0], at[1]);
                        value.encode(3).unwrap()
                    }
                };
                open[file as usize] = Some((client.opened(file, qid), data, at[0]));
                continue;
            }
            "read" => {
                let (pin, data, facts) = open[file as usize].take().unwrap();
                (client.read(pin, &data), facts < announced[file as usize])
            }
            _ => panic!("{step}"),
        };
        // A pair of files that contradict each other is not the matter here.
        assert_eq!(input.is_err(), *listed == "end", "{name}: {step} {input:?}");
        if input.is_ok() && words[0] == "read" {
            assert_eq!(older, *listed == "again", "{name}: {step}");
            assert!(!older || client.to_read().is_some(), "{name}: {step}");
        }
    }
}

#[test]
fn the_state_gives_the_answers_of_the_joined_table() {
    let mut seen = [0; 3];
    for line in include_str!("fixtures/shell_r22_joined.tsv").lines() {
        if line.starts_with('#') {
            continue;
        }
        let cells: Vec<_> = line.split('\t').collect();
        match cells[0] {
            "state" => {
                let [_, name, verdict, cause, ask, use_now, requests, ..] = cells[..] else {
                    panic!("{line}")
                };
                seen[0] += 1;
                let client = match arrive(&cells[7..]) {
                    Ok(client) => client,
                    Err(ended) => {
                        assert_eq!(verdict, "end", "{name}: {ended:?}");
                        let malformed = cause == "malformed";
                        let foreign = cause == "foreign"
                            || name.starts_with("bindings-of-another-")
                                && name != "bindings-of-another-kind";
                        if cause != "object" || foreign {
                            let found = (
                                matches!(ended, Ended::Malformed(_)),
                                ended == Ended::Foreign,
                            );
                            assert_eq!(found, (malformed, foreign), "{name}: {ended:?}");
                        }
                        continue;
                    }
                };
                let found = match client.to_read() {
                    None => "go",
                    Some(File::Outputs) => "read-outputs",
                    Some(File::OutputBindings) => "read-bindings",
                };
                assert_eq!(found, verdict, "{name}");
                let asks = joined((1..=5).filter(|binding| client.may_ask(*binding)));
                assert_eq!([&asks, &usable(&client)], [ask, use_now], "{name}");
                assert_eq!(client.may_request(), requests == "all", "{name}");
            }
            "feed" => {
                seen[1] += 1;
                follow(cells[1], cells[2]);
            }
            // `shell_r22_loans.rs` runs these.
            "close" => seen[2] += 1,
            _ => panic!("{line}"),
        }
    }
    assert_eq!(seen, [88, 27, 8]);
}

/// Checks that the shared steps reach only together with another one.
#[test]
fn each_check_holds_without_the_others() {
    const B: &str = "22.1/2.1/48x32/2/1";
    let bar = |held: &str| result(held, true).0;
    let fresh = || {
        let mut client = new_client();
        client.allocated(&bar(B), TargetRole::Bar).unwrap();
        client
    };
    // No file and no record is read, so nothing else can object.
    for (held, role) in [
        ("22.2/2.1/48x32/2/1", TargetRole::Popout),
        ("22.2/1.3/48x32/2/1", TargetRole::Bar),
    ] {
        let mut client = fresh();
        let changed = client.allocated(&bar(held), role);
        assert_eq!(changed, Err(Ended::Contradicts), "{held}");
    }

    // A refused change can name the allocation, which stays as it was.
    let mut client = fresh();
    let (mut refused, role) = result(B, false);
    // The request id and the status.
    (refused[56], refused[64]) = (1, 2);
    client.allocated(&refused, role).unwrap();
    client.allocated(&bar("22.2/2.1/50x32/2/1"), role).unwrap();

    // Another connection in the envelope, and another grant in the body.
    for at in [8, 48] {
        let mut client = new_client();
        let mut foreign = bar(B);
        foreign[at] += 1;
        let read = client.allocated(&foreign, TargetRole::Bar);
        assert_eq!(read, Err(Ended::Foreign), "{at}");
    }

    // A popout does not take the place of a bar on its output.
    let mut client = new_client();
    client.allocated(&bar(B), TargetRole::Popout).unwrap();
    let next = client.allocated(&bar("23.1/2.1/48x32/2/1"), TargetRole::Bar);
    assert_eq!(next, Ok(()));

    // An object under the qid of the last one, after a newer announcement.
    let mut client = new_client();
    let pin = client.opened(File::Outputs, 1);
    client.read(pin, &outputs_file("9:1.3")).unwrap();
    client
        .announced(&announcement(File::Outputs, 10, 3))
        .unwrap();
    let pin = client.opened(File::Outputs, 1);
    let read = client.read(pin, &outputs_file("10:1.3"));
    assert_eq!(read, Err(Ended::Contradicts));

    // A binding that a later file no longer lists is old, and not yet to come.
    let mut client = fresh();
    let mut file = OutputBindings::decode(&bytes(OLDER), 3).unwrap();
    file.rows[0].state = BindingState::Bound {
        generation: 2,
        source: 1,
    };
    for (revision, rows) in [(1, 1), (2, 0)] {
        file.bindings_revision = revision;
        file.rows.truncate(rows);
        file.rows.iter_mut().for_each(|row| {
            row.output = ContentOutputId {
                id: 2,
                generation: 1,
            };
        });
        let pin = client.opened(File::OutputBindings, revision);
        client.read(pin, &file.encode(3).unwrap()).unwrap();
    }
    let mut sp2d = b"SP2D".to_vec();
    sp2d.extend(104u32.to_le_bytes());
    for word in [41, 42, 43, 1, 22, 1, 2, 1, 48, 32, 2, 1 | 1u64 << 32] {
        sp2d.extend(word.to_le_bytes());
    }
    client.discovered(&sp2d).unwrap();
    assert_eq!(client.record().unwrap().matching().rows, [Row::Stale]);
}

#[test]
fn an_overlay_needs_the_bit_and_the_limit() {
    let overlay = shell_r20::CONTENT_OVERLAY;
    let header = header(ShellFileKind::Limits);
    let with = |max_overlays| {
        let mut base = limits().base;
        if max_overlays == 1 {
            (base.max_overlays, base.max_overlay_extent_px) = (1, 64);
            (base.max_overlay_bytes, base.overlay_lifetime_ms) = (16384, 5000);
        }
        base
    };
    // The bit alone is not enough, and the decoder refuses the limit alone.
    for (extensions, max_overlays, allowed) in
        [(0, 0, false), (overlay, 0, false), (overlay, 1, true)]
    {
        let file = with(max_overlays).encode(header, extensions).unwrap();
        let limits = Limits {
            base: shell_r20::Limits::decode(&file, extensions).unwrap(),
            max_bar_sources: 3,
        };
        let at = format!("{extensions:#x} {max_overlays}");
        let fresh = || {
            let mut client = Client::new(&limits, CHANNEL).unwrap();
            let (bar, role) = result("21.1/1.3/64x32/1/1", true);
            client.allocated(&bar, role).unwrap();
            client
        };
        let (grant, role) = result("22.1/1.3/16x16/1/4", true);
        assert_eq!(fresh().allocated(&grant, role).is_ok(), allowed, "{at}");

        let rows: [[u64; 8]; 2] = [
            [21, 1, 1, 3, 64, 32, 1, 1 | 1 << 32],
            [22, 1, 1, 3, 16, 16, 1, 1 | 4 << 32],
        ];
        let size = 40 + 64 * rows.len() as u64;
        let magic = u64::from(u32::from_le_bytes(*b"SP2D"));
        let prefix = [magic | size << 32, 41, 42, CHANNEL, rows.len() as u64];
        let words = prefix.iter().chain(rows.iter().flatten());
        let record: Vec<u8> = words.flat_map(|word| word.to_le_bytes()).collect();
        assert_eq!(fresh().discovered(&record).is_ok(), allowed, "{at}");
    }
    let file = with(1).encode(header, overlay).unwrap();
    assert!(shell_r20::Limits::decode(&file, 0).is_err());

    for sources in [0, 4] {
        let mut limits = limits();
        limits.max_bar_sources = sources;
        assert!(Client::new(&limits, CHANNEL).is_none());
    }
}

/// The shared table of requests and results. Every request is compared whole.
#[test]
fn each_result_answers_its_request() {
    let table = include_str!("fixtures/shell_r22_requests.tsv");
    let (mut client, mut pin, mut steps, mut cases) = (new_client(), None, 0, 0);
    let lines: Vec<_> = table
        .lines()
        .filter(|line| !line.starts_with('#'))
        .collect();
    for (row, line) in lines.iter().enumerate() {
        let cells: Vec<_> = line.split('\t').collect();
        let [name, action, args, hex, answer] = cells[..] else {
            panic!("{line}")
        };
        let at = format!("{name}: {action} {args}");
        let data = if hex == "-" { vec![] } else { bytes(hex) };
        // Margins are signed.
        let n: Vec<i64> = args.split(' ').filter_map(|n| n.parse().ok()).collect();
        steps += 1;
        let ended = match action {
            "negotiated" => {
                let mut limits = limits();
                limits.max_bar_sources = 2;
                let content = &mut limits.base.base;
                content.max_allocations_total = 16;
                content.max_allocations_per_output = 4;
                content.max_pending_allocation_requests = n[0] as u32;
                (content.max_width_px, content.max_height_px) = (n[1] as u32, n[2] as u32);
                content.max_resource_bytes = n[3] as u64;
                content.max_popout_extent_px = n[4] as u32;
                content.max_margin_logical = n[5] as u32;
                content.max_popouts_per_output = n[6] as u32;
                client = Client::new(&limits, CHANNEL).unwrap();
                cases += 1;
                continue;
            }
            "announced" => client.announced(&data).err(),
            "opened" => {
                // The read, which comes next for this file, has the qid.
                let read = format!("read\t{args} ");
                let next = lines[row..].iter().find_map(|line| line.split_once(&read));
                let (qid, _) = next.unwrap().1.split_once('\t').unwrap();
                let file = [File::Outputs, File::OutputBindings][n[0] as usize - 1];
                pin = Some(client.opened(file, qid.parse().unwrap()));
                None
            }
            "read" => client.read(pin.take().unwrap(), &data).err(),
            "refused" => {
                client.refused(n[0] as u64);
                None
            }
            "result" => client.answered(&data).err(),
            "ask" => {
                let (operation, role) = (n[1], n[2]);
                let ask = Ask {
                    transaction: TransactionId::from_raw(n[0] as u64),
                    want: match (operation, role) {
                        (1, 1) => Want::Bar(n[4] as u64),
                        (1, 2) => Want::Popout(n[6] as u64),
                        (2, _) => Want::Change(n[5] as u64),
                        (3, _) => Want::Release(n[5] as u64),
                        // `Want` has no such operation or role.
                        _ => {
                            assert_eq!(answer, "bad", "{at}");
                            continue;
                        }
                    },
                    edge: n[3] as u16,
                    parent_presentation_epoch: n[7] as u64,
                    anchor: ContentPixelRect {
                        x: n[8] as i32,
                        y: n[9] as i32,
                        width: n[10] as u32,
                        height: n[11] as u32,
                    },
                    width: n[12] as u32,
                    height: n[13] as u32,
                    margins: ContentMargins {
                        top: n[14] as i16,
                        right: n[15] as i16,
                        bottom: n[16] as i16,
                        left: n[17] as i16,
                    },
                };
                let found = match client.draft(&ask) {
                    Ok(draft) => {
                        client.asked(&draft);
                        let mut header = header(ShellFileKind::AllocationRequest);
                        (header.submission_id, header.sequence) = (1, 0);
                        let mut sent = encode_request(header, &draft).unwrap();
                        sent[16..24].fill(0);
                        assert_eq!(sent, data, "{at}");
                        "sent"
                    }
                    Err(NotAsked::NotNow) => "no",
                    Err(NotAsked::Malformed(_)) => "bad",
                };
                assert_eq!(found, answer, "{at}");
                continue;
            }
            _ => panic!("{at}"),
        };
        assert_eq!(if ended.is_some() { "end" } else { "ok" }, answer, "{at}");
        assert_eq!(ended.as_ref(), client.ended(), "{at}");
    }
    assert_eq!((cases, steps), (111, 1211));
}
