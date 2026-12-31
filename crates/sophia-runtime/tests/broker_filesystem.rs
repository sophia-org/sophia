use sophia_9p::{Errno, connection::ConnectionId, export::*, records::OpenFlags};
use sophia_protocol::broker_files::*;
use sophia_runtime::{
    ProtectionBackendKind, ProtectionDomainEvidence, ProtectionDomainRole, broker_files::*,
};
struct Owner;
impl BrokerFileEffects for Owner {
    type Prepared = ();
    fn prepare(&mut self, _: &BrokerFileResponseSet<'_>) -> Result<(), Errno> {
        Ok(())
    }
    fn commit(&mut self, _: ()) {}
}
fn evidence() -> ProtectionDomainEvidence {
    ProtectionDomainEvidence {
        backend: ProtectionBackendKind::LinuxNamespace,
        supervisor_pid: 1,
        peer_pid: 42,
        roles: [ProtectionDomainRole::MetadataBroker].into_iter().collect(),
    }
}
fn peer() -> PeerCredentials {
    PeerCredentials {
        pid: 42,
        uid: 1000,
        gid: 1000,
    }
}
fn export() -> BrokerFileExport<Owner> {
    BrokerFileExport::new(
        Owner,
        ConnectionId(1),
        peer(),
        &evidence(),
        1000,
        7,
        1,
        0,
        BrokerFileLimits::default(),
    )
    .unwrap()
}
fn context() -> AttachContext<'static> {
    AttachContext {
        connection: ConnectionId(1),
        peer: Some(peer()),
        uname: b"",
        aname: b"",
        n_uname: 1000,
    }
}
#[test]
fn protected_evidence_exact_peer_and_single_attach_are_required() {
    let mut missing = evidence();
    missing.roles.clear();
    assert!(matches!(
        BrokerFileExport::new(
            Owner,
            ConnectionId(1),
            peer(),
            &missing,
            1000,
            7,
            1,
            0,
            BrokerFileLimits::default()
        ),
        Err(Errno::EACCES)
    ));
    let mut e = export();
    let mut absent = context();
    absent.peer = None;
    assert!(matches!(e.attach(&absent), Err(Errno::EACCES)));
    let mut wrong = context();
    wrong.peer.as_mut().unwrap().pid = 43;
    assert!(matches!(e.attach(&wrong), Err(Errno::EACCES)));
    e.attach(&context()).unwrap();
    assert!(matches!(e.attach(&context()), Err(Errno::EACCES)));
    e.connection_closed(ConnectionId(1));
    assert!(e.custody().closed());
}
#[test]
fn transaction_is_single_bounded_immutable_and_not_reused() {
    use BrokerFileNode as N;
    let mut e = export();
    e.attach(&context()).unwrap();
    let mut tx = e.open(&N::Transaction, OpenFlags(2)).unwrap();
    let qid = e.describe(&N::Transaction, Some(&tx)).qid_path;
    assert!(matches!(
        e.open(&N::Transaction, OpenFlags(2)),
        Err(Errno(16))
    ));
    let mut bytes = [0; 40];
    bytes[0] = 40;
    bytes[4] = 1;
    bytes[7] = 1;
    bytes[8] = 7;
    bytes[16] = 1;
    bytes[32] = 2;
    bytes[34] = 2;
    assert_eq!(
        e.write(&N::Transaction, &mut tx, 1, &bytes),
        Err(Errno::EINVAL)
    );
    e.write(&N::Transaction, &mut tx, 0, &bytes[..3]).unwrap();
    e.write(&N::Transaction, &mut tx, 3, &bytes[3..]).unwrap();
    e.write(&N::Transaction, &mut tx, 0, &bytes).unwrap();
    let mut changed = bytes;
    changed[32] = 1;
    assert_eq!(
        e.write(&N::Transaction, &mut tx, 0, &changed),
        Err(Errno::EINVAL)
    );
    let mut submit = e.open(&N::Submit, OpenFlags(1)).unwrap();
    let mut control = [0; 24];
    control[0] = 7;
    control[8] = 1;
    control[16] = 40;
    e.write(&N::Submit, &mut submit, 0, &control).unwrap();
    e.write(&N::Submit, &mut submit, 0, &control).unwrap();
    assert_eq!(
        e.write(&N::Transaction, &mut tx, 0, &bytes),
        Err(Errno::EACCES)
    );
    assert_eq!(
        e.read(&N::Transaction, &mut tx, 0, 4096).unwrap(),
        ReadOutcome::Ready(bytes.to_vec())
    );
    let mut ack = e.open(&N::Ack, OpenFlags(1)).unwrap();
    let mut a = [0; 16];
    a[0] = 7;
    a[8] = 2;
    e.write(&N::Ack, &mut ack, 0, &a).unwrap();
    assert_eq!(e.read(&N::Transaction, &mut tx, 0, 1), Err(Errno::ESTALE));
    e.release(N::Transaction, Some(tx));
    let next = e.open(&N::Transaction, OpenFlags(2)).unwrap();
    assert!(e.describe(&N::Transaction, Some(&next)).qid_path > qid);
}

