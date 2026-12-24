//! The output root's `status` line (t257).
use super::*;

fn line(export: &mut OutputFileExport) -> String {
    let mut handle = export.open(&Node::Status, OpenFlags(0)).unwrap();
    let text = bytes(export.read(&Node::Status, &mut handle, 0, 512).unwrap());
    assert_eq!(
        export.describe(&Node::Status, Some(&handle)).size,
        text.len() as u64
    );
    String::from_utf8(text).unwrap()
}

#[test]
fn status_is_the_last_root_entry_read_only_and_sized_only_when_open() {
    let mut export = export();
    let mut root = export.open(&Node::Root, OpenFlags(0)).unwrap();
    let names: Vec<_> = export
        .readdir(&Node::Root, &mut root, 0, 32)
        .unwrap()
        .into_iter()
        .map(|entry| String::from_utf8(entry.name).unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "api",
            "limits",
            "topology",
            "events",
            "transaction",
            "submit",
            "ack",
            "status"
        ]
    );
    let entry = export.describe(&Node::Status, None);
    assert_eq!((entry.permissions, entry.size), (0o400, 0));
    // Its identity is its own: the topology object keeps a distinct one.
    assert_ne!(
        entry.qid_path,
        export.describe(&Node::Topology, None).qid_path
    );
    // So does each staging file, allocated after the root's reservation.
    let staging = export.open(&Node::Transaction, OpenFlags(2)).unwrap();
    assert!(export.describe(&Node::Transaction, Some(&staging)).qid_path > entry.qid_path);
    assert!(export.describe(&Node::Topology, None).qid_path > entry.qid_path);
    for flags in [1, 2] {
        assert_eq!(
            export.open(&Node::Status, OpenFlags(flags)).err(),
            Some(Errno::EACCES)
        );
    }
}

#[test]
fn status_tells_unnegotiated_from_negotiated_and_follows_the_journal() {
    let mut export = export();
    assert_eq!(
        line(&mut export),
        "sophia-output-status version=1 epoch=7 selected=none journal_records=0 journal_bytes=0\n"
    );
    let mut pinned = export.open(&Node::Status, OpenFlags(0)).unwrap();
    negotiate(&mut export, SOPHIA_OUTPUT_CAPABILITY_OBSERVE);
    let mut events = export.open(&Node::Events, OpenFlags(0)).unwrap();
    let journal = bytes(export.read(&Node::Events, &mut events, 0, 4096).unwrap());
    assert!(!journal.is_empty());
    let records = {
        let (mut at, mut records) = (0, 0);
        while at < journal.len() {
            at += u32::from_le_bytes(journal[at..at + 4].try_into().unwrap()) as usize;
            records += 1;
        }
        records
    };
    // Every counted byte is one the reader already has through `events`.
    let after = format!(
        "sophia-output-status version=1 epoch=7 selected={SOPHIA_OUTPUT_CAPABILITY_OBSERVE} journal_records={records} journal_bytes={}\n",
        journal.len()
    );
    assert_eq!(line(&mut export), after);
    // The earlier open keeps the line it was given, to its end.
    let old = bytes(export.read(&Node::Status, &mut pinned, 0, 512).unwrap());
    assert!(old.ends_with(b"selected=none journal_records=0 journal_bytes=0\n"));
    assert!(
        bytes(
            export
                .read(&Node::Status, &mut pinned, old.len() as u64, 8)
                .unwrap()
        )
        .is_empty()
    );
    assert_eq!(
        bytes(export.read(&Node::Status, &mut pinned, 7, 6).unwrap()),
        b"output"
    );
    // Reading status moved nothing.
    assert_eq!(line(&mut export), after);
}

#[test]
fn a_revoked_export_refuses_an_open_status_fid_and_the_line_fits() {
    let mut export = export();
    let mut handle = export.open(&Node::Status, OpenFlags(0)).unwrap();
    negotiate(&mut export, SOPHIA_OUTPUT_CAPABILITY_OBSERVE);
    export.expire(Instant::now() + Duration::from_secs(3));
    assert!(export.is_revoked());
    assert_eq!(
        export.read(&Node::Status, &mut handle, 0, 8).err(),
        Some(Errno::ESTALE)
    );
    assert_eq!(
        export.open(&Node::Status, OpenFlags(0)).err(),
        Some(Errno::ESTALE)
    );
    let widest = format!(
        "sophia-output-status version=1 epoch={} selected={} journal_records={OUTPUT_FILE_MAX_JOURNAL_RECORDS} journal_bytes={OUTPUT_FILE_MAX_JOURNAL_BYTES}\n",
        u64::MAX,
        u64::MAX
    );
    assert!(widest.len() <= 160, "{}", widest.len());
}
