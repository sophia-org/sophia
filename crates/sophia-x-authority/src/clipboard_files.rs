//! X protocol adapters for the shared portal transfer owner.
use crate::{
    ClipboardSelectionExecutionError as Failure, ClipboardSelectionExecutionOutcome,
    ClipboardSourcePayload, XServerFrontendClipboardExecutor,
};
use sophia_portal::{
    coordinator::{
        PortalAccessLease, PortalCollection, PortalRecipient, PortalSource,
        PortalTransferCoordinator, PortalTransferFailure,
    },
    execution_fence::PortalExecutionFence,
    files::PortalFileExecution,
    handlers::{
        ClipboardPayloadHandler, OfferedPayloadHandler, PortalPayloadHandler, validate_mime_bytes,
    },
};
use sophia_protocol::{
    PortalGrant, PortalRequest, PortalTransferId, portal_files::PortalFileLimits,
};
use std::{
    sync::{
        Arc, Mutex, TryLockError,
        mpsc::{self, Receiver},
    },
    time::Duration,
};

pub use sophia_portal::coordinator::PortalPolicy as XClipboardPortalPolicy;

#[derive(Clone)]
pub struct XClipboardPortal {
    pub policy: Arc<dyn XClipboardPortalPolicy>,
    pub fence: PortalExecutionFence,
    pub broker_generation: u64,
}

/// Authority-owned source adapter. An explicit selection can feed a recipient
/// in any protocol; no synthetic X recipient window is needed for that path.
pub struct XClipboardSource {
    pub(crate) executor: XServerFrontendClipboardExecutor,
    pub(crate) payloads: Mutex<Receiver<ClipboardSourcePayload>>,
    pub(crate) selection: Option<(sophia_protocol::NamespaceId, crate::XAtom)>,
}
impl PortalSource for XClipboardSource {
    fn clipboard_payload_limit(&self) -> u64 {
        self.executor.clipboard_payload_limit()
    }
    fn generation(&self, request: &PortalRequest) -> Option<u64> {
        if let Some((namespace, selection)) = self.selection {
            if request.transfer.source_namespace != namespace
                || request.transfer.kind != sophia_protocol::PortalTransferKind::Clipboard
            {
                return None;
            }
            return self
                .executor
                .selection_source_generation(namespace, selection);
        }
        self.executor.source_generation(request)
    }
    fn collect(
        &self,
        request: &PortalRequest,
        grant: &PortalGrant,
        wait: &PortalCollection,
    ) -> Result<Vec<u8>, PortalTransferFailure> {
        if self.selection.is_some() && request.transfer.mime_type.as_deref() == Some("TARGETS") {
            return Ok(Vec::new());
        }
        // One collection owns the receiver from proxy start through discard
        // and drain, so a registration sharing this source can neither drain
        // another grant's payload nor wait on it under the fence.
        let payloads = match self.payloads.try_lock() {
            Ok(payloads) => payloads,
            Err(TryLockError::WouldBlock) => return Err(PortalTransferFailure::Pressure),
            Err(TryLockError::Poisoned(_)) => return Err(PortalTransferFailure::Source),
        };
        // A drop is rechecked against the presented target before any byte
        // is asked of its source.
        let drag = grant.kind == sophia_protocol::PortalTransferKind::DragAndDrop;
        if drag && !self.executor.drag_target_current(grant.transfer) {
            return Err(PortalTransferFailure::Cancelled);
        }
        let limit = usize::try_from(
            wait.clipboard_payload_limit
                .min(self.clipboard_payload_limit()),
        )
        .unwrap_or(usize::MAX);
        let result = (|| {
            wait.fence
                .execute(wait.revision, grant.deadline_msec, || {
                    if let Some((_, selection)) = self.selection {
                        self.executor.request_selection_source(
                            grant,
                            selection,
                            request.transfer.mime_type.as_deref().unwrap_or(""),
                            limit,
                        )
                    } else {
                        self.executor.request_source_within(grant, limit)
                    }
                })
                .ok_or(PortalTransferFailure::Cancelled)?
                .map_err(|_| PortalTransferFailure::Source)?;
            loop {
                let remaining = wait.remaining()?;
                // A cancelled drop stops waiting now; the discard below frees
                // its source proxy and this slot. Other transfers are not polled.
                if drag && !self.executor.drag_collection_live(grant.transfer) {
                    return Err(PortalTransferFailure::Cancelled);
                }
                match payloads.recv_timeout(remaining.min(Duration::from_millis(10))) {
                    Ok(payload) if payload.transfer == grant.transfer => {
                        return payload.bytes.map_err(|_| PortalTransferFailure::Source);
                    }
                    Ok(_) | Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Err(_) => return Err(PortalTransferFailure::Source),
                }
            }
        })();
        // A payload is sent only under the runtime lock while its proxy
        // exists. After discard nothing for this or an earlier transfer can
        // arrive, so the drain leaves the channel empty: at most one
        // conversion's bytes are ever queued.
        let _ = self.executor.discard_source(grant.transfer);
        while payloads.try_recv().is_ok() {}
        result
    }
}
impl PortalRecipient for XServerFrontendClipboardExecutor {
    fn clipboard_payload_limit(&self) -> u64 {
        XServerFrontendClipboardExecutor::clipboard_payload_limit(self)
    }
    fn execute(&self, work: &PortalFileExecution, lease: PortalAccessLease) -> bool {
        matches!(
            self.execute_portal(work, &lease),
            Ok(ClipboardSelectionExecutionOutcome::Handoff(_))
        )
    }
    fn failed(&self, transfer: PortalTransferId, reason: PortalTransferFailure) {
        if std::env::var_os("SOPHIA_LIVE_SESSION_DIAGNOSTIC").is_some() {
            tracing::info!(
                "sophia_portal_transfer schema=1 status=failed stage={reason:?} content=redacted"
            );
        }
        let _ = self.fail(transfer, Failure::Denied);
    }
}

