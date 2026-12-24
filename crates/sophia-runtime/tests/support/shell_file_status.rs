//! The pinned `status` line of a shell attach (t257).
use super::*;
use sophia_9p::Operation;

fn submitted() -> Vec<u8> {
    let mut body = vec![0; 16];
    body[0] = 1;
    body[8..10].copy_from_slice(&(ShellFileKind::Negotiate as u16).to_le_bytes());
    body
}

fn line(files: &mut ShellFiles, handle: &mut Handle) -> String {
    let Ok(ReadOutcome::Ready(bytes)) = files.read(&Node::Status, handle, 0, 4096) else {
        panic!("a pinned status line is always ready");
    };
    String::from_utf8(bytes).unwrap()
}

#[test]
fn status_is_one_pinned_read_only_line_for_every_role_profile() {
    for role in ["bar", "launcher", "dock", "edge", "descriptor"] {
        let mut files = ShellFiles::awaiting_negotiation(
            EPOCH,
            role,
            false,
            JournalBounds {
                bytes: 131072,
                reserve_bytes: 22528,
            },
            100,
            Instant::now(),
        );
        assert!(
            files
                .root_entries()
                .iter()
                .any(|(name, node)| *name == b"status" && *node == Node::Status),
            "{role} lists it before negotiation"
        );
        let entry = files.describe(&Node::Status, None);
        assert_eq!((entry.permissions, entry.size), (0o400, 0));
        for mode in [1, 2, 0o1000, 0o2000] {
            assert!(matches!(
                files.open(&Node::Status, OpenFlags(mode)),
                Err(Errno::EACCES)
            ));
        }

        let mut before = files.open(&Node::Status, OpenFlags(0)).unwrap();
        assert_eq!(
            line(&mut files, &mut before),
            format!(
                "sophia-shell-status version=1 epoch={EPOCH} selected=none journal_records=0 journal_bytes=0\n"
            )
        );

        files.complete_negotiation(None, BASE).unwrap();
        files
            .journal
            .append(ShellFileKind::Submitted, &submitted(), false)
            .unwrap();
        let mut held = files.open(&Node::Status, OpenFlags(0)).unwrap();
        let text = line(&mut files, &mut held);
        assert_eq!(
            text,
            format!(
                "sophia-shell-status version=1 epoch={EPOCH} selected={BASE} journal_records=1 journal_bytes=48\n"
            )
        );
        assert!(text.len() <= 160 && text.is_ascii());
        assert_eq!(
            files.describe(&Node::Status, Some(&held)).size,
            text.len() as u64
        );
        // Offsets slice the pinned line; at or past its end is EOF.
        assert!(matches!(
            files.read(&Node::Status, &mut held, 7, 5),
            Ok(ReadOutcome::Ready(bytes)) if bytes == b"shell"
        ));
        assert!(matches!(
            files.read(&Node::Status, &mut held, text.len() as u64, 16),
            Ok(ReadOutcome::Ready(bytes)) if bytes.is_empty()
        ));

        // Reading it consumed nothing, and an acknowledgement does not edit
        // a line already pinned. A fresh open sees the new counts.
        assert_eq!(files.journal.records(), 1);
        files
            .write(
                &Node::Ack,
                &mut Handle::Plain,
                0,
                &encode_shell_file_ack(ShellFileAck {
                    connection_epoch: EPOCH,
                    sequence: 1,
                })
                .unwrap(),
            )
            .unwrap();
        assert_eq!(line(&mut files, &mut held), text);
        assert!(line(&mut files, &mut before).contains("selected=none"));
        let mut fresh = files.open(&Node::Status, OpenFlags(0)).unwrap();
        assert!(line(&mut files, &mut fresh).ends_with("journal_records=0 journal_bytes=0\n"));

        // Revocation fences it with every other name: the access check that
        // precedes each operation refuses, open fids included.
        files.revoke();
        assert_eq!(
            files.check(&Access {
                connection: ConnectionId(1),
                epoch: Epoch(EPOCH),
                node: &Node::Status,
                operation: Operation::Read,
            }),
            Err(Errno::ESTALE)
        );
    }
}

#[test]
fn a_deferred_run_is_absent_from_status_until_it_is_published() {
    let mut files = export("bar", BASE);
    let first = files.journal.hold_reservation(48).unwrap();
    let second = files.journal.hold_reservation(48).unwrap();
    for held in [first, second] {
        files
            .journal
            .append_consuming_reservation(held, ShellFileKind::Submitted, &submitted(), false)
            .unwrap();
    }
    assert_eq!(files.journal.records(), 2, "journaled");
    let mut hidden = files.open(&Node::Status, OpenFlags(0)).unwrap();
    assert!(
        line(&mut files, &mut hidden).ends_with(" journal_records=0 journal_bytes=0\n"),
        "but not readable, so not counted"
    );

    // The next published record reveals the run in the same read.
    files
        .journal
        .append(ShellFileKind::Submitted, &submitted(), false)
        .unwrap();
    let mut shown = files.open(&Node::Status, OpenFlags(0)).unwrap();
    assert!(line(&mut files, &mut shown).ends_with(" journal_records=3 journal_bytes=144\n"));
    assert!(line(&mut files, &mut hidden).ends_with(" journal_records=0 journal_bytes=0\n"));
}

#[test]
fn the_status_line_fits_160_bytes_at_every_maximum() {
    // Epoch and mask are u64. The journal holds at most 256 records and
    // 1 MiB, so both counts are far below what is formatted here.
    let mut files = ShellFiles::awaiting_negotiation(
        u64::MAX,
        "descriptor",
        false,
        JournalBounds {
            bytes: 1 << 20,
            reserve_bytes: 22528,
        },
        100,
        Instant::now(),
    );
    files.negotiated = true;
    files.capabilities = u64::MAX;
    let mut handle = files.open(&Node::Status, OpenFlags(0)).unwrap();
    let text = line(&mut files, &mut handle);
    let widest = text.replace(
        "journal_records=0 journal_bytes=0",
        &format!(
            "journal_records={} journal_bytes={}",
            usize::MAX,
            usize::MAX
        ),
    );
    assert!(text.contains(&format!("epoch={} selected={}", u64::MAX, u64::MAX)));
    assert!(widest.len() <= 160, "{} bytes", widest.len());
}
