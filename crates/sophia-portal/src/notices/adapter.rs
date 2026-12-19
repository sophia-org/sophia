//! The coordinator supplies the grant and fences installation. A lease
//! retained by the queue must not keep that queue alive.
use super::*;

pub(super) struct Adapter {
    pub queue: Weak<Mutex<Queue>>,
    pub fence: PortalExecutionFence,
}

impl Adapter {
    fn current<T>(&self, r: &PortalRequest, f: impl FnOnce(&mut Entry) -> T) -> Option<T> {
        let t = &r.transfer;
        let table = self.queue.upgrade()?;
        let mut q = table.lock().ok()?;
        let p = q.presenter.as_ref()?;
        if t.target_namespace != p.namespace
            || !(p.live)()
            || t.kind != PortalTransferKind::Notification
            || t.mime_type.as_deref() != Some(MIME)
        {
            return None;
        }
        let e = q
            .entries
            .iter_mut()
            .find(|e| e.ticket == t.transfer.raw())?;
        if e.sender.namespace != t.source_namespace
            || e.publication.id.generation != t.generation
            || !(e.sender.live)()
            || self.fence.now_msec() >= e.expires
        {
            return None;
        }
        Some(f(e))
    }
}

impl PortalPayloadHandler for Adapter {
    fn supports(&self, kind: PortalTransferKind) -> bool {
        kind == PortalTransferKind::Notification
    }
    fn validate(&self, request: &PortalRequest, bytes: &[u8]) -> Result<(), Errno> {
        let item = Publication::decode(bytes).map_err(|_| Errno::EINVAL)?;
        if bytes.len() as u64 != request.transfer.byte_size
            || self.current(request, |e| e.publication == item) != Some(true)
        {
            return Err(Errno::ESTALE);
        }
        Ok(())
    }
}

impl PortalSource for Adapter {
    fn generation(&self, request: &PortalRequest) -> Option<u64> {
        self.current(request, |e| e.publication.id.generation)
    }
    fn collect(
        &self,
        request: &PortalRequest,
        grant: &PortalGrant,
        wait: &PortalCollection,
    ) -> Result<Vec<u8>, Failure> {
        wait.remaining()?;
        self.current(request, |e| {
            if e.sender.revision != wait.revision
                || grant.source_generation != e.publication.id.generation
            {
                return Err(Failure::Cancelled);
            }
            e.publication.encode().map_err(|_| Failure::Source)
        })
        .ok_or(Failure::Cancelled)?
    }
}

impl PortalRecipient for Adapter {
    fn execute(&self, work: &PortalFileExecution, lease: PortalAccessLease) -> bool {
        self.current(&work.request, |e| {
            if work.authority_revision != e.sender.revision
                || e.lease.is_some()
                || e.admission_late(self.fence.now_msec())
                || e.publication.encode().as_ref() != Ok(&work.payload)
            {
                return false;
            }
            e.lease = Some(Arc::new(lease));
            true
        }) == Some(true)
    }
    fn failed(&self, transfer: PortalTransferId, _: Failure) {
        if let Some(q) = self.queue.upgrade()
            && let Ok(mut state) = q.lock()
            && let Some(i) = state
                .entries
                .iter()
                .position(|e| e.ticket == transfer.raw() && e.lease.is_none())
            && let Some(e) = state.entries.remove(i)
        {
            let _ = e.result.set(Outcome::Refused);
        }
    }
}
