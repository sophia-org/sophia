//! One operator-selected object behind one provisioned portal-client export.
//! The peer can choose a type or cancel. It cannot supply a path or a handler.
use crate::{
    coordinator::{
        PortalAccessLease, PortalCollection, PortalPolicy, PortalRecipient, PortalSource,
        PortalTransferCoordinator, PortalTransferFailure as Failure,
    },
    execution_fence::PortalExecutionFence,
    files::PortalFileExecution,
    handlers::{PortalPayloadHandler, validate_mime_bytes},
    recipient_object::PortalObjectRecipient,
};
use sophia_9p::Errno;
pub use sophia_portal_protocol::handoff::Operation;
use sophia_portal_protocol::handoff::{Identity, Offer, READ_BYTES, Selection};
use sophia_protocol::{
    NamespaceId, PortalDecision, PortalGrant, PortalRequest, PortalTransfer, PortalTransferId,
    PortalTransferKind, portal_files::PortalFileLimits,
};
use std::{
    io,
    num::NonZeroU64,
    os::fd::OwnedFd,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::Receiver,
    },
};

#[cfg(all(
    feature = "portal-transport",
    target_os = "linux",
    target_pointer_width = "64",
    target_has_atomic = "64"
))]
mod files;
#[path = "../tests/support/handoff.rs"]
mod tests;
mod view;
pub(crate) use view::Opened;

fn invalid() -> io::Error {
    io::ErrorKind::InvalidInput.into()
}

/// Session serializes the final effect with independent grant revocation.
/// Never call back into the portal fence from either method.
pub trait Lifetime: Send + Sync {
    fn live(&self) -> bool;
    fn commit(&self, effect: &mut dyn FnMut() -> bool) -> bool;
}

pub struct Item(Kind);
enum Kind {
    Uri(Operation, String),
    #[cfg(all(
        feature = "portal-transport",
        target_os = "linux",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    File(files::Local),
}
impl Item {
    pub fn uri(operation: Operation, uri: String) -> io::Result<Self> {
        if !operation.accepts_uri(uri.as_bytes()) {
            return Err(invalid());
        }
        Ok(Self(Kind::Uri(operation, uri)))
    }
    fn operation(&self) -> Operation {
        match &self.0 {
            Kind::Uri(op, _) => *op,
            #[cfg(all(
                feature = "portal-transport",
                target_os = "linux",
                target_pointer_width = "64",
                target_has_atomic = "64"
            ))]
            Kind::File(files::Local::Open { .. }) => Operation::Open,
            #[cfg(all(
                feature = "portal-transport",
                target_os = "linux",
                target_pointer_width = "64",
                target_has_atomic = "64"
            ))]
            Kind::File(files::Local::Save { .. }) => Operation::Save,
        }
    }
    fn current(&self) -> bool {
        match &self.0 {
            Kind::Uri(..) => true,
            #[cfg(all(
                feature = "portal-transport",
                target_os = "linux",
                target_pointer_width = "64",
                target_has_atomic = "64"
            ))]
            Kind::File(local) => local.current(),
        }
    }
}

/// Supplied by the trusted owner. Save reverses which end is the independent client.
pub struct Approval {
    pub source: NamespaceId,
    pub destination: NamespaceId,
    pub transfer: PortalTransferId,
    pub generation: NonZeroU64,
    pub types: Vec<String>,
    pub item: Item,
}

impl Approval {
    pub fn peer(&self) -> NamespaceId {
        if self.item.operation() == Operation::Save {
            self.source
        } else {
            self.destination
        }
    }

    /// Consume the approved operation. The registration has no successor.
    pub fn bind(
        self,
        grant: NonZeroU64,
        life: Arc<dyn Lifetime>,
        policy: Arc<dyn PortalPolicy>,
        fence: PortalExecutionFence,
        revision: u64,
    ) -> io::Result<PortalObjectRecipient> {
        let peer = self.peer();
        let operation = self.item.operation();
        let kind = if operation.file() {
            PortalTransferKind::FileHandoff
        } else {
            PortalTransferKind::UriOpen
        };
        let identity = Identity {
            operation,
            grant: grant.get(),
            transfer: self.transfer.raw(),
            generation: self.generation.get(),
        };
        let offer = Offer::new(identity, self.types).map_err(|_| invalid())?;
        if self.source == self.destination
            || !self.source.is_valid()
            || !self.destination.is_valid()
            || !self.transfer.is_valid()
            || !life.live()
            || !self.item.current()
            || !fence.live()
            || fence.revision() != revision
        {
            return Err(invalid());
        }
        let deadline = fence.now_msec().checked_add(10_000).ok_or_else(invalid)?;
        let source = Arc::new(Source {
            offer,
            source: self.source,
            target: self.destination,
            kind,
            item: self.item,
            life,
            active: Mutex::new(State {
                live: true,
                selected: None,
                side: None,
                prepared: None,
            }),
            revision,
            deadline,
            fence: fence.clone(),
            policy: policy.clone(),
        });
        if !source.authorized() {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let sink = Arc::new(Sink {
            source: source.clone(),
            receipt: Mutex::new(None),
        });
        let coordinator = PortalTransferCoordinator::start(
            policy,
            source.clone(),
            sink.clone(),
            source.clone(),
            fence,
            PortalFileLimits::defaults(grant.get()),
        )?;
        let mut objects = PortalObjectRecipient::new(peer);
        objects.handoff = Some(Arc::new(Grant {
            coordinator,
            sink,
            taken: AtomicBool::new(false),
            #[cfg(all(
                feature = "portal-transport",
                target_os = "linux",
                target_pointer_width = "64",
                target_has_atomic = "64"
            ))]
            paired: AtomicBool::new(false),
        }));
        Ok(objects)
    }
}

