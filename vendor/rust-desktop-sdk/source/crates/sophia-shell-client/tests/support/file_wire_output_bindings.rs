//! Draft shell revision 22: kind 9 is announced, and `output-bindings` is opened
//! and read, only when that revision was negotiated. The host is scripted.
use super::*;
use sophia_9p_client::pipeline::{Pipeline, PipelineLimits};
use sophia_shell_client::Connecting;
use sophia_shell_protocol::shell_r22::{BindingState::*, *};

const EPOCH: u64 = 17;
const GRANT: ContentGrant = ContentGrant {
    connection_epoch: EPOCH,
    content_grant_epoch: 3,
};
const NODE: &str = "output-bindings";
const BARS: Profile = Profile {
    role: "bar",
    revision: 22,
    capabilities: selection::BASE | 2,
    limits_published: true,
};

fn limits(bytes: &mut Vec<u8>) {
    let mut base = ContentLimits::prototype(GRANT);
    base.max_popout_extent_px = 2048;
    *bytes = selection::Limits {
        base: shell_r20::Limits {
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
        },
        max_bar_sources: 2,
    }
    .encode(object_header(ShellFileKind::Limits, EPOCH), 0)
    .unwrap();
}

fn attach(
    profile: Profile,
    options: ShellClientOptions,
    limits: fn(&mut Vec<u8>),
) -> (Result<ShellConnection, ShellClientError>, Peer) {
    let path = socket_path();
    let _ = std::fs::remove_file(&path);
    let listener = UnixListener::bind(&path).unwrap();
    let base = ContentLimits::prototype(GRANT);
    let peer = std::thread::spawn(move || {
        Peer::handshake_with_edits(listener, profile, base, |_| {}, limits)
    });
    // `connect_files` refuses the pull capabilities where they are built in.
    let mut pipeline = Pipeline::connect(&path, PipelineLimits::default(), WAIT).unwrap();
    let (tag, root) = pipeline.attach(&[], &[]).unwrap();
    pipeline.wait(tag, Instant::now() + WAIT).unwrap();
    let connection = ShellConnection::from_attached(pipeline, root, options);
    let mut peer = peer.join().unwrap();
    std::fs::remove_file(path).unwrap();
    peer.reset_logs();
    (connection, peer)
}

fn open() -> (ShellConnection, Peer) {
    let (connection, peer) = attach(BARS, ShellClientOptions::panel_outputs(WAIT), limits);
    (connection.unwrap(), peer)
}

/// Output 1 is bound to source `source`.
fn bindings(facts_generation: u64, bindings_revision: u64, source: u32) -> OutputBindings {
    OutputBindings {
        transaction: tx(70),
        grant: GRANT,
        facts_generation,
        bindings_revision,
        rows: vec![OutputBinding {
            output: output(),
            state: Bound {
                generation: bindings_revision,
                source,
            },
        }],
    }
}

fn announcement(peer: &mut Peer, object: u16, facts: u64, qid: u64) -> u64 {
    let mut body = u64::from(object).to_le_bytes().to_vec();
    body.extend(facts.to_le_bytes());
    body.extend(qid.to_le_bytes());
    let sequence = peer.next_sequence();
    let event = peer.event(ShellFileKind::ObjectPublished, &body);
    peer.push(event);
    sequence
}

fn announce(peer: &mut Peer, value: &OutputBindings, qid: u64) -> u64 {
    publish(peer, NODE, qid, value.encode(3).unwrap(), usize::MAX);
    announcement(peer, OUTPUT_BINDINGS, value.facts_generation, qid)
}

fn take(connection: &mut ShellConnection, peer: &mut Peer) -> OutputBindings {
    next(connection, peer, ShellConnection::take_output_bindings)
}

fn until_acked(connection: &mut ShellConnection, peer: &mut Peer, sequence: u64) {
    drive(connection, peer, |_, peer| {
        peer.acks.iter().any(|ack| ack.sequence == sequence)
    })
    .unwrap();
}

