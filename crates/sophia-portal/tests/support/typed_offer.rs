use super::*;
use sophia_portal::{
    DragAndDropPortal, DragAndDropTransferRequest, handlers::OfferedPayloadHandler,
};

const BINARY: &str = "application/octet-stream";
const DATA: &[u8] = &[0, 255, 128, 0, 1, 2];

struct TypedSource {
    collected: AtomicU64,
}

impl PortalSource for TypedSource {
    fn generation(&self, _: &PortalRequest) -> Option<u64> {
        Some(9)
    }
    fn collect(
        &self,
        request: &PortalRequest,
        _: &PortalGrant,
        wait: &PortalCollection,
    ) -> Result<Vec<u8>, PortalTransferFailure> {
        wait.remaining()?;
        self.collected.fetch_add(1, Ordering::Relaxed);
        assert_eq!(request.transfer.mime_type.as_deref(), Some(BINARY));
        Ok(DATA.to_vec())
    }
}
struct TypedRecipient {
    objects: Arc<PortalObjectRecipient>,
    effects: AtomicU64,
}
impl PortalRecipient for TypedRecipient {
    fn execute(&self, work: &PortalFileExecution, lease: PortalAccessLease) -> bool {
        assert_eq!(
            work.offered_types.as_deref().unwrap(),
            ["text/plain", BINARY, "image/png"]
        );
        assert_eq!(work.request.transfer.mime_type.as_deref(), Some(BINARY));
        self.effects.fetch_add(1, Ordering::Relaxed);
        self.objects.execute(work, lease)
    }
    fn failed(&self, _: PortalTransferId, _: PortalTransferFailure) {}
}

fn transfer(id: u64, kind: PortalTransferKind, size: u64) -> PortalTransfer {
    let req = DragAndDropTransferRequest {
        transfer: PortalTransferId::from_raw(id),
        source_namespace: NamespaceId::from_raw(1),
        target_namespace: NamespaceId::from_raw(2),
        offered_types: vec!["text/plain".into(), BINARY.into(), "image/png".into()],
        byte_size: size,
        generation: 9,
    };
    assert!(DragAndDropPortal::prepare_copy(&req, "image/jpeg").is_err());
    if kind == PortalTransferKind::Clipboard {
        use sophia_portal::{ClipboardPortal, ClipboardTarget, ClipboardTransferRequest};
        let clipboard = ClipboardTransferRequest {
            transfer: req.transfer,
            source_namespace: req.source_namespace,
            target_namespace: req.target_namespace,
            target: ClipboardTarget::Mime(BINARY.into()),
            byte_size: size,
            generation: req.generation,
        };
        assert!(ClipboardPortal::prepare_import(&clipboard).is_err());
        return ClipboardPortal::prepare_offered_import(&clipboard, &req.offered_types).unwrap();
    }
    DragAndDropPortal::prepare_copy(&req, BINARY).unwrap()
}

#[test]
fn exact_second_choice_survives_custody_and_failed_replacements() {
    for kind in [
        PortalTransferKind::Clipboard,
        PortalTransferKind::DragAndDrop,
    ] {
        let recipient = Arc::new(TypedRecipient {
            objects: Arc::new(PortalObjectRecipient::new(NamespaceId::from_raw(2))),
            effects: AtomicU64::new(0),
        });
        let source = Arc::new(TypedSource {
            collected: AtomicU64::new(0),
        });
        let policy = Arc::new(Policy {
            source_live: AtomicBool::new(true),
            target_live: AtomicBool::new(true),
            allowed: AtomicBool::new(true),
        });
        let handler = OfferedPayloadHandler {
            kind,
            lookup: |request: &PortalRequest| match request.transfer.transfer.raw() {
                3 => Some(Arc::from(["text/plain".into()])),
                4 => None,
                5 => Some(Arc::from([BINARY.into(), "x/".repeat(160)])),
                6 => Some(Arc::from([BINARY.into(), "bad\n/type".into()])),
                7 => Some(vec![BINARY.to_owned(); 17].into()),
                10 => Some(Arc::from([BINARY.into(), "text/plain;".into()])),
                11 => Some(Arc::from([
                    BINARY.into(),
                    "text/plain;charset=bogus".into(),
                ])),
                _ => Some(Arc::from([
                    "text/plain".into(),
                    BINARY.into(),
                    "image/png".into(),
                ])),
            },
        };
        let fence = PortalExecutionFence::default();
        let coordinator = PortalTransferCoordinator::start(
            policy,
            source.clone(),
            recipient.clone(),
            Arc::new(handler),
            fence.clone(),
            PortalFileLimits::defaults(1),
        )
        .unwrap();
        let send = |id, size| {
            coordinator
                .enqueue(transfer(id, kind, size))
                .recv_timeout(Duration::from_secs(3))
                .unwrap()
        };
        assert_eq!(send(1, 6), Ok(()));
        let qid = recipient.objects.current().unwrap();
        assert_eq!(recipient.objects.read(qid, 0, 64).unwrap(), DATA);
        assert_eq!(send(1, 6), Err(PortalTransferFailure::Denied));
        assert_eq!(send(2, 65537), Err(PortalTransferFailure::Denied));
        for id in (3..=7).chain([10, 11]) {
            assert_eq!(send(id, 6), Err(PortalTransferFailure::Denied));
        }
        assert_eq!(source.collected.load(Ordering::Relaxed), 1);
        for (id, size) in [(8, 5), (9, 7)] {
            assert!(send(id, size).is_err());
        }
        assert_eq!(recipient.effects.load(Ordering::Relaxed), 1);
        assert_eq!(recipient.objects.current().unwrap(), qid);
        assert_eq!(recipient.objects.read(qid, 0, 64).unwrap(), DATA);
        fence.block();
        fence.unblock();
        assert_eq!(recipient.objects.read(qid, 0, 64), Err(Errno::ESTALE));
    }
}

