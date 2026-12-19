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

#[test]
fn larger_collection_requires_both_adapters_and_the_owner() {
    const V1: u64 = 65_536;
    const V2: u64 = 1_048_576;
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