/// The facts do not change, so only the qid tells the publications apart.
#[test]
fn new_bindings_under_the_same_facts_are_read_again() {
    let (mut connection, mut peer) = open();
    for (revision, source) in [(1, 1), (2, 2)] {
        let value = bindings(5, revision, source);
        let sequence = announce(&mut peer, &value, 100 + revision);
        assert_eq!(take(&mut connection, &mut peer), value);
        until_acked(&mut connection, &mut peer, sequence);
    }
    assert_eq!(peer.walk_count(NODE), 2);
    assert_eq!(connection.take_output_bindings(), Ok(None));
}

/// The first fid keeps its own bytes to the end. It is closed before the second
/// open, which the host would otherwise refuse with `EBUSY`.
#[test]
fn a_pinned_first_open_outlives_a_republication_and_then_reopens() {
    let (mut connection, mut peer) = open();
    let first = bindings(5, 1, 1);
    let second = bindings(5, 2, 2);
    peer.hold_object_reads = true;
    let one = announce(&mut peer, &first, 101);
    drive(&mut connection, &mut peer, |_, peer| !peer.opens.is_empty()).unwrap();
    let two = announce(&mut peer, &second, 102);
    for _ in 0..8 {
        connection.poll_io().unwrap();
        peer.pump();
    }
    assert_eq!(peer.opens, [(NODE.to_owned(), 101)]);
    assert!(peer.acks.iter().all(|ack| ack.sequence < one));
    peer.release_object_reads();
    assert_eq!(take(&mut connection, &mut peer), first);
    assert_eq!(take(&mut connection, &mut peer), second);
    until_acked(&mut connection, &mut peer, two);
    assert_eq!(peer.opens, [(NODE.to_owned(), 101), (NODE.to_owned(), 102)]);
}

/// The open finds a newer object than the one announced so far.
#[test]
fn a_newer_qid_delivers_nothing_until_it_is_announced() {
    let (mut connection, mut peer) = open();
    let second = bindings(5, 2, 2);
    publish(&mut peer, NODE, 102, second.encode(3).unwrap(), usize::MAX);
    let one = announcement(&mut peer, OUTPUT_BINDINGS, 5, 101);
    drive(&mut connection, &mut peer, |_, peer| peer.clunks > 0).unwrap();
    for _ in 0..8 {
        connection.poll_io().unwrap();
        peer.pump();
    }
    assert_eq!(connection.take_output_bindings(), Ok(None));
    assert!(peer.acks.iter().all(|ack| ack.sequence < one));
    let two = announcement(&mut peer, OUTPUT_BINDINGS, 5, 102);
    assert_eq!(take(&mut connection, &mut peer), second);
    until_acked(&mut connection, &mut peer, two);
}

/// A reader that is late sees the newest only. A skipped revision is no fault.
#[test]
fn a_newer_publication_replaces_one_not_taken() {
    let (mut connection, mut peer) = open();
    for revision in [1, 3] {
        let sequence = announce(&mut peer, &bindings(5, revision, 1), 100 + revision);
        until_acked(&mut connection, &mut peer, sequence);
    }
    assert_eq!(
        connection.take_output_bindings(),
        Ok(Some(bindings(5, 3, 1)))
    );
    assert_eq!(connection.take_output_bindings(), Ok(None));
}

#[test]
fn a_file_of_other_facts_or_an_unfunded_source_ends_the_connection() {
    let good = bindings(5, 1, 1).encode(3).unwrap();
    // The shared rows have the epochs and the grant. Facts, source 3 of 2.
    for edits in [&[(56, 6)][..], &[(108, 3)]] {
        let (mut connection, mut peer) = open();
        let mut bytes = good.clone();
        for &(at, value) in edits {
            bytes[at] = value;
        }
        publish(&mut peer, NODE, 101, bytes, usize::MAX);
        announcement(&mut peer, OUTPUT_BINDINGS, 5, 101);
        fail(&mut connection, &mut peer);
        assert!(peer.acks.is_empty(), "{edits:?} was acknowledged");
    }
}

