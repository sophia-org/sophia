//! Protocol-neutral orchestration of the bounded upload handoff. This owner
//! contains no X identities, fids or client paths. Adapters retain those facts.
use crate::{
    execution_fence::PortalExecutionFence,
    file_service::SessionPortalFileService,
    files::{PortalFileAuthority, PortalFileExecution},
    handlers::PortalPayloadHandler,
};
use sophia_protocol::{
    NamespaceContext, NamespaceId, PortalBrokerResponseDecision, PortalGrant, PortalGrantState,
    PortalRequest, PortalTransfer, PortalTransferId, PortalTransferKind,
    portal_files::{PortalFileLimits, PortalFileRevision},
};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, SyncSender},
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

mod prompts;
pub use prompts::PortalPrompts;
pub(crate) use prompts::{PolicyFile, PolicyGrant};

pub trait PortalPolicy: Send + Sync {
    #[cfg(all(
        feature = "portal-transport",
        target_os = "linux",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    fn transport_pool(&self) -> Option<&sophia_runtime::local_transport::Pool> {
        None
    }
    /// Owner-derived facts only. Security changes must advance the shared
    /// execution fence before removing or replacing these facts, so a later
    /// re-admission cannot revive a lease from the earlier interval.
    fn namespace(&self, id: NamespaceId) -> Option<NamespaceContext>;
    fn allow(&self, request: &PortalRequest) -> bool;
    /// An additional gate for an operator-selected direction. Keep this
    /// registration even when the provider is absent, so absence denies.
    fn prompts(&self, _: &PortalTransfer) -> Option<&PortalPrompts> {
        None
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PortalTransferFailure {
    Pressure,
    Denied,
    Source,
    Transport,
    Recipient,
    Cancelled,
}

/// Collection may wait off the Session owner thread, bounded by `wait`.
pub trait PortalSource: Send + Sync {
    /// Registration ceiling. The owner selects the limit for each conversion.
    fn clipboard_payload_limit(&self) -> u64 {
        PortalFileRevision::V1.payload_limit()
    }
    /// Serialize source replacement with a retained recipient read. Sources
    /// protected entirely by the common execution fence may use this default;
    /// independently replaceable outputs must hold their own generation guard.
    fn with_generation(
        &self,
        request: &PortalRequest,
        generation: u64,
        effect: &mut dyn FnMut(),
    ) -> bool {
        if self.generation(request) != Some(generation) {
            return false;
        }
        effect();
        true
    }
    /// Optional renderer-owned image for this exact grant. The coordinator
    /// transports only its bounded record; the recipient obtains bytes from
    /// this trusted source, never from a requester-selected path or handle.
    fn capture_frame(
        &self,
        _request: &PortalRequest,
        _grant: &PortalGrant,
    ) -> Option<Arc<crate::capture_frame::PortalCaptureFrame>> {
        None
    }
    /// Read current authority facts without I/O. Generations never repeat
    /// within a registration; replacement/teardown advances the shared fence.
    fn generation(&self, request: &PortalRequest) -> Option<u64>;
    fn collect(
        &self,
        request: &PortalRequest,
        grant: &PortalGrant,
        wait: &PortalCollection,
    ) -> Result<Vec<u8>, PortalTransferFailure>;
}

pub trait PortalRecipient: Send + Sync {
    /// A closed registration cannot be revived by a later open.
    fn live(&self) -> bool {
        true
    }
    /// Registration ceiling. The owner selects the limit for each conversion.
    fn clipboard_payload_limit(&self) -> u64 {
        PortalFileRevision::V1.payload_limit()
    }
    /// Must revalidate retained protocol identity and never wait for network
    /// progress. The common owner holds the security fence around this effect.
    fn execute(&self, work: &PortalFileExecution, lease: PortalAccessLease) -> bool;
    /// Release retained protocol state and fail its waiter at most once.
    fn failed(&self, transfer: PortalTransferId, reason: PortalTransferFailure);
}

/// Recipient access survives successful installation, not its grant deadline
/// or any security/source transition. Only the common handoff can mint this
/// lease; a requester cannot turn a decoded grant into retained authority.
#[derive(Clone)]
pub struct PortalAccessLease {
    _slot: Option<Arc<crate::execution_fence::ClipboardSlot>>,
    clipboard_payload_limit: u64,
    request: PortalRequest,
    grant: PortalGrant,
    revision: u64,
    fence: PortalExecutionFence,
    source: Arc<dyn PortalSource>,
    policy: Arc<dyn PortalPolicy>,
    stopped: Arc<AtomicBool>,
    accepted: Arc<AtomicBool>,
}
impl PortalAccessLease {
    pub fn clipboard_payload_limit(&self) -> u64 {
        self.clipboard_payload_limit
    }
    /// Called only by the recipient inside the common execution fence. Do not
    /// call with_access here: acceptance is published after installation.
    pub(crate) fn capture_frame(&self) -> Option<Arc<crate::capture_frame::PortalCaptureFrame>> {
        self.source.capture_frame(&self.request, &self.grant)
    }
    pub(crate) fn expired(&self) -> bool {
        self.fence.now_msec() >= self.grant.deadline_msec
    }
    pub fn grant(&self) -> &PortalGrant {
        &self.grant
    }
    /// The check and read share the lock/security barrier. `read` may perform
    /// one nonblocking transport write, but must not wait or call back into
    /// the same fence or source.
    pub fn with_access<T>(&self, read: impl FnOnce() -> T) -> Option<T> {
        self.fence
            .execute(self.revision, self.grant.deadline_msec, || {
                // A recipient can see its notification before execute returns.
                if !self.accepted.load(Ordering::Acquire) {
                    return None;
                }
                let mut read = Some(read);
                let mut result = None;
                let current = self.source.with_generation(
                    &self.request,
                    self.grant.source_generation,
                    &mut || {
                        if self.policy_current() {
                            result = read.take().map(|read| read());
                        }
                    },
                );
                current.then_some(result).flatten()
            })
            .flatten()
    }
    fn current(&self) -> bool {
        self.source.generation(&self.request) == Some(self.grant.source_generation)
            && self.policy_current()
    }
    fn policy_current(&self) -> bool {
        !self.stopped.load(Ordering::Acquire) && permitted(self.policy.as_ref(), &self.request)
    }
}

pub(crate) fn permitted(policy: &dyn PortalPolicy, request: &PortalRequest) -> bool {
    let t = &request.transfer;
    policy.namespace(t.source_namespace).is_some_and(|n| {
        n.id == t.source_namespace && n.capabilities.allows_publish(t.kind.capability())
    }) && policy.namespace(t.target_namespace).is_some_and(|n| {
        n.id == t.target_namespace && n.capabilities.allows_request(t.kind.capability())
    }) && policy.allow(request)
}

pub(crate) const COLLECTION_MS: u64 = 2_000;

pub struct PortalCollection {
    recipient: Arc<dyn PortalRecipient>,
    pub clipboard_payload_limit: u64,
    pub deadline: Instant,
    pub revision: u64,
    pub fence: PortalExecutionFence,
    stop: Arc<AtomicBool>,
}
impl PortalCollection {
    pub fn remaining(&self) -> Result<Duration, PortalTransferFailure> {
        let remaining = self.deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero()
            || !self.recipient.live()
            || self.stop.load(Ordering::Acquire)
            || !self.fence.live()
            || self.fence.revision() != self.revision
        {
            Err(PortalTransferFailure::Cancelled)
        } else {
            Ok(remaining)
        }
    }
}

struct Authority {
    recipient: Arc<dyn PortalRecipient>,
    streaming: bool,
    policy: Arc<dyn PortalPolicy>,
    source: Arc<dyn PortalSource>,
    handler: Arc<dyn PortalPayloadHandler>,
    fence: PortalExecutionFence,
}
impl PortalFileAuthority for Authority {
    fn clipboard_streaming(&self) -> bool {
        self.streaming
    }
    fn delivery_fence(&self) -> Option<&PortalExecutionFence> {
        Some(&self.fence)
    }
    #[cfg(all(
        feature = "portal-transport",
        target_os = "linux",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    fn transport_pool(&self) -> Option<&sophia_runtime::local_transport::Pool> {
        self.policy.transport_pool()
    }
    fn namespace(&self, id: NamespaceId) -> Option<NamespaceContext> {
        self.policy.namespace(id)
    }
    fn source_generation(&self, request: &PortalRequest) -> Option<u64> {
        self.source.generation(request)
    }
    fn now_msec(&self) -> u64 {
        self.fence.now_msec()
    }
    fn live(&self) -> bool {
        self.fence.live()
    }
    fn revision(&self) -> u64 {
        self.fence.revision()
    }
    fn allow(&self, request: &PortalRequest) -> bool {
        self.recipient.live()
            && self.handler.supports(request.transfer.kind)
            && self.policy.allow(request)
    }
    fn payload_handler(&self) -> &dyn PortalPayloadHandler {
        &*self.handler
    }
}

struct Work {
    transfer: PortalTransfer,
    revision: u64,
    completion: SyncSender<Result<(), PortalTransferFailure>>,
}
enum Command {
    Transfer(Work),
    Stop,
}
pub struct PortalTransferCoordinator {
    sender: SyncSender<Command>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    recipient: Arc<dyn PortalRecipient>,
    fence: PortalExecutionFence,
    policy: Arc<dyn PortalPolicy>,
    source: Arc<dyn PortalSource>,
}
impl PortalTransferCoordinator {
    /// Wiring is supplied by the trusted owner, never selected by a request.
    pub fn start(
        policy: Arc<dyn PortalPolicy>,
        source: Arc<dyn PortalSource>,
        recipient: Arc<dyn PortalRecipient>,
        handler: Arc<dyn PortalPayloadHandler>,
        fence: PortalExecutionFence,
        limits: PortalFileLimits,
    ) -> std::io::Result<Self> {
        Self::start_buffered(
            policy,
            source,
            recipient,
            handler,
            fence,
            limits,
            (1, COLLECTION_MS),
        )
    }
    pub(crate) fn start_buffered(
        policy: Arc<dyn PortalPolicy>,
        source: Arc<dyn PortalSource>,
        recipient: Arc<dyn PortalRecipient>,
        handler: Arc<dyn PortalPayloadHandler>,
        fence: PortalExecutionFence,
        limits: PortalFileLimits,
        (capacity, lease_ms): (usize, u64),
    ) -> std::io::Result<Self> {
        let streaming = u64::from(limits.max_payload_bytes)
            == PortalFileRevision::V1.payload_limit()
            && source
                .clipboard_payload_limit()
                .min(recipient.clipboard_payload_limit())
                >= PortalFileRevision::ClipboardV2.payload_limit();
        let authority = Authority {
            recipient: recipient.clone(),
            streaming,
            policy: policy.clone(),
            source: source.clone(),
            handler,
            fence: fence.clone(),
        };
        let effect = recipient.clone();
        let guard = fence.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let lease_stop = stop.clone();
        let lease_source = source.clone();
        let lease_policy = policy.clone();
        let (sender, requests) = mpsc::sync_channel::<Command>(capacity);
        let exit_sender = sender.clone();
        let service = SessionPortalFileService::spawn_with_stop(
            authority,
            limits,
            stop.clone(),
            move || {
                let _ = exit_sender.try_send(Command::Stop);
            },
            move |work| {
                let accepted = Arc::new(AtomicBool::new(false));
                let lease = PortalAccessLease {
                    _slot: work.slot.clone(),
                    clipboard_payload_limit: work.payload_limit,
                    request: work.request.clone(),
                    grant: work.grant.clone(),
                    revision: work.authority_revision,
                    fence: guard.clone(),
                    source: lease_source.clone(),
                    policy: lease_policy.clone(),
                    stopped: lease_stop.clone(),
                    accepted: accepted.clone(),
                };
                guard
                    .execute(work.authority_revision, work.grant.deadline_msec, || {
                        if !lease.current() {
                            return false;
                        }
                        let result = effect.execute(&work, lease);
                        accepted.store(result, Ordering::Release);
                        result
                    })
                    .unwrap_or(false)
            },
        )?;
        let stopping = stop.clone();
        let worker_fence = fence.clone();
        let worker_recipient = recipient.clone();
        let collector = source.clone();
        crate::file_service::tests::capture_probe!(probe);
        let thread = std::thread::Builder::new()
            .name("portal-transfer".into())
            .spawn(move || {
                while !stopping.load(Ordering::Acquire) {
                    crate::file_service::tests::before_wait!(probe, "portal-transfer", None);
                    let work = match requests.recv() {
                        Ok(Command::Transfer(work)) => work,
                        Ok(Command::Stop) | Err(_) => break,
                    };
                    if stopping.load(Ordering::Acquire) {
                        worker_recipient
                            .failed(work.transfer.transfer, PortalTransferFailure::Cancelled);
                        let _ = work
                            .completion
                            .try_send(Err(PortalTransferFailure::Cancelled));
                        break;
                    }
                    let transfer = work.transfer.transfer;
                    let result = (|| {
                        let revision =
                            if streaming && work.transfer.kind == PortalTransferKind::Clipboard {
                                PortalFileRevision::ClipboardV2
                            } else {
                                PortalFileRevision::V1
                            };
                        let wait = PortalCollection {
                            recipient: worker_recipient.clone(),
                            clipboard_payload_limit: if revision == PortalFileRevision::V1 {
                                u64::from(limits.max_payload_bytes)
                            } else {
                                revision.payload_limit()
                            },
                            deadline: Instant::now() + Duration::from_millis(COLLECTION_MS),
                            revision: work.revision,
                            fence: worker_fence.clone(),
                            stop: stopping.clone(),
                        };
                        wait.remaining()?;
                        let request = PortalRequest {
                            transfer: work.transfer,
                            deadline_msec: worker_fence
                                .now_msec()
                                .checked_add(lease_ms)
                                .ok_or(PortalTransferFailure::Cancelled)?,
                        };
                        let connection = service
                            .connect(
                                request.transfer.source_namespace,
                                request.transfer.target_namespace,
                                work.revision,
                            )
                            .map_err(|_| PortalTransferFailure::Transport)?;
                        let mut client = connection
                            .into_revision(wait.remaining()?, revision)
                            .map_err(|_| PortalTransferFailure::Transport)?;
                        let PortalBrokerResponseDecision::Allowed(grant) = client
                            .request(request.clone())
                            .map_err(|error| match error {
                                crate::file_client::PortalFileClientError::Remote(
                                    sophia_9p_client::records::Errno::EAGAIN,
                                ) if revision == PortalFileRevision::ClipboardV2 => {
                                    PortalTransferFailure::Pressure
                                }
                                _ => PortalTransferFailure::Transport,
                            })?
                        else {
                            return Err(PortalTransferFailure::Denied);
                        };
                        wait.remaining()?;
                        let payload = collector.collect(&request, &grant, &wait)?;
                        wait.remaining()?;
                        if client
                            .upload(&payload)
                            .map_err(|_| PortalTransferFailure::Transport)?
                            != PortalGrantState::Completed
                        {
                            return Err(PortalTransferFailure::Recipient);
                        }
                        Ok(())
                    })();
                    if let Err(error) = result {
                        worker_recipient.failed(transfer, error);
                    }
                    let _ = work.completion.try_send(result);
                }
                while let Ok(command) = requests.try_recv() {
                    let Command::Transfer(work) = command else {
                        continue;
                    };
                    worker_recipient
                        .failed(work.transfer.transfer, PortalTransferFailure::Cancelled);
                    let _ = work
                        .completion
                        .try_send(Err(PortalTransferFailure::Cancelled));
                }
            })?;
        Ok(Self {
            sender,
            stop,
            thread: Some(thread),
            recipient,
            fence,
            policy,
            source,
        })
    }
    /// Nonblocking admission. Completion means the requester received the
    /// terminal outcome through portal/files, not merely an executor callback.
    pub fn enqueue(
        &self,
        transfer: PortalTransfer,
    ) -> mpsc::Receiver<Result<(), PortalTransferFailure>> {
        self.enqueue_at_revision(transfer, self.fence.revision())
    }
    /// Preserve the security interval of work admitted before asynchronous
    /// rendering. Lock/unlock must not turn that work into a fresh request.
    pub fn enqueue_at_revision(
        &self,
        transfer: PortalTransfer,
        revision: u64,
    ) -> mpsc::Receiver<Result<(), PortalTransferFailure>> {
        let (completion, result) = mpsc::sync_channel(1);
        let work = Work {
            transfer,
            revision,
            completion,
        };
        if let Some(prompts) = self.policy.prompts(&work.transfer) {
            prompts.hold(self, work);
        } else {
            dispatch(&self.sender, &*self.recipient, work);
        }
        result
    }

    pub fn cancel_prompt(&self, transfer: &PortalTransfer) -> bool {
        self.policy
            .prompts(transfer)
            .is_some_and(|p| p.cancel(&self.stop, transfer))
    }
}

impl Work {
    fn refuse(self, recipient: &dyn PortalRecipient, reason: PortalTransferFailure) {
        recipient.failed(self.transfer.transfer, reason);
        let _ = self.completion.try_send(Err(reason));
    }
}

fn dispatch(sender: &SyncSender<Command>, recipient: &dyn PortalRecipient, work: Work) {
    if let Err(error) = sender.try_send(Command::Transfer(work)) {
        let work = match error {
            mpsc::TrySendError::Full(Command::Transfer(work))
            | mpsc::TrySendError::Disconnected(Command::Transfer(work)) => work,
            _ => unreachable!("only transfers are enqueued here"),
        };
        work.refuse(recipient, PortalTransferFailure::Pressure);
    }
}
impl Drop for PortalTransferCoordinator {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        let _ = self.sender.try_send(Command::Stop);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

mod tests;
