//! Real common coordinator and files handoff; policy and source bytes supplied.
#![cfg(test)]
use sophia_portal::{
    coordinator::*, execution_fence::PortalExecutionFence, handlers::ClipboardPayloadHandler,
    recipient_object::PortalObjectRecipient,
};
use sophia_protocol::{portal_files::PortalFileLimits, *};
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};
use std::time::Duration;
#[path = "mime_offer.rs"]
pub mod mime;

pub struct Source(pub AtomicU64, pub AtomicU64);
impl PortalSource for Source {
    fn clipboard_payload_limit(&self) -> u64 {
        1048576
    }
    fn generation(&self, _: &PortalRequest) -> Option<u64> {
        Some(self.0.load(Ordering::Acquire))
    }
    fn collect(
        &self,
        request: &PortalRequest,
        _: &PortalGrant,
        wait: &PortalCollection,
    ) -> Result<Vec<u8>, PortalTransferFailure> {
        wait.remaining()?;
        self.1.fetch_add(1, Ordering::Relaxed);
        match request.transfer.mime_type.as_deref() {
            Some(mime::BINARY) => Ok(mime::bytes(request.transfer.byte_size as usize)),
            Some("UTF8_STRING") => Ok(b"granted".to_vec()),
            _ => panic!("unoffered type reached collection"),
        }
    }
}
pub struct Policy;
impl PortalPolicy for Policy {
    fn namespace(&self, id: NamespaceId) -> Option<NamespaceContext> {
        matches!(id.raw(), 1 | 2).then(|| {
            NamespaceContext::new(id, NamespaceProfile::Confined, NamespaceCapabilities::ALL)
                .unwrap()
        })
    }
    fn allow(&self, request: &PortalRequest) -> bool {
        request.transfer.source_namespace.raw() == 1 && request.transfer.target_namespace.raw() == 2
    }
}
pub struct Fixture {
    pub objects: Arc<PortalObjectRecipient>,
    pub source: Arc<Source>,
    pub fence: PortalExecutionFence,
    pub coordinator: PortalTransferCoordinator,
    source_namespace: NamespaceId,
}
impl Fixture {
    pub fn new() -> Self {
        Self::with_policy(Arc::new(Policy), NamespaceId::from_raw(1))
    }
    pub fn with_policy(policy: Arc<dyn PortalPolicy>, source_namespace: NamespaceId) -> Self {
        Self::with_handler(policy, source_namespace, Arc::new(ClipboardPayloadHandler))
    }
    pub fn binary() -> Self {
        let f = Self::with_handler(
            Arc::new(Policy),
            NamespaceId::from_raw(1),
            Arc::new(mime::handler()),
        );
        f.send(1, mime::BINARY, 65536);
        f
    }
    pub fn with_handler(
        policy: Arc<dyn PortalPolicy>,
        source_namespace: NamespaceId,
        handler: Arc<dyn sophia_portal::handlers::PortalPayloadHandler>,
    ) -> Self {
        let objects = Arc::new(PortalObjectRecipient::new(NamespaceId::from_raw(2)));
        let source = Arc::new(Source(AtomicU64::new(9), AtomicU64::new(0)));
        let fence = PortalExecutionFence::default();
        let coordinator = PortalTransferCoordinator::start(
            policy,
            source.clone(),
            objects.clone(),
            handler,
            fence.clone(),
            PortalFileLimits::defaults(1),
        )
        .unwrap();
        Self {
            objects,
            source,
            fence,
            coordinator,
            source_namespace,
        }
    }
    pub fn transfer(&self, id: u64) {
        self.send(id, "UTF8_STRING", 7);
    }
    fn send(&self, id: u64, mime: &str, size: u64) {
        assert_eq!(
            self.coordinator
                .enqueue(PortalTransfer {
                    transfer: PortalTransferId::from_raw(id),
                    source_namespace: self.source_namespace,
                    target_namespace: NamespaceId::from_raw(2),
                    kind: PortalTransferKind::Clipboard,
                    mime_type: Some(mime.into()),
                    byte_size: size,
                    decision: PortalDecision::Pending,
                    generation: self.source.0.load(Ordering::Acquire),
                })
                .recv_timeout(Duration::from_secs(3))
                .unwrap(),
            Ok(())
        );
    }
}