#[test]
fn revisions_and_facts_never_go_back() {
    for (facts, revision) in [(5, 2), (5, 1), (4, 3)] {
        let (mut connection, mut peer) = open();
        announce(&mut peer, &bindings(5, 2, 1), 101);
        take(&mut connection, &mut peer);
        announce(&mut peer, &bindings(facts, revision, 1), 102);
        fail(&mut connection, &mut peer);
    }
}

/// The caller may ask for a publication again. It must still be the same one.
#[test]
fn the_same_publication_can_be_read_twice() {
    let (mut connection, mut peer) = open();
    let value = bindings(5, 2, 1);
    announce(&mut peer, &value, 101);
    assert_eq!(take(&mut connection, &mut peer), value);
    let again = ShellFileObjectPublished {
        object: ShellFileKind::OutputBindings,
        generation: 5,
        qid: 101,
    };
    assert_eq!(connection.prefetch_snapshot(again), Ok(true));
    assert_eq!(take(&mut connection, &mut peer), value);
    publish(
        &mut peer,
        NODE,
        101,
        bindings(5, 3, 1).encode(3).unwrap(),
        usize::MAX,
    );
    assert_eq!(connection.prefetch_snapshot(again), Ok(true));
    // One qid with two contents is a contradiction, whoever asked.
    fail(&mut connection, &mut peer);
    assert!(connection.snapshot_failure().is_none());
    assert_eq!(connection.take_output_bindings(), Ok(None));
}

#[test]
fn without_the_revision_kind_nine_is_refused_and_never_opened() {
    for profile in [
        bar(SOPHIA_SHELL_CAPABILITY_VIEW_INDICATORS),
        Profile {
            revision: 10,
            ..bar(SOPHIA_SHELL_CAPABILITY_FOCUSED_LABEL)
        },
        dock(),
    ] {
        let (mut connection, mut peer) = connect(profile);
        announce(&mut peer, &bindings(5, 1, 1), 101);
        fail(&mut connection, &mut peer);
        assert_eq!(peer.walk_count(NODE), 0, "revision {}", profile.revision);
        assert!(peer.opens.is_empty() && peer.acks.is_empty());
        // Nor can the caller ask for it.
        let (mut connection, _peer) = connect(profile);
        let request = ShellFileObjectPublished {
            object: ShellFileKind::OutputBindings,
            generation: 5,
            qid: 101,
        };
        assert!(connection.prefetch_snapshot(request).is_err());
    }
}

#[test]
fn only_the_exact_answer_opens_the_connection() {
    let offer = ShellClientOptions::panel_outputs(WAIT);
    let refused = [
        Profile {
            revision: 20,
            ..BARS
        },
        Profile {
            capabilities: BARS.capabilities & !(1 << 34),
            ..BARS
        },
        Profile {
            capabilities: BARS.capabilities | selection::TARGET_POINTER,
            ..BARS
        },
        Profile {
            capabilities: selection::BASE,
            ..BARS
        },
        Profile {
            limits_published: false,
            ..BARS
        },
    ];
    for profile in refused {
        let (connection, _peer) = attach(profile, offer, limits);
        assert!(connection.is_err(), "{profile:?}");
    }
    // The Limits of revision 13 do not say how many sources there are.
    let (connection, _peer) = attach(BARS, offer, |_| {});
    assert!(connection.is_err());
}

/// The client has no request of this revision yet, so it sends none.
#[test]
fn the_connection_reads_only() {
    let (mut connection, mut peer) = open();
    let refused = connection.enqueue_content(tx(1), &demand(1));
    assert_eq!(refused.err(), Some(ShellClientError::UnsupportedOnWire));
    let permit = permit(&mut peer);
    peer.push(permit);
    fail(&mut connection, &mut peer);
    assert!(peer.transactions.is_empty());
}

// ---- the bytes that both SDKs share ----

struct Row {
    name: &'static str,
    record: &'static str,
    session: &'static str,
    accept: bool,
    bytes: Vec<u8>,
}

