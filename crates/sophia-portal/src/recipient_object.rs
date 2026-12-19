//! Bounded immutable objects installed by an admitted recipient. The frontend
//! owns names and fids; this store owns the payload and its non-forgeable lease.
use crate::{
    coordinator::{PortalAccessLease, PortalRecipient, PortalTransferFailure},
    files::PortalFileExecution,
};
use sophia_9p::Errno;
use sophia_protocol::{
    NamespaceId, PortalTransferId, PortalTransferKind, portal_files::PortalFileRevision,
};
use std::sync::{Arc, Mutex};

struct Object {
    reader: Option<u64>,
    lease: PortalAccessLease,
    bytes: Vec<u8>,
    frame: Option<Arc<crate::capture_frame::PortalCaptureFrame>>,
}
struct State {
    reader: Option<u64>,
    next: u64,
    current: Option<(u64, Arc<Object>)>,
}
pub struct PortalObjectRecipient {
    namespace: NamespaceId,
    pub(crate) clipboard_trial: bool,
    pub(crate) provider: Option<Arc<crate::coordinator::PolicyGrant>>,
    pub(crate) handoff: Option<Arc<crate::handoff::Grant>>,
    pub(crate) notifications: Option<Arc<crate::notices::Grant>>,
    state: Mutex<State>,
    capture_requests: Option<Arc<crate::capture_requests::CaptureRequestQueue>>,
}
impl PortalObjectRecipient {
    pub fn namespace(&self) -> NamespaceId {
        self.namespace
    }
    pub fn new(namespace: NamespaceId) -> Self {
        Self {
            namespace,
            clipboard_trial: false,
            provider: None,
            handoff: None,
            notifications: None,
            capture_requests: None,
            state: Mutex::new(State {
                next: 1,
                reader: None,
                current: None,
            }),
        }
    }
    /// Construct a private endpoint for one provisioned provider. Never
    /// attach these rights to the namespace's ordinary recipient store.
    pub fn policy_provider(
        namespace: NamespaceId,
        generation: std::num::NonZeroU64,
        desk: Arc<crate::coordinator::PortalPrompts>,
        live: impl Fn() -> bool + Send + Sync + 'static,
    ) -> Self {
        let mut provider = Self::new(namespace);
        provider.provider = Some(Arc::new(crate::coordinator::PolicyGrant {
            desk,
            generation: generation.get(),
            live: Box::new(live),
        }));
        provider
    }
    /// Allow an authenticated recipient to opt in by opening clipboard-v2.
    pub fn with_clipboard_trial(mut self) -> Self {
        self.clipboard_trial = true;
        self
    }
    pub(crate) fn open_reader(&self) -> Result<u64, Errno> {
        let mut state = self.state.lock().map_err(|_| Errno::EIO)?;
        if state.reader.is_some() {
            return Err(Errno::EAGAIN);
        }
        let id = state.next;
        state.next = id.checked_add(1).ok_or(Errno::ENOSPC)?;
        state.reader = Some(id);
        Ok(id)
    }
    /// Free the retained bytes and grant even if the reader never clunks.
    pub(crate) fn expire_reader_object(&self, id: u64) {
        if let Ok(mut state) = self.state.try_lock()
            && state
                .current
                .as_ref()
                .is_some_and(|(_, obj)| obj.reader == Some(id) && obj.lease.expired())
        {
            state.current = None;
        }
    }
    pub(crate) fn close_reader(&self, id: u64) {
        if let Ok(mut state) = self.state.lock()
            && state.reader == Some(id)
        {
            state.reader = None;
            if state
                .current
                .as_ref()
                .is_some_and(|(_, obj)| obj.reader == Some(id))
            {
                state.current = None;
            }
        }
    }
    /// Capture the exact open instance. A later open requires a new registration.
    pub fn clipboard_reader(self: &Arc<Self>) -> Option<Arc<dyn PortalRecipient>> {
        let id = self.state.lock().ok()?.reader?;
        Some(Arc::new(ClipboardReader {
            owner: self.clone(),
            id,
        }))
    }
    pub fn with_capture_requests(
        mut self,
        requests: Arc<crate::capture_requests::CaptureRequestQueue>,
    ) -> Self {
        self.capture_requests = Some(requests);
        self
    }
    pub fn capture_requests(&self) -> Option<&Arc<crate::capture_requests::CaptureRequestQueue>> {
        self.capture_requests.as_ref()
    }
    /// The export's check/open/metadata/read paths all use this same check.
    /// A removed incarnation is stale, even when the pathname has a successor.
    pub fn read(&self, qid: u64, offset: u64, count: u32) -> Result<Vec<u8>, Errno> {
        self.with_object(qid, |object| {
            let bytes = &object.bytes;
            let start = usize::try_from(offset)
                .unwrap_or(usize::MAX)
                .min(bytes.len());
            bytes[start..]
                .iter()
                .take(if object.reader.is_some() {
                    count.min(16 * 1024)
                } else {
                    count
                } as usize)
                .copied()
                .collect()
        })
    }
    /// Keep the exact binding and its source authority live for one bounded,
    /// nonblocking socket write. The callback must not reenter this owner.
    pub(crate) fn with_delivery<T>(
        &self,
        qid: u64,
        deliver: impl FnOnce() -> T,
    ) -> Result<T, Errno> {
        self.with_object(qid, |_| deliver())
    }

