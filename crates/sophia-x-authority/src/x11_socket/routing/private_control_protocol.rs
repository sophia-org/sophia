/// The same per-connection protocol queue carries both ordinary events and
/// original control dependencies. No secondary queue can reorder them.
#[cfg(unix)]
struct X11ProtocolEvent {
    event: XClientEvent,
    control: Option<PrivateControlProtocolOutput>,
    slot: Option<ProtocolSlot>,
}

#[cfg(unix)]
impl X11ProtocolEvent {
    fn untracked(event: XClientEvent) -> Self {
        Self {
            event,
            control: None,
            slot: None,
        }
    }
}

#[cfg(unix)]
struct PrivateControlProtocolOutput {
    receipt: Arc<PrivateControlProtocolReceipt>,
    _dependent: ControlDependent,
}

#[cfg(unix)]
struct PrivateControlProtocolReceipt {
    recipient: Arc<std::sync::OnceLock<PrivateAppliedClientState>>,
    endpoint: Option<PrivateEndpointIdentity>,
    event: XClientEvent,
    flushed: AtomicBool,
    terminated: AtomicBool,
    wire_record: Mutex<Option<Vec<u8>>>,
}

#[cfg(unix)]
impl PrivateControlProtocolReceipt {
    fn settled(&self) -> bool {
        self.flushed.load(Ordering::Acquire) || self.terminated.load(Ordering::Acquire)
    }
}

#[cfg(unix)]
#[derive(Clone)]
struct X11ProtocolSender {
    sender: sophia_wake::channel::Sender<X11ProtocolEvent>,
    free: Arc<AtomicUsize>,
    /// Raised as an event is queued; the connection's reply ordering reads
    /// it.
    watermark: Arc<X11ProtocolWatermark>,
}

/// A held press owes its release even when ordinary writers fill the queue.
#[cfg(unix)]
struct ProtocolSlot(Arc<AtomicUsize>);

#[cfg(unix)]
impl Drop for ProtocolSlot {
    fn drop(&mut self) {
        self.0.fetch_add(1, Ordering::Release);
    }
}

#[cfg(unix)]
impl X11ProtocolSender {
    fn reserve(&self) -> Option<ProtocolSlot> {
        self.free
            .fetch_update(Ordering::Acquire, Ordering::Relaxed, |n| n.checked_sub(1))
            .ok()?;
        Some(ProtocolSlot(self.free.clone()))
    }

    fn enqueue(&self, mut value: X11ProtocolEvent) -> Result<(), TrySendError<X11ProtocolEvent>> {
        if value.slot.is_none() {
            value.slot = self.reserve();
        }
        if !value.slot.as_ref().is_some_and(|slot| Arc::ptr_eq(&self.free, &slot.0)) {
            return Err(TrySendError::Full(value));
        }
        self.sender.try_send(value)?;
        self.watermark.queued();
        Ok(())
    }

    fn try_send(&self, event: XClientEvent) -> Result<(), TrySendError<XClientEvent>> {
        self.enqueue(X11ProtocolEvent::untracked(event))
            .map_err(|error| match error {
                TrySendError::Full(event) => TrySendError::Full(event.event),
                TrySendError::Disconnected(event) => TrySendError::Disconnected(event.event),
            })
    }
}

#[cfg(unix)]
trait X11RouteSender<T> {
    fn try_route_send(self, value: T) -> Result<(), TrySendError<T>>;
}

#[cfg(unix)]
impl<T> X11RouteSender<T> for SyncSender<T> {
    fn try_route_send(self, value: T) -> Result<(), TrySendError<T>> {
        self.try_send(value)
    }
}

#[cfg(unix)]
impl<T> X11RouteSender<T> for sophia_wake::channel::Sender<T> {
    fn try_route_send(self, value: T) -> Result<(), TrySendError<T>> {
        self.try_send(value)
    }
}

#[cfg(unix)]
impl X11RouteSender<XClientEvent> for X11ProtocolSender {
    fn try_route_send(self, value: XClientEvent) -> Result<(), TrySendError<XClientEvent>> {
        self.try_send(value)
    }
}

#[cfg(unix)]
impl X11RouteSender<X11ProtocolEvent> for X11ProtocolSender {
    fn try_route_send(self, value: X11ProtocolEvent) -> Result<(), TrySendError<X11ProtocolEvent>> {
        self.enqueue(value)
    }
}