struct Producer {
    limit: u64,
    observed: Mutex<Vec<u64>>,
}
impl PortalSource for Producer {
    fn clipboard_payload_limit(&self) -> u64 {
        self.limit
    }
    fn generation(&self, _: &PortalRequest) -> Option<u64> {
        Some(9)
    }
    fn collect(
        &self,
        request: &PortalRequest,
        _: &PortalGrant,
        wait: &PortalCollection,
    ) -> Result<Vec<u8>, PortalTransferFailure> {
        wait.remaining()?;
        self.observed
            .lock()
            .unwrap()
            .push(wait.clipboard_payload_limit);
        Ok(vec![0xff; request.transfer.byte_size as usize])
    }
}
#[test]
fn larger_collection_requires_both_adapters_and_the_owner() {
    const V1: u64 = 65_536;
    const V2: u64 = 1_048_576;
    struct Sink {
        limit: u64,
        installed: Mutex<Option<(usize, u64)>>,
        held: Mutex<Vec<PortalAccessLease>>,
    }
    impl PortalRecipient for Sink {
        fn clipboard_payload_limit(&self) -> u64 {
            self.limit
        }
        fn execute(&self, work: &PortalFileExecution, lease: PortalAccessLease) -> bool {
            *self.installed.lock().unwrap() =
                Some((work.payload.len(), lease.clipboard_payload_limit()));
            self.held.lock().unwrap().push(lease);
            true
        }
        fn failed(&self, _: PortalTransferId, _: PortalTransferFailure) {}
    }
    for (source, target, cap, expected) in [
        (V1, V2, V1, V1),
        (V2, V1, V1, V1),
        (V2, V2, 4096, 4096),
        (V2, V2, V1, V2),
    ] {
        let producer = Arc::new(Producer {
            limit: source,
            observed: Mutex::default(),
        });
        let sink = Arc::new(Sink {
            limit: target,
            installed: Mutex::default(),
            held: Mutex::default(),
        });
        let mut limits = PortalFileLimits::defaults(1);
        limits.max_payload_bytes = cap as u32;
        let fence = PortalExecutionFence::default();
        let start = || {
            PortalTransferCoordinator::start(
                Arc::new(Policy {
                    source_live: AtomicBool::new(true),
                    target_live: AtomicBool::new(true),
                    allowed: AtomicBool::new(true),
                }),
                producer.clone(),
                sink.clone(),
                Arc::new(OfferedPayloadHandler {
                    kind: PortalTransferKind::Clipboard,
                    lookup: |_: &PortalRequest| {
                        Some(Arc::<[String]>::from(["text/plain".into(), BINARY.into()]))
                    },
                }),
                fence.clone(),
                limits,
            )
            .unwrap()
        };
        let coordinator = start();
        let send = |id, size| {
            coordinator
                .enqueue(transfer(id, PortalTransferKind::Clipboard, size))
                .recv_timeout(Duration::from_secs(3))
                .unwrap()
        };
        assert_eq!(send(1, expected), Ok(()));
        assert_eq!(send(2, V2 + 1), Err(PortalTransferFailure::Denied));
        if expected < V2 {
            assert_eq!(send(3, V1 + 1), Err(PortalTransferFailure::Denied));
        }
        assert_eq!(*producer.observed.lock().unwrap(), [expected]);
        assert_eq!(
            *sink.installed.lock().unwrap(),
            Some((expected as usize, expected))
        );
        if expected == V2 {
            // Even short objects reserve a full slot until the last reader leaves.
            for id in 4..=10 {
                assert_eq!(send(id, 16), Ok(()));
            }
            let second = start();
            let attempt = || {
                second
                    .enqueue(transfer(11, PortalTransferKind::Clipboard, 16))
                    .recv_timeout(Duration::from_secs(3))
                    .unwrap()
            };
            assert_eq!(attempt(), Err(PortalTransferFailure::Pressure));
            let lease = sink.held.lock().unwrap().pop().unwrap();
            let last_reader = lease.clone();
            drop(lease);
            assert_eq!(attempt(), Err(PortalTransferFailure::Pressure));
            assert_eq!(producer.observed.lock().unwrap().len(), 8);
            drop(last_reader);
            assert_eq!(attempt(), Ok(()));
        }
    }
}