fn rows() -> Vec<Row> {
    include_str!("../../../sophia-shell-protocol/tests/fixtures/shell_r22_objects.tsv")
        .lines()
        .filter(|line| !line.starts_with('#'))
        .map(|line| {
            let cells: Vec<_> = line.split('\t').collect();
            let [name, _, record, session, result, hex] = cells[..] else {
                panic!("{line}")
            };
            Row {
                name,
                record,
                session,
                accept: result == "accept",
                bytes: (0..hex.len())
                    .step_by(2)
                    .map(|at| u8::from_str_radix(&hex[at..at + 2], 16).unwrap())
                    .collect(),
            }
        })
        .collect()
}

fn shared(name: &str) -> Vec<u8> {
    rows()
        .into_iter()
        .find(|row| row.name == name)
        .unwrap()
        .bytes
}

fn open_shared() -> (ShellConnection, Peer) {
    let (connection, peer) = attach(BARS, ShellClientOptions::panel_outputs(WAIT), |bytes| {
        *bytes = shared("limits");
    });
    (connection.unwrap(), peer)
}

/// The whole story in one journal: bindings change, then the outputs too.
#[test]
fn the_shared_journal_is_read_in_order() {
    let (mut connection, mut peer) = open_shared();
    assert!(matches!(
        next(&mut connection, &mut peer, ShellConnection::take_content),
        (_, ShellContentRecord::Limits(_))
    ));
    for (sequence, say, node, file, qid) in [
        (3, "say-outputs-5", "outputs", "outputs-5", 0x501),
        (4, "say-bindings-1", NODE, "bindings-1", 0x901),
        (5, "say-bindings-2", NODE, "bindings-2", 0x902),
        (6, "say-outputs-6", "outputs", "outputs-6", 0x601),
        (7, "say-bindings-3", NODE, "bindings-3", 0x903),
    ] {
        let bytes = shared(file);
        publish(&mut peer, node, qid, bytes.clone(), usize::MAX);
        peer.push(shared(say));
        if node == NODE {
            let value = take(&mut connection, &mut peer);
            assert_eq!(value.encode(3).unwrap(), bytes, "{file}");
        } else {
            let (_, record) = next(&mut connection, &mut peer, ShellConnection::take_content);
            assert!(matches!(record, ShellContentRecord::OutputFacts(_)));
        }
        until_acked(&mut connection, &mut peer, sequence);
    }
}

#[test]
fn every_shared_record_that_is_refused_ends_the_connection() {
    let mut seen = 0;
    for row in rows() {
        if row.accept || row.session != "bar-22" {
            continue;
        }
        seen += 1;
        let (mut connection, mut peer) = open_shared();
        if row.record == "announce" {
            publish(&mut peer, NODE, 0x901, shared("bindings-1"), usize::MAX);
            peer.push(row.bytes);
        } else {
            publish(&mut peer, NODE, 0x901, row.bytes, usize::MAX);
            announcement(&mut peer, OUTPUT_BINDINGS, 5, 0x901);
        }
        fail(&mut connection, &mut peer);
        assert!(peer.acks.is_empty(), "{} was acknowledged", row.name);
        assert_eq!(
            peer.opens.is_empty(),
            row.record == "announce",
            "{}",
            row.name
        );
    }
    assert_eq!(seen, 12);
}

/// Limits are read once, while attaching, and never change.
#[test]
fn an_announcement_of_limits_ends_the_connection() {
    let (mut connection, mut peer) = open();
    announcement(&mut peer, ShellFileKind::Limits as u16, 5, 0x101);
    fail(&mut connection, &mut peer);
    assert!(peer.opens.is_empty() && peer.acks.is_empty());
}

