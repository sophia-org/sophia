//! Single-launch checkpoint handoff for the private WM fixture.
//! Only the Session owner can carry a completed value across launches.
use super::{Arc, EBUSY, Errno};
use std::sync::mpsc::{Receiver, SyncSender, TryRecvError, sync_channel};

const MAX_BYTES: usize = 1024 * 1024;
const HEADER: usize = 12;

#[derive(Clone, Copy, PartialEq)]
struct Scope {
    principal: u64,
    digest: [u8; 32],
}

#[derive(Default)]
pub(in crate::live_session) struct Store(Option<(Scope, Arc<[u8]>)>);

pub(in crate::live_session) struct Receipt<'a> {
    store: &'a mut Store,
    scope: Scope,
    incoming: Receiver<(u64, Arc<[u8]>)>,
}

pub(in crate::live_session) struct Checkpoint {
    current: Arc<[u8]>,
    complete: SyncSender<(u64, Arc<[u8]>)>,
    allowed: Option<u64>,
    reading: bool,
    writing: bool,
}

pub(in crate::live_session::policy_transport_worker) struct Upload {
    transaction: u64,
    size: Option<usize>,
    bytes: Vec<u8>,
}

impl Store {
    // This fixture has one namespace, one WM role and a fixed generation.
    // The mutable borrow serializes replacements. Each gets a fresh channel.
    pub(in crate::live_session) fn begin(
        &mut self,
        principal: u64,
        digest: [u8; 32],
    ) -> (Checkpoint, Receipt<'_>) {
        let scope = Scope { principal, digest };
        let current = self
            .0
            .as_ref()
            .filter(|(key, _)| *key == scope)
            .map(|(_, bytes)| bytes.clone())
            .unwrap_or_default();
        let (complete, incoming) = sync_channel(1);
        (
            Checkpoint {
                current,
                complete,
                allowed: None,
                reading: false,
                writing: false,
            },
            Receipt {
                store: self,
                scope,
                incoming,
            },
        )
    }
}

impl Receipt<'_> {
    pub(in crate::live_session) fn collect(&mut self, expected: u64) -> Result<bool, Errno> {
        match self.incoming.try_recv() {
            Ok((transaction, bytes)) if transaction == expected => {
                self.store.0 = Some((self.scope, bytes));
                Ok(true)
            }
            Err(TryRecvError::Empty) => Ok(false),
            _ => Err(Errno::ESTALE),
        }
    }
}

impl Checkpoint {
    pub(super) fn outcome(&mut self, committed: Option<u64>) {
        self.allowed = committed;
    }

    pub(super) fn size(&self) -> u64 {
        self.current.len() as u64
    }

    pub(super) fn pin(&mut self) -> Result<Arc<[u8]>, Errno> {
        if self.reading {
            return Err(EBUSY);
        }
        self.reading = true;
        Ok(self.current.clone())
    }

    pub(super) fn release(&mut self, writer: bool) {
        if writer {
            self.writing = false;
        } else {
            self.reading = false;
        }
    }

    pub(super) fn start(&mut self) -> Result<Upload, Errno> {
        if self.writing {
            return Err(EBUSY);
        }
        let transaction = self.allowed.ok_or(Errno::EACCES)?;
        self.writing = true;
        Ok(Upload {
            transaction,
            size: None,
            bytes: Vec::new(),
        })
    }

    pub(super) fn write(
        &mut self,
        upload: &mut Upload,
        offset: u64,
        data: &[u8],
    ) -> Result<u32, Errno> {
        if self.allowed != Some(upload.transaction) {
            return Err(Errno::ESTALE);
        }
        if let Err(error) = upload.append(offset, data) {
            // An invalid fragment poisons this attempt. No prefix can publish.
            self.allowed = None;
            return Err(error);
        }
        if upload.size == Some(upload.bytes.len()) {
            self.allowed = None;
            let complete: Arc<[u8]> = std::mem::take(&mut upload.bytes).into();
            self.complete
                .try_send((upload.transaction, complete.clone()))
                .map_err(|_| Errno::ESTALE)?;
            self.current = complete;
        }
        Ok(data.len() as u32)
    }
}

impl Upload {
    fn append(&mut self, offset: u64, data: &[u8]) -> Result<(), Errno> {
        if let Some(size) = self.size {
            if offset != (HEADER + self.bytes.len()) as u64
                || data.is_empty()
                || data.len() > size - self.bytes.len()
            {
                return Err(Errno::EINVAL);
            }
            self.bytes.extend_from_slice(data);
        } else {
            if offset != 0 || data.len() != HEADER {
                return Err(Errno::EINVAL);
            }
            if u64::from_le_bytes(data[..8].try_into().unwrap()) != self.transaction {
                return Err(Errno::ESTALE);
            }
            let size = u32::from_le_bytes(data[8..].try_into().unwrap()) as usize;
            if !(1..=MAX_BYTES).contains(&size) {
                return Err(Errno::EINVAL);
            }
            self.size = Some(size);
        }
        Ok(())
    }
}

#[path = "../../../../tests/support/private_checkpoint.rs"]
mod tests;