#[cfg(unix)]
enum X11ProtocolReceiver {
    Tracked {
        receiver: sophia_wake::channel::Receiver<X11ProtocolEvent>,
        registration: Arc<std::sync::OnceLock<PrivateAppliedClientState>>,
        watermark: Arc<X11ProtocolWatermark>,
    },
    #[cfg(all(test, unix))]
    Ordinary(Receiver<XClientEvent>),
}

#[cfg(all(test, unix))]
impl From<Receiver<XClientEvent>> for X11ProtocolReceiver {
    fn from(receiver: Receiver<XClientEvent>) -> Self {
        Self::Ordinary(receiver)
    }
}

#[cfg(unix)]
impl X11ProtocolReceiver {
    /// The writer has finished with one event, whatever became of it.
    fn drained(&self) {
        match self {
            Self::Tracked { watermark, .. } => watermark.drained(),
            #[cfg(all(test, unix))]
            Self::Ordinary(_) => {}
        }
    }

    fn wake(&self) -> Option<sophia_wake::Notifier> {
        match self {
            Self::Tracked { receiver, .. } => receiver.notifier(),
            #[cfg(all(test, unix))]
            Self::Ordinary(_) => None,
        }
    }

    fn receive(&self, stop: &AtomicBool) -> Result<X11ProtocolEvent, RecvTimeoutError> {
        match self {
            Self::Tracked { receiver, .. } => receiver.recv_until_stopped(stop)
                .map_err(|_| RecvTimeoutError::Disconnected)?
                .map(|mut event| {
                    event.slot = None;
                    event
                })
                .ok_or(RecvTimeoutError::Disconnected),
            #[cfg(all(test, unix))]
            Self::Ordinary(receiver) => receiver
                .recv_timeout(Duration::from_millis(10))
                .map(X11ProtocolEvent::untracked),
        }
    }

    fn validate(&self, event: &X11ProtocolEvent) -> Result<(), X11SetupSocketError> {
        if let Some(control) = &event.control {
            match self {
                Self::Tracked { registration, .. }
                    if Arc::ptr_eq(registration, &control.receipt.recipient)
                        && event.event == control.receipt.event => {}
                _ => {
                    return Err(X11SetupSocketError::new(
                        "protocol control names another original receiver",
                    ));
                }
            }
        }
        Ok(())
    }

    fn record_flushed(&self, event: &X11ProtocolEvent) -> Result<(), X11SetupSocketError> {
        self.validate(event)?;
        if let Some(control) = &event.control {
            control.receipt.flushed.store(true, Ordering::Release);
        }
        Ok(())
    }

    fn retain_wire_record(
        &self,
        event: &X11ProtocolEvent,
        record: &[u8],
    ) -> Result<(), X11SetupSocketError> {
        self.validate(event)?;
        if let Some(control) = &event.control {
            let mut retained = control
                .receipt
                .wire_record
                .lock()
                .map_err(|_| X11SetupSocketError::new("protocol wire custody unavailable"))?;
            if retained.is_some() {
                return Err(X11SetupSocketError::new(
                    "protocol control was already attempted",
                ));
            }
            *retained = Some(record.to_vec());
        }
        Ok(())
    }
}

// Ordinary component callers can observe the public event. Consuming it here
// intentionally supplies no private writer receipt.
#[cfg(all(test, unix))]
impl X11ProtocolReceiver {
    fn recv(&self) -> Result<XClientEvent, std::sync::mpsc::RecvError> {
        match self {
            Self::Tracked { receiver, .. } => receiver.recv().map(|event| event.event),
            Self::Ordinary(receiver) => receiver.recv(),
        }
    }
    fn recv_timeout(&self, timeout: Duration) -> Result<XClientEvent, RecvTimeoutError> {
        match self {
            Self::Tracked { receiver, .. } => receiver.recv_timeout(timeout).map(|event| event.event),
            Self::Ordinary(receiver) => receiver.recv_timeout(timeout),
        }
    }
    fn try_recv(&self) -> Result<XClientEvent, TryRecvError> {
        match self {
            Self::Tracked { receiver, .. } => receiver.try_recv().map(|event| event.event),
            Self::Ordinary(receiver) => receiver.try_recv(),
        }
    }
    fn try_iter(&self) -> impl Iterator<Item = XClientEvent> + '_ {
        std::iter::from_fn(|| self.try_recv().ok())
    }
}