pub(crate) struct Grant {
    coordinator: PortalTransferCoordinator,
    sink: Arc<Sink>,
    taken: AtomicBool,
    #[cfg(all(
        feature = "portal-transport",
        target_os = "linux",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    paired: AtomicBool,
}

impl Grant {
    pub(crate) fn identity(&self) -> Identity {
        self.sink.source.offer.identity()
    }

    pub(crate) fn expired(&self) -> bool {
        let s = &self.sink.source;
        s.fence.now_msec() >= s.deadline || s.fence.revision() != s.revision || !s.life.live()
    }

    #[cfg(all(
        feature = "portal-transport",
        target_os = "linux",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    pub(crate) fn claim_side(&self) -> bool {
        self.identity().operation.file()
            && !self.expired()
            && !self.paired.swap(true, Ordering::AcqRel)
    }
}

struct State {
    live: bool,
    selected: Option<Selection>,
    side: Option<Arc<OwnedFd>>,
    prepared: Option<Prepared>,
}

struct Prepared {
    bytes: Vec<u8>,
    #[cfg(all(
        feature = "portal-transport",
        target_os = "linux",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    file: Option<std::fs::File>,
}

struct Source {
    source: NamespaceId,
    target: NamespaceId,
    kind: PortalTransferKind,
    item: Item,
    offer: Offer,
    life: Arc<dyn Lifetime>,
    active: Mutex<State>,
    revision: u64,
    deadline: u64,
    fence: PortalExecutionFence,
    policy: Arc<dyn PortalPolicy>,
}

impl Source {
    fn live(&self) -> bool {
        self.fence.now_msec() < self.deadline
            && self.life.live()
            && self.item.current()
            && self.active.lock().is_ok_and(|state| state.live)
    }

    fn transfer(&self, index: usize, _declared: u64) -> PortalTransfer {
        let id = self.offer.identity();
        PortalTransfer {
            transfer: PortalTransferId::from_raw(id.transfer),
            source_namespace: self.source,
            target_namespace: self.target,
            kind: self.kind,
            mime_type: Some(self.offer.types()[index].clone()),
            byte_size: match &self.item.0 {
                Kind::Uri(_, uri) => uri.len() as u64,
                #[cfg(all(
                    feature = "portal-transport",
                    target_os = "linux",
                    target_pointer_width = "64",
                    target_has_atomic = "64"
                ))]
                Kind::File(local) => local.size(_declared),
            },
            generation: id.generation,
            decision: PortalDecision::Pending,
        }
    }

    fn authorized(&self) -> bool {
        self.live()
            && self.offer.types().iter().enumerate().all(|(index, _)| {
                crate::coordinator::permitted(
                    &*self.policy,
                    &PortalRequest {
                        transfer: self.transfer(index, 0),
                        deadline_msec: self.deadline,
                    },
                )
            })
    }

    fn selection(&self, request: &PortalRequest) -> Option<Selection> {
        let selected = self.active.lock().ok()?.selected?;
        let expected = self.transfer(usize::from(selected.index() - 1), selected.declared());
        let t = &request.transfer;
        (t.transfer == expected.transfer
            && t.kind == expected.kind
            && t.generation == expected.generation
            && t.source_namespace == expected.source_namespace
            && t.target_namespace == expected.target_namespace
            && t.mime_type == expected.mime_type
            && t.byte_size == expected.byte_size)
            .then_some(selected)
    }

    fn cancel(&self) {
        if let Ok(mut slot) = self.active.lock() {
            slot.live = false;
            slot.prepared = None;
            slot.side = None;
        }
    }
}