struct SelectionHandler {
    executor: XServerFrontendClipboardExecutor,
    fence: PortalExecutionFence,
}

impl PortalPayloadHandler for SelectionHandler {
    fn supports(&self, kind: sophia_protocol::PortalTransferKind) -> bool {
        ClipboardPayloadHandler.supports(kind)
            || kind == sophia_protocol::PortalTransferKind::DragAndDrop
    }

    fn bind_offer(
        &self,
        request: &PortalRequest,
    ) -> Result<Option<Arc<[String]>>, sophia_9p::Errno> {
        let revision = self.fence.revision();
        let offer = self.executor.clipboard_offer(request, revision)?;
        if offer.is_none()
            && matches!(
                request.transfer.mime_type.as_deref(),
                Some("TARGETS" | "UTF8_STRING" | "text/plain" | "text/plain;charset=utf-8")
            )
        {
            return Ok(None);
        }
        OfferedPayloadHandler {
            kind: request.transfer.kind,
            lookup: |_: &PortalRequest| offer.clone(),
        }
        .bind_offer(request)
    }

    fn validate(&self, request: &PortalRequest, payload: &[u8]) -> Result<(), sophia_9p::Errno> {
        match request.transfer.mime_type.as_deref() {
            Some("TARGETS") => crate::runtime::clipboard_targets(payload)
                .map(|_| ())
                .ok_or(sophia_9p::Errno::EINVAL),
            Some("UTF8_STRING") => ClipboardPayloadHandler.validate(request, payload),
            // X supplies the exact byte count at PayloadBegin, after conversion.
            Some(name) => validate_mime_bytes(name, payload),
            None => Err(sophia_9p::Errno::EINVAL),
        }
    }
}

pub(crate) struct ClipboardFileCoordinator(PortalTransferCoordinator);
impl ClipboardFileCoordinator {
    pub(crate) fn start(
        settings: XClipboardPortal,
        executor: XServerFrontendClipboardExecutor,
        payloads: Receiver<ClipboardSourcePayload>,
    ) -> std::io::Result<Self> {
        PortalTransferCoordinator::start(
            settings.policy,
            Arc::new(XClipboardSource {
                executor: executor.clone(),
                payloads: Mutex::new(payloads),
                selection: None,
            }),
            Arc::new(executor.clone()),
            Arc::new(SelectionHandler {
                executor,
                fence: settings.fence.clone(),
            }),
            settings.fence,
            PortalFileLimits::defaults(settings.broker_generation),
        )
        .map(Self)
    }
    pub(crate) fn enqueue(&self, transfer: sophia_protocol::PortalTransfer) {
        self.0.enqueue(transfer);
    }
}
