//! The optional `status` read (Sophia t257) against the scripted peer.
use super::*;
use sophia_shell_client::ShellStatus;

fn line(epoch: u64, selected: u64, records: u16, bytes: u32) -> Vec<u8> {
    format!(
        "sophia-shell-status version=1 epoch={epoch} selected={selected} journal_records={records} journal_bytes={bytes}\n"
    )
    .into_bytes()
}

fn status(connection: &mut ShellConnection, peer: &mut Peer) -> ShellStatus {
    connection.request_status().unwrap();
    next(connection, peer, |c| Ok(c.take_status()))
}

#[test]
fn status_is_read_on_the_same_connection_without_moving_the_journal() {
    let profile = bar(0);
    let selected = profile.capabilities;
    let (mut connection, mut peer) = connect(profile);
    let before = connection.journal_progress();
    // Served in pieces: a positive short read is not the end.
    publish(&mut peer, "status", 90, line(EPOCH, selected, 3, 144), 7);
    connection.request_status().unwrap();
    assert_eq!(
        connection.request_status(),
        Err(ShellClientError::QueueSaturated),
        "one read at a time"
    );
    let value = next(&mut connection, &mut peer, |c| Ok(c.take_status()));
    assert_eq!(
        value,
        ShellStatus::Available {
            epoch: EPOCH,
            selected_capabilities: selected,
            journal_records: 3,
            journal_bytes: 144,
        }
    );
    assert!(connection.take_status().is_none(), "taken once");
    assert_eq!(connection.journal_progress(), before);
    assert_eq!(peer.walk_count("status"), 1);
    assert_eq!(peer.attaches, 1, "no second attach");

    // A fresh request sees the server's new line.
    publish(&mut peer, "status", 91, line(EPOCH, selected, 0, 0), 160);
    assert_eq!(
        status(&mut connection, &mut peer),
        ShellStatus::Available {
            epoch: EPOCH,
            selected_capabilities: selected,
            journal_records: 0,
            journal_bytes: 0,
        }
    );
}

#[test]
fn an_older_server_without_the_file_reports_unsupported_and_stays_connected() {
    let (mut connection, mut peer) = connect(bar(0));
    peer.error_nodes.insert("status".to_owned(), 2);
    assert_eq!(status(&mut connection, &mut peer), ShellStatus::Unsupported);
    assert_eq!(status(&mut connection, &mut peer), ShellStatus::Unsupported);
    let event = permit(&mut peer);
    peer.push(event);
    next(&mut connection, &mut peer, ShellConnection::take_content);
}

#[test]
fn a_malformed_or_mismatched_status_line_ends_the_connection() {
    let selected = bar(0).capabilities;
    let good = line(EPOCH, selected, 1, 48);
    let mut spaced = good.clone();
    spaced.insert(19, b' ');
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("another epoch", line(EPOCH + 1, selected, 1, 48)),
        ("another mask", line(EPOCH, selected ^ 1, 1, 48)),
        (
            "not negotiated",
            String::from_utf8(good.clone())
                .unwrap()
                .replace(&format!("selected={selected}"), "selected=none")
                .into_bytes(),
        ),
        ("no final LF", good[..good.len() - 1].to_vec()),
        ("two spaces", spaced),
        (
            "leading zero",
            String::from_utf8(good.clone())
                .unwrap()
                .replace("journal_records=1", "journal_records=01")
                .into_bytes(),
        ),
        (
            "records over the journal",
            line(EPOCH, selected, 257, 257 * 32),
        ),
        (
            "bytes over the journal",
            line(EPOCH, selected, 1, (1 << 20) + 1),
        ),
        ("bytes without records", line(EPOCH, selected, 0, 48)),
        ("records without bytes", line(EPOCH, selected, 1, 0)),
        ("smaller than its headers", line(EPOCH, selected, 2, 63)),
        ("over the ceiling", vec![b'x'; 161]),
        ("empty", Vec::new()),
    ];
    for (what, bytes) in cases {
        let (mut connection, mut peer) = connect(bar(0));
        publish(&mut peer, "status", 90, bytes, 64);
        connection.request_status().unwrap();
        assert!(
            matches!(
                fail(&mut connection, &mut peer),
                ShellClientError::Protocol(_)
            ),
            "{what}"
        );
        assert!(connection.take_status().is_none(), "{what}");
    }
}

/// The open's iounit bounds every read, the end-of-file probe included. This
/// peer refuses a larger request outright; it does not answer it short.
#[test]
fn every_status_read_stays_within_the_opens_iounit() {
    let profile = bar(0);
    let selected = profile.capabilities;
    let (mut connection, mut peer) = connect(profile);
    peer.object_iounit = Some(7);
    let bytes = line(EPOCH, selected, 2, 96);
    publish(&mut peer, "status", 90, bytes.clone(), usize::MAX);
    assert_eq!(
        status(&mut connection, &mut peer),
        ShellStatus::Available {
            epoch: EPOCH,
            selected_capabilities: selected,
            journal_records: 2,
            journal_bytes: 96,
        }
    );
    let reads: Vec<_> = peer
        .object_reads
        .iter()
        .filter(|read| read.node == "status")
        .collect();
    assert!(reads.iter().all(|read| read.count <= 7), "{reads:?}");
    // The whole line in sevens, then one read that finds the end: a short
    // final read is not the end.
    assert_eq!(reads.len(), bytes.len().div_ceil(7) + 1);
    assert_eq!(reads.last().unwrap().returned, 0);
}

/// Only a walk that finds no such name is an older server. The same errno
/// from open or from read is a fault and ends the connection, untaken.
#[test]
fn enoent_after_walk_is_a_fault_not_an_older_server() {
    for stage in ["open", "read"] {
        let profile = bar(0);
        let selected = profile.capabilities;
        let (mut connection, mut peer) = connect(profile);
        publish(&mut peer, "status", 90, line(EPOCH, selected, 1, 48), 64);
        if stage == "open" {
            peer.open_error_nodes.insert("status".to_owned(), 2);
        } else {
            peer.object_read_error = Some(2);
        }
        connection.request_status().unwrap();
        assert!(
            matches!(
                fail(&mut connection, &mut peer),
                ShellClientError::Protocol(_)
            ),
            "{stage}"
        );
        assert!(connection.take_status().is_none(), "{stage}");
        assert_eq!(peer.walk_count("status"), 1, "{stage}");
    }
}