#[cfg(unix)]
fn control_generation_pending(
    execution: Option<&Arc<Mutex<PrivateControlExecution>>>,
    pending: bool,
) -> Result<(), X11SetupSocketError> {
    if let Some(execution) = execution {
        execution
            .lock()
            .map_err(|_| X11SetupSocketError::new("control output generation unavailable"))?
            .peer_generation_begun = pending;
    }
    Ok(())
}

#[cfg(unix)]
impl XServerFrontendRouteRegistry {
    fn route_control_protocol(
        &self,
        client: AuthorityClientId,
        event: XClientEvent,
        execution: Option<&Arc<Mutex<PrivateControlExecution>>>,
    ) -> Result<(), XServerFrontendRouteError> {
        let Some(execution) = execution else {
            return self.route_protocol(client, event);
        };
        let (token, source) = {
            let held = execution
                .lock()
                .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?;
            (held.token, held.source.clone())
        };
        let completion = self
            .control_completion()
            .ok_or(XServerFrontendRouteError::RegistryPoisoned)?;
        if token.origin != completion.origin
            || !std::sync::Weak::ptr_eq(&source.completion, &Arc::downgrade(&completion.inner))
        {
            return Err(XServerFrontendRouteError::RegistryPoisoned);
        }
        let senders = match self.client_senders(client) {
            Ok(senders) => senders,
            Err(error) => {
                execution
                    .lock()
                    .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?
                    .peer_generation_begun = true;
                return Err(error);
            }
        };
        let recipient = senders.connection_state.clone();
        let endpoint = recipient
            .get()
            .and_then(|state| state.control_source.get())
            .and_then(std::sync::Weak::upgrade)
            .map(|source| source.endpoint.clone());
        let receipt = Arc::new(PrivateControlProtocolReceipt {
            recipient: recipient.clone(),
            endpoint,
            event,
            flushed: AtomicBool::new(false),
            terminated: AtomicBool::new(false),
            wire_record: Mutex::new(None),
        });
        execution
            .lock()
            .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?
            .protocol_receipts
            .push(receipt.clone());
        let dependent = completion.track_dependent(token).map_err(|refusal| {
            XServerFrontendRouteError::DependentNotTracked { client, refusal }
        })?;
        self.route_to_client(
            client,
            &recipient,
            senders.protocol,
            X11ProtocolEvent {
                event,
                slot: None,
                control: Some(PrivateControlProtocolOutput {
                    receipt,
                    _dependent: dependent,
                }),
            },
        )
    }
}

#[cfg(unix)]
fn visit_control_protocol_receipt(
    execution: &Arc<Mutex<PrivateControlExecution>>,
    origin: &XServerFrontendRouteRegistry,
    service: &PrivateServiceLease<'_>,
    collected: Option<&PrivateConnectionsCollected>,
    place: usize,
    cycle_ended: bool,
) -> Result<bool, PrivateTerminalDriveRefusal> {
    let receipt = {
        let mut operation = execution
            .lock()
            .map_err(|_| PrivateControlCleanupRefusal::Unavailable)?;
        let count = operation.protocol_receipts.len();
        if count == 0 {
            return Ok(false);
        }
        let index = operation.protocol_cursor % count;
        if cycle_ended {
            operation.protocol_cursor = (index + 1) % count;
        }
        operation.protocol_receipts[index].clone()
    };
    if receipt.settled() {
        return Ok(false);
    }
    let endpoint = receipt
        .endpoint
        .as_ref()
        .ok_or(PrivateControlCleanupRefusal::MissingSource)?;
    if !Arc::ptr_eq(&endpoint.registration, &receipt.recipient) {
        return Err(PrivateControlCleanupRefusal::ForeignSource.into());
    }
    let mut examined = place;
    let _terminated = PrivateRecipientTermination::from_place(
        service,
        origin,
        collected,
        &mut examined,
        endpoint,
    )?;
    receipt.terminated.store(true, Ordering::Release);
    Ok(true)
}
