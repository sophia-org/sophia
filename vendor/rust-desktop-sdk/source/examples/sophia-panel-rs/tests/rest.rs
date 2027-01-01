//! The panel sleeps after an object that arrives later than its event.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
#![allow(dead_code, unexpected_cfgs)]
#[path = "../../../crates/sophia-shell-client/tests/support/file_wire_peer.rs"]
mod file_wire_peer;
#[path = "../src/rest.rs"]
mod rest;
use file_wire_peer::{EPOCH, Object, Peer, Profile, WAIT};
use sophia_shell_client::{ShellClientOptions, ShellConnection};
use sophia_shell_protocol::{shell_files::*, *};
use std::{
    os::unix::net::UnixListener,
    time::{Duration, Instant},
};

const SLEEP: Duration = Duration::from_millis(100);
const FACTS: u64 = 9;

fn connect(name: &str) -> (ShellConnection, Peer) {
    let required =
        SOPHIA_SHELL_CAPABILITY_DESCRIPTOR_SWITCHER | SOPHIA_SHELL_CAPABILITY_CONTENT_SURFACE;
    let profile = Profile {
        role: "bar",
        revision: 6,
        capabilities: required | SOPHIA_SHELL_CAPABILITY_VIEW_INDICATORS,
        limits_published: false,
    };
    let path = std::env::temp_dir().join(format!("sophia-panel-{name}-{}", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let listener = UnixListener::bind(&path).unwrap();
    let peer = std::thread::spawn(move || Peer::handshake(listener, profile));
    let connection = ShellConnection::connect_files(
        &path,
        ShellClientOptions {
            minimum_revision: 5,
            maximum_revision: 6,
            required_capabilities: required,
            handshake_timeout: WAIT,
        },
    );
    let peer = peer.join().unwrap();
    let _ = std::fs::remove_file(&path);
    (connection.unwrap(), peer)
}

/// Alternate the peer and the client until `done`.
fn drive(
    connection: &mut ShellConnection,
    peer: &mut Peer,
    done: impl Fn(&ShellConnection, &Peer) -> bool,
) {
    let end = Instant::now() + WAIT;
    while !done(connection, peer) {
        assert!(Instant::now() < end, "the exchange stalled");
        peer.pump();
        connection.poll_io().unwrap();
    }
}

fn header(kind: ShellFileKind) -> ShellFileHeader {
    ShellFileHeader {
        kind,
        connection_epoch: EPOCH,
        submission_id: 0,
        sequence: 0,
    }
}

/// Publish an object, and let it arrive only after the panel handled its event.
fn late(node: &str, kind: ShellFileKind, generation: u64, bytes: Vec<u8>) -> ShellConnection {
    let (mut connection, mut peer) = connect(&format!("{node}-{generation}"));
    connection.set_automatic_event_delivery(false).unwrap();
    let object = Object {
        qid: 5,
        bytes,
        chunk: usize::MAX,
    };
    peer.objects.insert(node.into(), object);
    peer.hold_object_reads = true;
    let event = peer.published(kind, generation, 5);
    peer.push(event);
    drive(&mut connection, &mut peer, |c, _| {
        c.journal_event().is_some()
    });
    connection.consume_journal_event().unwrap();
    drive(&mut connection, &mut peer, |_, p| !p.opens.is_empty());
    assert!(peer.object_reads.is_empty());
    peer.release_object_reads();
    drive(&mut connection, &mut peer, |c, p| {
        !p.object_reads.is_empty() && c.io_interest().unwrap().immediate
    });
    // Let everything else settle, so that only the object is left.
    for _ in 0..20 {
        peer.pump();
        connection.poll_io().unwrap();
    }
    let start = Instant::now();
    connection.wait_for_io(SLEEP).unwrap();
    assert!(start.elapsed() < SLEEP, "an unread object ends the wait");
    // Keep the peer's end open for as long as the test runs.
    std::mem::forget(peer);
    connection
}

fn sleeps(connection: &mut ShellConnection) {
    let start = Instant::now();
    rest::rest(connection, FACTS, SLEEP).unwrap();
    assert!(start.elapsed() >= SLEEP, "the panel did not sleep");
}

#[test]
fn late_indicators_do_not_end_every_sleep() {
    let object = encode_shell_file_indicators(
        header(ShellFileKind::Indicators),
        &ShellFileIndicators {
            transaction: TransactionId::from_raw(60),
            snapshot: ShellIndicatorSnapshot {
                connection_epoch: EPOCH,
                generation: 1,
                active_output: None,
                statuses: vec![],
                indicators: vec![],
            },
        },
    );
    sleeps(&mut late(
        "indicators",
        ShellFileKind::Indicators,
        1,
        object.unwrap(),
    ));
}

fn outputs(generation: u64) -> ShellConnection {
    let facts = ContentOutputFacts {
        grant: ContentGrant {
            connection_epoch: EPOCH,
            content_grant_epoch: file_wire_peer::CONTENT_GRANT_EPOCH,
        },
        facts_generation: generation,
        outputs: vec![ContentOutputFactsEntry {
            output: ContentOutputId {
                id: 2,
                generation: 7,
            },
            local_width: 1600,
            local_height: 900,
            scale_numerator: 1,
            scale_denominator: 1,
            scale_generation: 1,
        }],
    };
    let object = encode_shell_file_outputs(
        header(ShellFileKind::Outputs),
        &ShellFileTransactionRecord {
            transaction: TransactionId::from_raw(50),
            record: ShellContentRecord::OutputFacts(facts),
        },
    );
    late(
        "outputs",
        ShellFileKind::Outputs,
        generation,
        object.unwrap(),
    )
}

/// The same two cases as `changed_outputs` in the C panel's test.
#[test]
fn unchanged_outputs_are_read_and_changed_outputs_end_the_panel() {
    sleeps(&mut outputs(FACTS));
    let error = rest::rest(&mut outputs(FACTS + 1), FACTS, SLEEP).unwrap_err();
    assert_eq!(
        error.to_string(),
        "the outputs changed, so the panel must start again"
    );
}