#[test]
fn an_offer_that_is_not_exact_or_cannot_be_kept_is_never_sent() {
    let offer = ShellClientOptions::panel_outputs(WAIT);
    for (offer, role) in [
        (offer, "dock"),
        (
            ShellClientOptions {
                minimum_revision: 20,
                ..offer
            },
            "bar",
        ),
        (
            ShellClientOptions {
                required_capabilities: selection::BASE | selection::TARGET_POINTER,
                ..offer
            },
            "bar",
        ),
    ] {
        let (connection, peer) = attach(Profile { role, ..BARS }, offer, limits);
        assert!(connection.is_err());
        assert!(peer.transactions.is_empty());
    }
    // The non-blocking path cannot read these Limits.
    let (ours, _theirs) = std::os::unix::net::UnixStream::pair().unwrap();
    let refused = Connecting::direct(ours, PipelineLimits::default(), offer, 0, 2000);
    assert_eq!(refused.err(), Some(ShellClientError::UnsupportedOnWire));
}

#[test]
fn a_gap_in_the_journal_ends_the_connection() {
    let (mut connection, mut peer) = open();
    peer.take_sequence();
    announce(&mut peer, &bindings(5, 1, 1), 101);
    fail(&mut connection, &mut peer);
    assert!(peer.acks.is_empty() && peer.opens.is_empty());
}

/// The shared second read: the same qid comes back with other facts.
#[test]
fn one_qid_cannot_carry_other_facts() {
    let row = rows().into_iter().find(|row| row.name == "reused-qid");
    let row = row.unwrap();
    assert!(!row.accept && row.session == "bar-22-read");
    let (mut connection, mut peer) = open_shared();
    publish(&mut peer, NODE, 0x901, shared("bindings-1"), usize::MAX);
    let first = announcement(&mut peer, OUTPUT_BINDINGS, 5, 0x901);
    take(&mut connection, &mut peer);
    until_acked(&mut connection, &mut peer, first);
    publish(&mut peer, NODE, 0x901, row.bytes, usize::MAX);
    let second = announcement(&mut peer, OUTPUT_BINDINGS, 6, 0x901);
    fail(&mut connection, &mut peer);
    assert_eq!(connection.take_output_bindings(), Ok(None));
    assert!(peer.acks.iter().all(|ack| ack.sequence < second));
}

// ---- both feeds together: may a bar be asked for? The C SDK runs the same. ----

/// The bindings of the shared rows on which a bar may be asked for.
fn asks(connection: &ShellConnection) -> Vec<u64> {
    (1..=9).filter(|g| connection.may_ask_for_bar(*g)).collect()
}

fn serve(peer: &mut Peer, node: &str, qid: u64, file: &str) {
    publish(peer, node, qid, shared(file), usize::MAX);
}

/// Publishes, announces and reads one shared file.
fn told(connection: &mut ShellConnection, peer: &mut Peer, say: &str, qid: u64, file: &str) {
    let node = if qid >> 8 == 9 { NODE } else { "outputs" };
    serve(peer, node, qid, file);
    peer.push(shared(say));
    if node == NODE {
        take(connection, peer);
    } else {
        outputs_taken(connection, peer);
    }
}

fn outputs_taken(connection: &mut ShellConnection, peer: &mut Peer) {
    loop {
        let (_, record) = next(connection, peer, ShellConnection::take_content);
        if matches!(record, ShellContentRecord::OutputFacts(_)) {
            return;
        }
    }
}

fn outputs_read(connection: &mut ShellConnection, peer: &mut Peer) {
    told(connection, peer, "say-outputs-5", 0x501, "outputs-5");
    assert_eq!(asks(connection), []);
}

/// `Outputs` at facts 5 and the first bindings, with one bound output.
fn fresh() -> (ShellConnection, Peer) {
    let (mut connection, mut peer) = open_shared();
    outputs_read(&mut connection, &mut peer);
    told(
        &mut connection,
        &mut peer,
        "say-bindings-1",
        0x901,
        "bindings-1",
    );
    assert_eq!(asks(&connection), [1]);
    (connection, peer)
}

fn a_few_passes(connection: &mut ShellConnection, peer: &mut Peer) {
    for _ in 0..8 {
        connection.poll_io().unwrap();
        peer.pump();
    }
}