    fn with_object<T>(&self, qid: u64, read: impl FnOnce(&Object) -> T) -> Result<T, Errno> {
        let object = {
            let state = self.state.lock().map_err(|_| Errno::EIO)?;
            state
                .current
                .as_ref()
                .filter(|(current, _)| *current == qid)
                .map(|(_, object)| object.clone())
                .ok_or(Errno::ESTALE)?
        };
        object
            .lease
            .with_access(|| {
                let state = self.state.lock().map_err(|_| Errno::EIO)?;
                if state
                    .current
                    .as_ref()
                    .is_none_or(|(current, _)| *current != qid)
                {
                    return Err(Errno::ESTALE);
                }
                Ok(read(&object))
            })
            .ok_or(Errno::ESTALE)?
    }
    pub(crate) fn check_reader(&self, qid: u64, reader: Option<u64>) -> Result<(), Errno> {
        self.with_object(qid, |obj| {
            if obj.reader.is_none() || obj.reader == reader {
                Ok(())
            } else {
                Err(Errno::ESTALE)
            }
        })?
    }
    pub fn current(&self) -> Result<u64, Errno> {
        self.current_matching(|_| true)
    }
    pub(crate) fn current_matching(
        &self,
        visible: impl FnOnce(Option<u64>) -> bool,
    ) -> Result<u64, Errno> {
        let qid = self
            .state
            .lock()
            .map_err(|_| Errno::EIO)?
            .current
            .as_ref()
            .filter(|(_, obj)| visible(obj.reader))
            .map(|(qid, _)| *qid)
            .ok_or(Errno::ENOENT)?;
        self.with_object(qid, |_| ())?;
        Ok(qid)
    }
    pub fn size(&self, qid: u64) -> Result<u64, Errno> {
        self.with_object(qid, |object| object.bytes.len() as u64)
    }
    pub fn frame_size(&self, qid: u64) -> Result<u64, Errno> {
        self.with_object(qid, |object| {
            object
                .frame
                .as_ref()
                .map(|frame| frame.rgba().len() as u64)
                .ok_or(Errno::ENOENT)
        })?
    }
    pub fn read_frame(&self, qid: u64, offset: u64, count: u32) -> Result<Vec<u8>, Errno> {
        self.with_object(qid, |object| {
            let frame = object.frame.as_ref().ok_or(Errno::ENOENT)?;
            let bytes = frame.rgba();
            let start = usize::try_from(offset)
                .unwrap_or(usize::MAX)
                .min(bytes.len());
            // Keep the security barrier bounded even for an oversized caller
            // count. 9P permits short reads; the client continues by offset.
            Ok(bytes[start..]
                .iter()
                .take(count.min(65536) as usize)
                .copied()
                .collect())
        })?
    }
    /// Revoking the frontend's binding never revives an older object.
    pub fn revoke(&self) {
        if let Ok(mut state) = self.state.lock() {
            state.current = None;
            state.reader = None;
        }
    }
}
struct ClipboardReader {
    owner: Arc<PortalObjectRecipient>,
    id: u64,
}
impl PortalRecipient for ClipboardReader {
    fn clipboard_payload_limit(&self) -> u64 {
        PortalFileRevision::ClipboardV2.payload_limit()
    }
    fn live(&self) -> bool {
        self.owner
            .state
            .lock()
            .is_ok_and(|state| state.reader == Some(self.id))
    }
    fn execute(&self, work: &PortalFileExecution, lease: PortalAccessLease) -> bool {
        work.grant.kind == PortalTransferKind::Clipboard
            && self.owner.install(work, lease, Some(self.id))
    }
    fn failed(&self, _: PortalTransferId, _: PortalTransferFailure) {}
}
impl PortalRecipient for PortalObjectRecipient {
    fn execute(&self, work: &PortalFileExecution, lease: PortalAccessLease) -> bool {
        self.install(work, lease, None)
    }
    fn failed(&self, _: PortalTransferId, _: PortalTransferFailure) {}
}
impl PortalObjectRecipient {
    fn install(
        &self,
        work: &PortalFileExecution,
        lease: PortalAccessLease,
        reader: Option<u64>,
    ) -> bool {
        let large = lease.clipboard_payload_limit() > PortalFileRevision::V1.payload_limit();
        if work.grant.target_namespace != self.namespace
            || lease.grant() != &work.grant
            || (large && reader.is_none())
            || work.payload.len() as u64 > lease.clipboard_payload_limit()
        {
            return false;
        }
        let frame = if work.request.transfer.mime_type.as_deref()
            == Some(sophia_protocol::output_capture::OUTPUT_CAPTURE_MIME)
        {
            if work.grant.kind != sophia_protocol::PortalTransferKind::ScreenCapture {
                return false;
            }
            let Some(frame) = lease.capture_frame() else {
                return false;
            };
            if frame
                .info()
                .encode()
                .as_ref()
                .map(|record| record.as_slice())
                != Some(work.payload.as_slice())
                || frame.info().output_generation != work.grant.source_generation
            {
                return false;
            }
            Some(frame)
        } else {
            None
        };
        let Ok(mut state) = self.state.lock() else {
            return false;
        };
        if reader.is_some() && state.reader != reader {
            return false;
        }
        let Some(next) = state.next.checked_add(1) else {
            return false;
        };
        let qid = state.next;
        // This bind replaces exactly one name. Retained fids keep their old
        // Qid, never the new bytes; stale payloads need not remain allocated.
        state.current = Some((
            qid,
            Arc::new(Object {
                // Negotiating a smaller upload never widens the recipient scope.
                reader,
                lease,
                bytes: work.payload.clone(),
                frame,
            }),
        ));
        state.next = next;
        true
    }
}
