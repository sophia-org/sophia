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