use sophia_portal::client_files::{PortalClientFiles, PortalClientNode as Node};
use sophia_runtime::authenticated_files::{PreparedFileRoot, ProtectedFiles};
fn open(objects: &Arc<PortalObjectRecipient>, id: u64) -> PortalClientFiles {
    let mut files = PortalClientFiles::new(objects.namespace(), objects.clone(), id).unwrap();
    let connection = ConnectionId(id);
    files.bind_connection(connection).unwrap();
    assert!(files.open(&Node::ClipboardV2, OpenFlags(0)).is_err());
    files
        .prepare_authenticated_root(&AttachContext {
            connection,
            peer: None,
            uname: b"namespace-client",
            aname: b"portal-client",
            n_uname: u32::MAX,
        })
        .unwrap()
        .publish();
    files
}
fn start(
    objects: &Arc<PortalObjectRecipient>,
    producer: &Arc<Producer>,
    fence: &PortalExecutionFence,
) -> PortalTransferCoordinator {
    PortalTransferCoordinator::start(
        Arc::new(Policy {
            source_live: AtomicBool::new(true),
            target_live: AtomicBool::new(true),
            allowed: AtomicBool::new(true),
        }),
        producer.clone(),
        objects.clipboard_reader().unwrap(),
        Arc::new(OfferedPayloadHandler {
            kind: PortalTransferKind::Clipboard,
            lookup: |_: &PortalRequest| {
                Some(Arc::<[String]>::from(["text/plain".into(), BINARY.into()]))
            },
        }),
        fence.clone(),
        PortalFileLimits::defaults(1),
    )
    .unwrap()
}
fn send(c: &PortalTransferCoordinator, id: u64, size: u64) -> Result<(), PortalTransferFailure> {
    c.enqueue(transfer(id, PortalTransferKind::Clipboard, size))
        .recv_timeout(Duration::from_secs(3))
        .unwrap()
}
#[test]
fn eight_stalled_readers_release_all_slots_on_idle_poll() {
    let fence = PortalExecutionFence::default();
    let source = Arc::new(Producer {
        limit: 1_048_576,
        observed: Mutex::default(),
    });
    let readers: Vec<_> = (1..=9)
        .map(|id| {
            let objects = Arc::new(
                PortalObjectRecipient::new(NamespaceId::from_raw(2)).with_clipboard_trial(),
            );
            let mut files = open(&objects, id);
            let profile = files.open(&Node::ClipboardV2, OpenFlags(0)).unwrap();
            let coordinator = start(&objects, &source, &fence);
            (files, profile, objects, coordinator)
        })
        .collect();
    for (_, _, _, c) in &readers[..8] {
        assert_eq!(send(c, 1, 1_048_576), Ok(()));
    }
    assert_eq!(
        send(&readers[8].3, 1, 1_048_576),
        Err(PortalTransferFailure::Pressure)
    );
    assert_eq!(source.observed.lock().unwrap().len(), 8);
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        for (files, _, _, _) in &readers {
            files.expire_clipboard();
        }
        if readers
            .iter()
            .all(|(_, _, o, _)| o.current() == Err(Errno::ENOENT))
        {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "idle objects survived expiration"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    for (_, _, _, c) in &readers[1..] {
        assert_eq!(send(c, 2, 65_537), Ok(()));
    }
}
#[test]
fn larger_objects_belong_to_one_authenticated_open() {
    let ns = NamespaceId::from_raw(2);
    let objects = Arc::new(PortalObjectRecipient::new(ns).with_clipboard_trial());
    let mut files = open(&objects, 1);
    let mut other = open(&objects, 2);
    let profile = files
        .lookup(&Node::Root, WalkName::Child(b"clipboard-v2"))
        .unwrap();
    assert!(objects.clipboard_reader().is_none());
    assert!(files.open(&profile, OpenFlags(1)).is_err());
    let mut handle = files.open(&profile, OpenFlags(0)).unwrap();
    assert_eq!(
        files.read(&profile, &mut handle, 0, 128).unwrap(),
        ReadOutcome::Ready(b"clipboard-v2 max=1048576 range=16384 outstanding=1\n".to_vec())
    );
    assert_eq!(
        other.open(&profile, OpenFlags(0)).err(),
        Some(Errno::EAGAIN)
    );
    let producer = Arc::new(Producer {
        limit: 1048576,
        observed: Mutex::default(),
    });
    let fence = PortalExecutionFence::default();
    let c = start(&objects, &producer, &fence);
    let lookup =
        |files: &mut PortalClientFiles| files.lookup(&Node::Root, WalkName::Child(b"transfer-v2"));
    assert_eq!(send(&c, 1, 1048576), Ok(()));
    assert_eq!(lookup(&mut other), Err(Errno::ENOENT));
    assert_eq!(
        files.lookup(&Node::Root, WalkName::Child(b"transfer")),
        Err(Errno::ENOENT)
    );
    let data = lookup(&mut files).unwrap();
    let mut h = files.open(&data, OpenFlags(0)).unwrap();
    assert_eq!(files.describe(&data, Some(&h)).size, 1048576);
    assert_eq!(other.open(&data, OpenFlags(0)).err(), Some(Errno::ESTALE));
    assert_eq!(send(&c, 2, 1048577), Err(PortalTransferFailure::Denied));
    assert_eq!(lookup(&mut files), Ok(data));
    for i in 0..64 {
        assert_eq!(
            files.read(&data, &mut h, i * 16384, 65536).unwrap(),
            ReadOutcome::Ready(vec![0xff; 16384])
        );
    }
    assert_eq!(
        files.read(&data, &mut h, 1048576, 1).unwrap(),
        ReadOutcome::Ready(vec![])
    );
    assert_eq!(send(&c, 3, 65537), Ok(()));
    assert_eq!(files.read(&data, &mut h, 0, 1), Err(Errno::ESTALE));
    let new = lookup(&mut files).unwrap();
    let mut new_handle = files.open(&new, OpenFlags(0)).unwrap();
    let queued = Access {
        connection: ConnectionId(1),
        epoch: Epoch(1),
        node: &new,
        operation: Operation::Read,
    };
    assert!(files.guard_read_delivery(&new));
    assert_eq!(files.with_delivery(&queued, || true), Ok(true));
    files.release(profile, Some(handle));
    assert_eq!(
        files.with_delivery(&queued, || panic!("released reader received bytes")),
        Err::<(), _>(Errno::ESTALE)
    );
    assert!(objects.clipboard_reader().is_none());
    assert_eq!(files.read(&new, &mut new_handle, 0, 1), Err(Errno::ESTALE));
    let _again = other.open(&profile, OpenFlags(0)).unwrap();
    assert!(send(&c, 4, 65537).is_err());
    assert_eq!(producer.observed.lock().unwrap().len(), 2);
    let replacement = start(&objects, &producer, &fence);
    assert_eq!(send(&replacement, 5, 65537), Ok(()));
    let last = lookup(&mut other).unwrap();
    let mut read = other.open(&last, OpenFlags(0)).unwrap();
    fence.block();
    assert_eq!(other.read(&last, &mut read, 0, 1), Err(Errno::ESTALE));
    other.reset_authenticated_root(ConnectionId(2));
    assert!(objects.clipboard_reader().is_none());
    let _last = files.open(&profile, OpenFlags(0)).unwrap();
    drop(files);
    assert!(objects.clipboard_reader().is_none());
}

#[test]
fn a_v1_source_does_not_widen_the_authenticated_reader_binding() {
    let objects =
        Arc::new(PortalObjectRecipient::new(NamespaceId::from_raw(2)).with_clipboard_trial());
    let mut files = open(&objects, 1);
    let mut other = open(&objects, 2);
    let profile = files.open(&Node::ClipboardV2, OpenFlags(0)).unwrap();
    let producer = Arc::new(Producer {
        limit: 65_536,
        observed: Mutex::default(),
    });
    let c = start(&objects, &producer, &PortalExecutionFence::default());
    assert_eq!(send(&c, 1, 65_536), Ok(()));
    assert_eq!(*producer.observed.lock().unwrap(), [65_536]);
    for name in [b"transfer".as_slice(), b"transfer-v2", b"watch"] {
        assert_eq!(
            other.lookup(&Node::Root, WalkName::Child(name)),
            Err(Errno::ENOENT)
        );
    }
    let data = files
        .lookup(&Node::Root, WalkName::Child(b"transfer-v2"))
        .unwrap();
    let mut handle = files.open(&data, OpenFlags(0)).unwrap();
    assert_eq!(
        files.read(&data, &mut handle, 0, 1),
        Ok(ReadOutcome::Ready(vec![0xff]))
    );
    files.release(Node::ClipboardV2, Some(profile));
    assert_eq!(files.read(&data, &mut handle, 0, 1), Err(Errno::ESTALE));
}