/// The 40-byte negotiate candidate and its submit control for epoch 7.
fn negotiate(e: &mut BrokerFileExport<Owner>) -> BrokerFileHandle {
    use BrokerFileNode as N;
    let mut tx = e.open(&N::Transaction, OpenFlags(2)).unwrap();
    let mut bytes = [0; 40];
    bytes[0] = 40;
    bytes[4] = 1;
    bytes[7] = 1;
    bytes[8] = 7;
    bytes[16] = 1;
    bytes[32] = 2;
    bytes[34] = 2;
    e.write(&N::Transaction, &mut tx, 0, &bytes).unwrap();
    let mut submit = e.open(&N::Submit, OpenFlags(1)).unwrap();
    let mut control = [0; 24];
    control[0] = 7;
    control[8] = 1;
    control[16] = 40;
    e.write(&N::Submit, &mut submit, 0, &control).unwrap();
    tx
}
fn status_line(e: &mut BrokerFileExport<Owner>) -> String {
    use BrokerFileNode as N;
    let mut handle = e.open(&N::Status, OpenFlags(0)).unwrap();
    let ReadOutcome::Ready(text) = e.read(&N::Status, &mut handle, 0, 512).unwrap() else {
        panic!("pending")
    };
    assert_eq!(
        e.describe(&N::Status, Some(&handle)).size,
        text.len() as u64
    );
    String::from_utf8(text).unwrap()
}

/// The broker root's `status` line (t257).
#[test]
fn status_is_the_last_root_entry_read_only_with_an_identity_of_its_own() {
    use BrokerFileNode as N;
    let mut e = export();
    e.attach(&context()).unwrap();
    let mut root = e.open(&N::Root, OpenFlags(0)).unwrap();
    let names: Vec<_> = e
        .readdir(&N::Root, &mut root, 0, 32)
        .unwrap()
        .into_iter()
        .map(|entry| String::from_utf8(entry.name).unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "api",
            "limits",
            "events",
            "transaction",
            "submit",
            "ack",
            "status"
        ]
    );
    let entry = e.describe(&N::Status, None);
    assert_eq!((entry.permissions, entry.size), (0o400, 0));
    for flags in [1, 2] {
        assert_eq!(
            e.open(&N::Status, OpenFlags(flags)).err(),
            Some(Errno::EACCES)
        );
    }
    assert_eq!(
        e.lookup(&N::Root, WalkName::Child(b"status2")).err(),
        Some(Errno::ENOENT)
    );
    // No file shares its identity: not another root entry, and not a
    // staging file, which is allocated after the root's reservation.
    let fixed = [
        N::Root,
        N::Api,
        N::Limits,
        N::Events,
        N::Transaction,
        N::Submit,
        N::Ack,
    ];
    for node in fixed {
        assert_ne!(e.describe(&node, None).qid_path, entry.qid_path, "{node:?}");
    }
    assert_eq!(e.next_qid(), entry.qid_path + 1);
    let first = e.open(&N::Transaction, OpenFlags(2)).unwrap();
    let first_qid = e.describe(&N::Transaction, Some(&first)).qid_path;
    assert!(first_qid > entry.qid_path);
    e.release(N::Transaction, Some(first));
    let second = e.open(&N::Transaction, OpenFlags(2)).unwrap();
    assert!(e.describe(&N::Transaction, Some(&second)).qid_path > first_qid);
}

#[test]
fn status_tells_negotiated_from_not_follows_the_journal_and_stays_pinned() {
    use BrokerFileNode as N;
    let mut e = export();
    e.attach(&context()).unwrap();
    let fresh =
        "sophia-broker-status version=1 epoch=7 revision=none journal_records=0 journal_bytes=0\n";
    assert_eq!(status_line(&mut e), fresh);
    let mut pinned = e.open(&N::Status, OpenFlags(0)).unwrap();
    let _tx = negotiate(&mut e);
    // Every counted byte is one the broker can already read through `events`.
    let mut events = e.open(&N::Events, OpenFlags(0)).unwrap();
    let ReadOutcome::Ready(journal) = e.read(&N::Events, &mut events, 0, 4096).unwrap() else {
        panic!("pending")
    };
    let (mut at, mut records) = (0, 0);
    while at < journal.len() {
        at += u32::from_le_bytes(journal[at..at + 4].try_into().unwrap()) as usize;
        records += 1;
    }
    assert_eq!(records, 2);
    let held = format!(
        "sophia-broker-status version=1 epoch=7 revision=2 journal_records=2 journal_bytes={}\n",
        journal.len()
    );
    assert_eq!(status_line(&mut e), held);
    // The earlier open keeps its line at every offset.
    for (offset, expected) in [
        (0, fresh.as_bytes()),
        (7, &fresh.as_bytes()[7..]),
        (fresh.len() as u64, &b""[..]),
        (u64::MAX, &b""[..]),
    ] {
        assert_eq!(
            e.read(&N::Status, &mut pinned, offset, 512).unwrap(),
            ReadOutcome::Ready(expected.to_vec())
        );
    }
    // After the acknowledgement a reopen is empty and still negotiated.
    let mut ack = e.open(&N::Ack, OpenFlags(1)).unwrap();
    let mut a = [0; 16];
    a[0] = 7;
    a[8] = 2;
    e.write(&N::Ack, &mut ack, 0, &a).unwrap();
    assert_eq!(
        status_line(&mut e),
        "sophia-broker-status version=1 epoch=7 revision=2 journal_records=0 journal_bytes=0\n"
    );
}

#[test]
fn a_closed_connection_fences_status_and_the_line_fits_at_the_maxima() {
    use BrokerFileNode as N;
    let mut e = export();
    e.attach(&context()).unwrap();
    let mut handle = e.open(&N::Status, OpenFlags(0)).unwrap();
    e.connection_closed(ConnectionId(1));
    assert_eq!(
        e.read(&N::Status, &mut handle, 0, 8).err(),
        Some(Errno::ESTALE)
    );
    assert_eq!(e.open(&N::Status, OpenFlags(0)).err(), Some(Errno::ESTALE));
    let widest = format!(
        "sophia-broker-status version=1 epoch={} revision=none journal_records={} journal_bytes={}\n",
        u64::MAX,
        u32::MAX,
        u32::MAX
    );
    assert!(widest.len() <= 160, "{}", widest.len());
}