#[test]
fn a_bar_may_be_asked_for_only_when_both_files_agree() {
    let (mut connection, mut peer) = open_shared();
    // Newer facts in one file only, and then in both.
    for (kind, facts, qid, file, bound) in [
        (
            ShellFileKind::Outputs as u16,
            5,
            0x501,
            "outputs-5",
            &[][..],
        ),
        (OUTPUT_BINDINGS, 5, 0x902, "bindings-2", &[1, 2]),
        (ShellFileKind::Outputs as u16, 6, 0x601, "outputs-6", &[]),
        (OUTPUT_BINDINGS, 6, 0x903, "bindings-3", &[1, 2, 3]),
    ] {
        if kind == OUTPUT_BINDINGS {
            serve(&mut peer, NODE, qid, file);
            announcement(&mut peer, kind, facts, qid);
            take(&mut connection, &mut peer);
        } else {
            serve(&mut peer, "outputs", qid, file);
            announcement(&mut peer, kind, facts, qid);
            outputs_taken(&mut connection, &mut peer);
        }
        assert_eq!(asks(&connection), bound, "{file}");
    }
    assert!(peer.transactions.is_empty());
    // A connection that is gone asks for nothing.
    drop(peer);
    let deadline = Instant::now() + WAIT;
    while connection.poll_io().is_ok() {
        assert!(Instant::now() < deadline);
    }
    assert_eq!(asks(&connection), []);
}

/// The announcement waits behind the file that is being read.
#[test]
fn newer_outputs_block_while_their_announcement_still_waits() {
    let (mut connection, mut peer) = fresh();
    serve(&mut peer, NODE, 0x902, "bindings-2");
    peer.hold_object_reads = true;
    peer.push(shared("say-bindings-2"));
    drive(&mut connection, &mut peer, |_, peer| peer.opens.len() == 3).unwrap();
    serve(&mut peer, "outputs", 0x601, "outputs-6");
    peer.push(shared("say-outputs-6"));
    a_few_passes(&mut connection, &mut peer);
    peer.release_object_reads();
    take(&mut connection, &mut peer);
    assert_eq!(asks(&connection), []);
    outputs_taken(&mut connection, &mut peer);
    assert_eq!(asks(&connection), []);
    told(
        &mut connection,
        &mut peer,
        "say-bindings-3",
        0x903,
        "bindings-3",
    );
    assert_eq!(asks(&connection), [1, 2, 3]);
}

/// The caller keeps the event back, and it counts all the same.
#[test]
fn an_announcement_counts_before_the_caller_consumes_it() {
    let (mut connection, mut peer) = fresh();
    connection.set_automatic_event_delivery(false).unwrap();
    serve(&mut peer, NODE, 0x902, "bindings-2");
    peer.push(shared("say-bindings-2"));
    drive(&mut connection, &mut peer, |connection, _| {
        connection.journal_event().is_some()
    })
    .unwrap();
    assert_eq!(asks(&connection), []);
    assert_eq!(connection.consume_journal_event(), Ok(true));
    take(&mut connection, &mut peer);
    assert_eq!(asks(&connection), [1, 2]);
}

#[test]
fn a_newer_announcement_blocks_until_its_file_is_read() {
    let (mut connection, mut peer) = fresh();
    serve(&mut peer, NODE, 0x902, "bindings-2");
    peer.hold_object_reads = true;
    peer.push(shared("say-bindings-2"));
    drive(&mut connection, &mut peer, |_, peer| peer.opens.len() == 3).unwrap();
    a_few_passes(&mut connection, &mut peer);
    assert_eq!(asks(&connection), []);
    peer.release_object_reads();
    take(&mut connection, &mut peer);
    assert_eq!(asks(&connection), [1, 2]);
    assert!(peer.transactions.is_empty());
}