impl PortalPayloadHandler for Source {
    fn supports(&self, kind: PortalTransferKind) -> bool {
        kind == self.kind
    }
    fn bind_offer(&self, request: &PortalRequest) -> Result<Option<Arc<[String]>>, Errno> {
        self.selection(request).ok_or(Errno::ESTALE)?;
        Ok(Some(self.offer.types().into()))
    }
    fn validate(&self, request: &PortalRequest, payload: &[u8]) -> Result<(), Errno> {
        let selection = self.selection(request).ok_or(Errno::ESTALE)?;
        if payload.len() as u64 != request.transfer.byte_size {
            return Err(Errno::EINVAL);
        }
        validate_mime_bytes(
            &self.offer.types()[usize::from(selection.index() - 1)],
            payload,
        )
    }
}

impl PortalSource for Source {
    fn generation(&self, request: &PortalRequest) -> Option<u64> {
        self.selection(request)?;
        self.live().then_some(self.offer.identity().generation)
    }
    fn collect(
        &self,
        request: &PortalRequest,
        grant: &PortalGrant,
        wait: &PortalCollection,
    ) -> Result<Vec<u8>, Failure> {
        wait.remaining()?;
        let selection = self.selection(request).ok_or(Failure::Cancelled)?;
        if self.generation(request) != Some(grant.source_generation)
            || wait.revision != self.revision
        {
            return Err(Failure::Cancelled);
        }
        let prepared = match &self.item.0 {
            Kind::Uri(_, uri) => Prepared {
                bytes: uri.as_bytes().to_vec(),
                #[cfg(all(
                    feature = "portal-transport",
                    target_os = "linux",
                    target_pointer_width = "64",
                    target_has_atomic = "64"
                ))]
                file: None,
            },
            #[cfg(all(
                feature = "portal-transport",
                target_os = "linux",
                target_pointer_width = "64",
                target_has_atomic = "64"
            ))]
            Kind::File(local) => {
                let side = self
                    .active
                    .lock()
                    .map_err(|_| Failure::Source)?
                    .side
                    .clone()
                    .ok_or(Failure::Cancelled)?;
                let (bytes, file) = local
                    .prepare(&side, selection)
                    .map_err(|_| Failure::Source)?;
                Prepared {
                    bytes,
                    file: Some(file),
                }
            }
        };
        wait.remaining()?;
        let mut slot = self.active.lock().map_err(|_| Failure::Source)?;
        if !slot.live || slot.selected != Some(selection) || slot.prepared.is_some() {
            return Err(Failure::Cancelled);
        }
        let bytes = prepared.bytes.clone();
        slot.prepared = Some(prepared);
        Ok(bytes)
    }
}

struct Sink {
    source: Arc<Source>,
    receipt: Mutex<Option<(PortalAccessLease, Vec<u8>)>>,
}
impl PortalRecipient for Sink {
    fn live(&self) -> bool {
        self.source.live()
    }
    fn failed(&self, _: PortalTransferId, _: Failure) {
        self.source.cancel();
    }
    fn execute(&self, work: &PortalFileExecution, lease: PortalAccessLease) -> bool {
        self.install(work, lease).is_some()
    }
}
impl Sink {
    fn install(&self, work: &PortalFileExecution, lease: PortalAccessLease) -> Option<()> {
        let source = &self.source;
        let selected = source.selection(&work.request)?;
        if work.authority_revision != source.revision
            || work.offered_types.as_deref() != Some(source.offer.types())
        {
            return None;
        }
        let mut slot = source.active.lock().ok()?;
        let mut receipt = self.receipt.lock().ok()?;
        let prepared = slot.prepared.take()?;
        if !slot.live || receipt.is_some() || prepared.bytes != work.payload {
            return None;
        }
        let length = work.payload.len() as u64;
        let uri = if source.kind == PortalTransferKind::UriOpen {
            work.payload.as_slice()
        } else {
            &[]
        };
        let bytes = selected.receipt(length, uri).ok()?;
        let installed = source.life.commit(&mut || {
            if !source.item.current() || source.fence.now_msec() >= source.deadline {
                return false;
            }
            match &source.item.0 {
                Kind::Uri(_, _) => true,
                #[cfg(all(
                    feature = "portal-transport",
                    target_os = "linux",
                    target_pointer_width = "64",
                    target_has_atomic = "64"
                ))]
                Kind::File(local) => {
                    let Some((side, file)) = slot.side.as_deref().zip(prepared.file.as_ref())
                    else {
                        return false;
                    };
                    local.publish(side, file, selected, length).is_ok()
                }
            }
        });
        if !installed {
            return None;
        }
        slot.side = None;
        *receipt = Some((lease, bytes));
        Some(())
    }
}