/// The caller keeps a repeated announcement back, which changes nothing. The
/// newer one behind it is received but not handled, and blocks all the same.
#[test]
fn an_announcement_behind_a_held_event_blocks_too() {
    const OUTPUTS: u16 = ShellFileKind::Outputs as u16;
    for (kind, facts, qid) in [(OUTPUT_BINDINGS, 5, 0x902), (OUTPUTS, 6, 0x601)] {
        let (mut connection, mut peer) = open_shared();
        serve(&mut peer, "outputs", 0x501, "outputs-5");
        announcement(&mut peer, OUTPUTS, 5, 0x501);
        serve(&mut peer, NODE, 0x901, "bindings-1");
        announcement(&mut peer, OUTPUT_BINDINGS, 5, 0x901);
        take(&mut connection, &mut peer);
        connection.set_automatic_event_delivery(false).unwrap();
        announcement(&mut peer, OUTPUT_BINDINGS, 5, 0x901);
        drive(&mut connection, &mut peer, |connection, _| {
            connection.journal_event().is_some()
        })
        .unwrap();
        assert_eq!(asks(&connection), [1]);
        announcement(&mut peer, kind, facts, qid);
        a_few_passes(&mut connection, &mut peer);
        assert_eq!(asks(&connection), [], "{qid:#x}");
    }
}

#[test]
fn an_older_open_file_is_read_to_its_end_and_then_the_newer_one() {
    let (mut connection, mut peer) = open_shared();
    outputs_read(&mut connection, &mut peer);
    serve(&mut peer, NODE, 0x901, "bindings-1");
    peer.hold_object_reads = true;
    peer.push(shared("say-bindings-1"));
    drive(&mut connection, &mut peer, |_, peer| peer.opens.len() == 2).unwrap();
    serve(&mut peer, NODE, 0x902, "bindings-2");
    peer.push(shared("say-bindings-2"));
    a_few_passes(&mut connection, &mut peer);
    peer.release_object_reads();
    let older = take(&mut connection, &mut peer);
    assert_eq!(older.encode(3).unwrap(), shared("bindings-1"));
    assert_eq!(asks(&connection), []);
    peer.hold_object_reads = true;
    a_few_passes(&mut connection, &mut peer);
    assert_eq!(asks(&connection), []);
    peer.release_object_reads();
    take(&mut connection, &mut peer);
    assert_eq!(asks(&connection), [1, 2]);
    assert!(peer.transactions.is_empty());
}

/// The same facts, but output 2 has another generation than in `Outputs`.
#[test]
fn files_that_contradict_under_the_same_facts_end_the_connection() {
    let (mut connection, mut peer) = fresh();
    let mut file = shared("bindings-2");
    assert_eq!(file[128], 1);
    file[128] = 2;
    publish(&mut peer, NODE, 0x902, file, usize::MAX);
    peer.push(shared("say-bindings-2"));
    fail(&mut connection, &mut peer);
    assert!(!matches!(connection.take_output_bindings(), Ok(Some(_))));
    assert_eq!(asks(&connection), []);
    assert!(peer.acks.iter().all(|ack| ack.sequence < 5));
    assert!(peer.transactions.is_empty());
}

/// The caller reads `Outputs` itself. Output 1 is one pixel narrower there.
#[test]
fn a_file_that_the_caller_asked_for_ends_the_connection_too() {
    let (mut connection, mut peer) = fresh();
    while connection.take_content().unwrap().is_some() {}
    let mut file = shared("outputs-5");
    assert_eq!(file[88..92], 1920u32.to_le_bytes());
    file[88..92].copy_from_slice(&1919u32.to_le_bytes());
    publish(&mut peer, "outputs", 0x502, file, usize::MAX);
    let request = ShellFileObjectPublished {
        object: ShellFileKind::Outputs,
        generation: 5,
        qid: 0x502,
    };
    assert_eq!(connection.prefetch_snapshot(request), Ok(true));
    fail(&mut connection, &mut peer);
    assert!(!matches!(connection.take_content(), Ok(Some(_))));
    assert_eq!(asks(&connection), []);
    assert!(peer.transactions.is_empty());
}
