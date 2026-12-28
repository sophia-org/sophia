/// Engine-facing ingress and per-client queue registry for a routed X11
/// session.
///
/// Engine code sends client-addressed input through the bounded ingress queues,
/// then its session loop calls [`Self::route_pending`] to move it into the
/// registered worker's private queue. Latency-sensitive control can instead use
/// [`Self::control_router`] to reach the selected client's bounded queue
/// directly. The broker never broadcasts a route. Routes whose client
/// disappeared after Engine selection are retired with a negative
/// acknowledgement. A client that saturates its private input queue is
/// quarantined without terminating the shared frontend; corruption of shared
/// registry state remains service-fatal.
#[cfg(unix)]
pub struct XServerFrontendRouteBroker {
    service_wake: sophia_wake::WakeSlot,
    raw_service_ingress: Arc<AtomicBool>,
    registry: XServerFrontendRouteRegistry,
    input_sender: SyncSender<XAuthorityClientInputEvent>,
    input_receiver: Receiver<XAuthorityClientInputEvent>,
    routed_input_sender: sophia_wake::SignalSender<XAuthorityEpochRoutedInput>,
    routed_input_receiver: Receiver<XAuthorityEpochRoutedInput>,
    input_control_epoch: Arc<AtomicU64>,
    routed_input_capacity: usize,
    /// The epoch whose revocations this broker has finished applying. Shared
    /// with routed-input senders so a security transition can wait for its
    /// clearing rather than assume it from the request.
    applied_input_control_epoch: Arc<AtomicU64>,
    /// Whether synthetic input may reach clients at all. Session closes it
    /// while the seat is locked; shared with every routed-input sender.
    synthetic_admitted: Arc<AtomicBool>,
    /// What synthetic input holds down, and the releases that are still to go.
    synthetic_down: Vec<SyntheticDown>,
    synthetic_owed: Vec<SyntheticDown>,
    left_releases: LeftReleases,
    /// Unset in ordinary mode, leaving every path below exactly as it was.
    control_gate: Arc<std::sync::OnceLock<crate::ControlEpochGate>>,
    /// Distinguishes this broker's receipts from another's.
    registry_identity: Arc<()>,
    /// Whether a raw ingress handle has ever been handed out.
    ///
    /// Raw ingress carries no stamp, and a handle already given away cannot be
    /// recalled. Some raw events do carry a real delivery id and are answered
    /// through it; what cannot be done is turning a `send` that already
    /// returned success into an error afterwards. So this records that a
    /// handle escaped, and activation refuses rather than pretending the
    /// handle can be reasoned with.
    ///
    /// This stands in for a queue-length check, and the invariant it rests on
    /// is worth stating because a future change could quietly break it: the
    /// sender is created here, stored here, and leaves only through the getter
    /// that sets this flag first. No handle ever taken therefore means no
    /// external enqueue ever happened. **An internal producer added later that
    /// enqueues without going through that getter would invalidate this, and
    /// would need the queue checked directly.**
    ///
    /// Sticky on purpose. Dropping every handle does not undo a send that
    /// already returned, so clearing this on the last drop would let an
    /// instance become private with unanswerable work behind it.
    raw_ingress_exposed: Arc<AtomicBool>,
    route_lease_release_sender: SyncSender<AuthorityRouteLeaseRelease>,
    route_lease_release_receiver: Receiver<AuthorityRouteLeaseRelease>,
    control_sender: SyncSender<AuthorityClientControlCommand>,
    control_receiver: Receiver<AuthorityClientControlCommand>,
    acknowledgement_receiver: Option<Receiver<AuthorityClientControlAck>>,
    metadata_candidate_receiver: Option<Receiver<AuthorityClientMetadataCandidate>>,
    source_payload_receiver: Option<Receiver<crate::ClipboardSourcePayload>>,
    raster_sender: sophia_wake::SignalSender<sophia_protocol::SurfaceRasterRequirements>,
    raster_receiver: Receiver<sophia_protocol::SurfaceRasterRequirements>,
}

include!("broker_input_sender.rs");

/// Cloneable protocol-feedback handle for Engine/backend presentation code.
///
/// This handle can outlive the broker value moved into the X11 service loop,
/// but it exposes only frontend protocol completion. It cannot route input,
/// mutate scene state, submit scanout, or access native renderer resources.
#[cfg(unix)]
#[derive(Clone)]
pub struct XServerFrontendProtocolRouter {
    registry: XServerFrontendRouteRegistry,
}

/// Cloneable control handle for Engine-owned focus and configure commands.
///
/// This handle routes directly to the selected client's bounded queue so
/// latency-sensitive control does not wait behind frontend input processing.
#[cfg(unix)]
#[derive(Clone)]
pub struct XServerFrontendControlRouter {
    registry: XServerFrontendRouteRegistry,
}

/// Protocol-neutral route for Engine-owned native-density raster demand.
/// The payload contains only `SurfaceId`, generation, logical extent, and
/// bounded density classes; X11 resource and physical-head identity stay in
/// the frontend.
#[cfg(unix)]
#[derive(Clone)]
pub struct XServerFrontendRasterRouter {
    sender: sophia_wake::SignalSender<sophia_protocol::SurfaceRasterRequirements>,
}

#[cfg(unix)]
impl XServerFrontendRasterRouter {
    pub fn try_route(
        &self,
        requirements: sophia_protocol::SurfaceRasterRequirements,
    ) -> Result<(), TrySendError<sophia_protocol::SurfaceRasterRequirements>> {
        self.sender.try_send(requirements)
    }
}

/// Independent bounds for routes whose payloads have different expansion
/// factors and service rates at the X11 socket boundary.
#[cfg(unix)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct XServerFrontendRouteCapacities {
    pub input: NonZeroUsize,
    pub control: NonZeroUsize,
    pub protocol: NonZeroUsize,
    pub presentations: NonZeroUsize,
}

#[cfg(unix)]
impl XServerFrontendRouteCapacities {
    pub const fn uniform(capacity: NonZeroUsize) -> Self {
        Self {
            input: capacity,
            control: capacity,
            protocol: capacity,
            presentations: capacity,
        }
    }

    pub const fn new(
        input: NonZeroUsize,
        control: NonZeroUsize,
        protocol: NonZeroUsize,
        presentations: NonZeroUsize,
    ) -> Self {
        Self {
            input,
            control,
            protocol,
            presentations,
        }
    }
}

#[cfg(unix)]
impl XServerFrontendControlRouter {
    pub fn route_control(
        &self,
        route: AuthorityClientControlCommand,
    ) -> Result<(), XServerFrontendRouteError> {
        match self.registry.route_control(route) {
            Ok(()) => Ok(()),
            Err(
                XServerFrontendRouteError::UnknownClient { .. }
                | XServerFrontendRouteError::ClientQueueDisconnected { .. },
            ) => self.registry.acknowledge_stale_control(route),
            Err(error) => Err(error),
        }
    }
}

#[cfg(unix)]
impl XServerFrontendProtocolRouter {
    /// The backend still owns completion/Idle readiness. This only translates
    /// its retained sample through the request's frozen window binding; it
    /// neither queries a clock nor releases any physical buffer ownership.
    /// A foreign sample uses the latest retained bound observation no newer
    /// than the event, or the execution observation; it never waits for a tick.
    /// Callers deliver retirements in event order, not client serial order.
    pub fn route_clocked_present_complete(
        &self,
        transaction: TransactionId,
        sample: crate::AuthorityPresentClockSample,
        mode: AuthorityPresentCompletionMode,
        comparison: Option<crate::AuthorityLayoutComparison>,
    ) -> Result<crate::AuthorityPresentCompleteRouteOutcome, XServerFrontendRouteError> {
        self.registry.route_bound_present_complete(transaction, sample, mode, comparison)
    }

    /// Already-authorized native retirement, with real samples from all
    /// member heads and output cohorts. Select by the request's full frozen
    /// source; absent evidence uses its no-wait fallback. Legacy requests keep
    /// their existing clock. Empty evidence never manufactures a native MSC.
    /// Returns the routed window UST/MSC for diagnostics and cadence accounting.
    pub fn route_present_complete_with_evidence(
        &self,
        transaction: TransactionId,
        retirement: (u64, u64),
        samples: impl Iterator<Item = crate::AuthorityPresentRetirementClock> + Clone,
        mode: AuthorityPresentCompletionMode,
        comparison: Option<crate::AuthorityLayoutComparison>,
    ) -> Result<(crate::AuthorityPresentCompleteRouteOutcome, Option<(u64, u64)>), XServerFrontendRouteError> {
        self.registry.retain_retirement_clock(transaction, samples.clone())?;
        self.registry.route_retired_present_complete(transaction,
            (retirement.0, Some(retirement.1)), samples, mode, comparison)
    }

    pub fn route_present_complete_with_layout(
        &self,
        transaction: TransactionId,
        ust: u64,
        msc: u64,
        mode: AuthorityPresentCompletionMode,
        comparison: Option<crate::AuthorityLayoutComparison>,
    ) -> Result<crate::AuthorityPresentCompleteRouteOutcome, XServerFrontendRouteError> {
        self.registry
            .route_present_complete_with_layout(transaction, ust, msc, mode, comparison)
    }

    pub fn route_present_complete(
        &self,
        transaction: TransactionId,
        ust: u64,
        msc: u64,
        mode: AuthorityPresentCompletionMode,
    ) -> Result<bool, XServerFrontendRouteError> {
        self.registry
            .route_present_complete(transaction, ust, msc, mode)
    }

    pub fn route_present_idle(
        &self,
        transaction: TransactionId,
    ) -> Result<bool, XServerFrontendRouteError> {
        self.registry.route_present_idle(transaction)
    }
}

#[cfg(unix)]
impl XServerFrontendRouteBroker {
    pub fn with_explicit_pointer_grab_client(
        mut self,
        client: crate::XAuthorityExplicitPointerGrabClient,
    ) -> Self {
        if let Some(wake) = self.registry.owner_wake.notifier() {
            client.set_owner_wake(wake);
        }
        self.registry.explicit_pointer_grabs = Some(client);
        self
    }

    pub fn new(queue_capacity: NonZeroUsize) -> Self {
        let capacity = queue_capacity.get();
        let (acknowledgement_sender, acknowledgement_receiver) = sync_channel(capacity);
        Self::with_transports(
            XServerFrontendRouteCapacities::uniform(queue_capacity),
            acknowledgement_sender,
            Some(acknowledgement_receiver),
            None,
            None,
        )
    }

    /// Creates a broker whose control acknowledgements return to the supplied
    /// Engine-owned bounded queue.
    pub fn with_control_ack_sender(
        queue_capacity: NonZeroUsize,
        acknowledgement_sender: SyncSender<AuthorityClientControlAck>,
    ) -> Self {
        Self::with_transports(
            XServerFrontendRouteCapacities::uniform(queue_capacity),
            acknowledgement_sender,
            None,
            None,
            None,
        )
    }

    /// Creates a broker whose focus/configure and input-flush acknowledgements
    /// return through Engine-owned queues.
    pub fn with_control_and_input_delivery_senders(
        queue_capacity: NonZeroUsize,
        acknowledgement_sender: SyncSender<AuthorityClientControlAck>,
        input_delivery_sender: Sender<AuthorityClientInputDelivery>,
    ) -> Self {
        Self::with_transports(
            XServerFrontendRouteCapacities::uniform(queue_capacity),
            acknowledgement_sender,
            None,
            Some(input_delivery_sender),
            None,
        )
    }

    pub fn with_control_and_input_delivery_senders_and_xkb_config(
        queue_capacity: NonZeroUsize,
        acknowledgement_sender: SyncSender<AuthorityClientControlAck>,
        input_delivery_sender: Sender<AuthorityClientInputDelivery>,
        xkb_config: crate::XkbRmlvoConfig,
    ) -> Result<Self, crate::XkbKeyboardError> {
        crate::XkbKeyboardState::new(&xkb_config)?;
        let mut broker = Self::with_transports(
            XServerFrontendRouteCapacities::uniform(queue_capacity),
            acknowledgement_sender,
            None,
            Some(input_delivery_sender),
            None,
        );
        broker.registry.xkb_config = xkb_config.clone();
        broker.registry.xkb_worker = XkbKeyboardWorker::spawn(xkb_config);
        Ok(broker)
    }

    pub fn with_route_capacities_and_xkb_config(
        capacities: XServerFrontendRouteCapacities,
        acknowledgement_sender: SyncSender<AuthorityClientControlAck>,
        input_delivery_sender: Sender<AuthorityClientInputDelivery>,
        xkb_config: crate::XkbRmlvoConfig,
    ) -> Result<Self, crate::XkbKeyboardError> {
        crate::XkbKeyboardState::new(&xkb_config)?;
        let mut broker = Self::with_transports(
            capacities,
            acknowledgement_sender,
            None,
            Some(input_delivery_sender),
            None,
        );
        broker.registry.xkb_config = xkb_config.clone();
        broker.registry.xkb_worker = XkbKeyboardWorker::spawn(xkb_config);
        Ok(broker)
    }

    pub fn with_route_capacities_xkb_and_lease_updates(
        capacities: XServerFrontendRouteCapacities,
        acknowledgement_sender: SyncSender<AuthorityClientControlAck>,
        input_delivery_sender: Sender<AuthorityClientInputDelivery>,
        route_lease_update_sender: SyncSender<AuthorityRouteLeaseUpdate>,
        xkb_config: crate::XkbRmlvoConfig,
    ) -> Result<Self, crate::XkbKeyboardError> {
        crate::XkbKeyboardState::new(&xkb_config)?;
        let mut broker = Self::with_transports(
            capacities,
            acknowledgement_sender,
            None,
            Some(input_delivery_sender),
            Some(route_lease_update_sender),
        );
        broker.registry.xkb_config = xkb_config.clone();
        broker.registry.xkb_worker = XkbKeyboardWorker::spawn(xkb_config);
        Ok(broker)
    }

    fn with_transports(
        capacities: XServerFrontendRouteCapacities,
        acknowledgement_sender: SyncSender<AuthorityClientControlAck>,
        acknowledgement_receiver: Option<Receiver<AuthorityClientControlAck>>,
        input_delivery_sender: Option<Sender<AuthorityClientInputDelivery>>,
        route_lease_update_sender: Option<SyncSender<AuthorityRouteLeaseUpdate>>,
    ) -> Self {
        let (input_sender, input_receiver) = sync_channel(capacities.input.get());
        let (routed_input_sender, routed_input_receiver) = sync_channel(capacities.input.get());
        let input_control_epoch = Arc::new(AtomicU64::new(1));
        let (route_lease_release_sender, route_lease_release_receiver) =
            sync_channel(capacities.control.get());
        let (control_sender, control_receiver) = sync_channel(capacities.control.get());
        let (metadata_candidate_sender, metadata_candidate_receiver) =
            sync_channel(capacities.control.get());
        let (source_payload_sender, source_payload_receiver) = sync_channel(capacities.input.get());
        let (raster_sender, raster_receiver) = sync_channel(capacities.control.get());
        let input_authority = Arc::new(Mutex::new(crate::XInputAuthorityState::default()));
        let service_wake = sophia_wake::WakeSlot::default();
        let pointer_cursor = Arc::new(Mutex::new(XPointerCursorDemand::default()));
        {
            // A grab installed or ended on any thread, a client writer's
            // included, is a reason to answer the pointer cursor again.
            let (demand, wake) = (pointer_cursor.clone(), service_wake.clone());
            input_authority.lock().expect("a new lock").set_pointer_grab_signal(
                crate::XPointerGrabSignal(Arc::new(move || mark_pointer_cursor(&demand, &wake))),
            );
        }
        let owner_wake = sophia_wake::WakeSlot::default();
        let broker = Self {
            service_wake: service_wake.clone(),
            raw_service_ingress: Arc::new(AtomicBool::new(false)),
            control_gate: Arc::new(std::sync::OnceLock::new()),
            registry_identity: Arc::new(()),
            raw_ingress_exposed: Arc::new(AtomicBool::new(false)),
            registry: XServerFrontendRouteRegistry {
                present_clock_owner: None,
                owner_wake: owner_wake.clone(),
                service_wake: service_wake.clone(),
                placed_draw_pending: Arc::default(),
                pointer_cursor,
                // Ingress + frozen + every possible client's private queue and
                // active writer. Terminal receipts retain their credit until
                // observed, so a slow owner cannot grow an unbounded ledger.
                input_recovery: InputRecovery::new(
                    capacities.input.get().saturating_mul(2).saturating_add(
                        usize::from(X11_MAX_CLIENT_RESOURCE_RANGES)
                            .saturating_mul(capacities.input.get().saturating_add(1)),
                    ),
                    input_delivery_sender.clone(),
                    input_authority.clone(),
                ),
                runtime: Arc::new(std::sync::OnceLock::new()),
                present_clock_interests: Arc::new(std::sync::OnceLock::new()),
                last_pointer_route: Arc::new(Mutex::new(BTreeMap::new())),
                pointer_replay: Arc::new(std::sync::OnceLock::new()),
                replay_serial: Arc::new(AtomicU64::new(1)),
                pending_grab_crossing: Arc::new(Mutex::new(BTreeMap::new())),
                pointer_told: Arc::new(Mutex::new(BTreeMap::new())),
                seat_pointer: Arc::new(Mutex::new(BTreeMap::new())),
                private_applied: Arc::new(std::sync::OnceLock::new()),
                continuation_owner: Arc::new(std::sync::OnceLock::new()),
                custody_keeper: Arc::new(std::sync::OnceLock::new()),
                occupancy: PrivateNumberOccupancy::new(),
                clients: Arc::new(Mutex::new(BTreeMap::new())),
                surfaces: Arc::new(Mutex::new(BTreeMap::new())),
                focused_surface: Arc::new(Mutex::new(None)),
                window_parents: Arc::new(Mutex::new(BTreeMap::new())),
                core_event_subscriptions: Arc::new(Mutex::new(BTreeMap::new())),
                core_do_not_propagate: Arc::new(Mutex::new(BTreeMap::new())),
                randr_subscriptions: Arc::new(Mutex::new(BTreeMap::new())),
                xfixes_selection_subscriptions: Arc::new(Mutex::new(BTreeMap::new())),
                xfixes_cursor_subscriptions: Arc::new(Mutex::new(BTreeMap::new())),
                present_subscriptions: Arc::new(Mutex::new(BTreeMap::new())),
                pending_presentations: Arc::new(XPendingPresentRegistry::default()),
                present_clock: Arc::new(Mutex::new(None)),
                pending_msc_notifies: Arc::new(Mutex::new(Vec::new())),
                pointer_state: Arc::new(Mutex::new(BTreeMap::new())),
                input_authority,
                frozen_input: Arc::new(Mutex::new(VecDeque::new())),
                xkb_config: crate::XkbRmlvoConfig::default(),
                xkb_worker: XkbKeyboardWorker::spawn(crate::XkbRmlvoConfig::default()),
                control_completion: Arc::new(std::sync::OnceLock::new()),
                acknowledgement_sender: sophia_wake::SignalSender::new(
                    acknowledgement_sender,
                    owner_wake.clone(),
                ),
                input_delivery_sender,
                metadata_candidate_sender: sophia_wake::SignalSender::new(
                    metadata_candidate_sender,
                    owner_wake.clone(),
                ),
                #[cfg(all(test, unix))]
                before_metadata_send: Arc::new(Mutex::new(None)),
                #[cfg(all(test, unix))]
                before_control_source: Arc::new(Mutex::new(None)),
                route_lease_updates: RouteLeaseOutbox::new(
                    route_lease_update_sender
                        .map(|sender| sophia_wake::SignalSender::new(sender, owner_wake.clone())),
                    capacities.control.get(),
                ),
                explicit_pointer_grabs: None,
                input_control_epoch: input_control_epoch.clone(),
                per_client_input_capacity: capacities.input,
                per_client_control_capacity: capacities.control,
                per_client_protocol_capacity: capacities.protocol,
                per_client_presentation_capacity: capacities.presentations,
                source_payload_sender,
                control_backlog: Arc::new(Mutex::new(BTreeMap::new())),
            },
            input_sender,
            input_receiver,
            routed_input_sender: sophia_wake::SignalSender::new(
                routed_input_sender,
                service_wake.clone(),
            ),
            routed_input_receiver,
            input_control_epoch,
            routed_input_capacity: capacities.input.get(),
            applied_input_control_epoch: Arc::new(AtomicU64::new(1)),
            synthetic_admitted: Arc::new(AtomicBool::new(true)),
            synthetic_down: Vec::new(),
            synthetic_owed: Vec::new(),
            left_releases: LeftReleases::default(),
            route_lease_release_sender,
            route_lease_release_receiver,
            control_sender,
            control_receiver,
            acknowledgement_receiver,
            metadata_candidate_receiver: Some(metadata_candidate_receiver),
            source_payload_receiver: Some(source_payload_receiver),
            raster_sender: sophia_wake::SignalSender::new(raster_sender, service_wake),
            raster_receiver,
        };
        // The replay of the pointer's position after a hierarchy change
        // enters through the broker's own ingress (t211).
        let _ = broker
            .registry
            .pointer_replay
            .set(broker.routed_input_sender());
        broker
    }

    /// A raw, unstamped ingress handle.
    ///
    /// Refused under a coordinator. Being absent from what a private
    /// constructor returns is not enough on its own: this is a public method
    /// on a public type, so it stays callable by anyone holding the broker and
    /// has to say no itself.
    pub fn input_sender(
        &self,
    ) -> Result<SyncSender<XAuthorityClientInputEvent>, ActivationRefused> {
        if self.control_gate.get().is_some() {
            return Err(ActivationRefused::RawIngressRefusedUnderGate);
        }
        self.raw_ingress_exposed.store(true, Ordering::Release);
        self.raw_service_ingress.store(true, Ordering::Release);
        Ok(self.input_sender.clone())
    }

    pub fn routed_input_sender(&self) -> XAuthorityRoutedInputSender {
        XAuthorityRoutedInputSender {
            control_gate: Arc::clone(&self.control_gate),
            sender: self.routed_input_sender.clone(),
            control_epoch: self.input_control_epoch.clone(),
            applied_control_epoch: self.applied_input_control_epoch.clone(),
            synthetic_admitted: self.synthetic_admitted.clone(),
            left_releases: self.left_releases.clone(),
            capacity: self.routed_input_capacity,
            recovery: self.registry.input_recovery.clone(),
        }
    }

    pub fn route_lease_release_sender(&self) -> SyncSender<AuthorityRouteLeaseRelease> {
        self.raw_service_ingress.store(true, Ordering::Release);
        self.route_lease_release_sender.clone()
    }

    pub fn control_sender(&self) -> SyncSender<AuthorityClientControlCommand> {
        self.raw_service_ingress.store(true, Ordering::Release);
        self.control_sender.clone()
    }

    pub fn control_router(&self) -> XServerFrontendControlRouter {
        XServerFrontendControlRouter {
            registry: self.registry.clone(),
        }
    }

    pub fn take_metadata_candidate_receiver(
        &mut self,
    ) -> Option<Receiver<AuthorityClientMetadataCandidate>> {
        self.metadata_candidate_receiver.take()
    }

    pub fn present_clock_router(&self) -> XServerFrontendPresentClockRouter {
        XServerFrontendPresentClockRouter { registry: self.registry.clone() }
    }

    pub fn raster_router(&self) -> XServerFrontendRasterRouter {
        XServerFrontendRasterRouter {
            sender: self.raster_sender.clone(),
        }
    }

    pub(crate) fn try_recv_raster_requirements(
        &self,
    ) -> Result<sophia_protocol::SurfaceRasterRequirements, std::sync::mpsc::TryRecvError> {
        self.raster_receiver.try_recv()
    }

    pub fn recv_control_ack_timeout(
        &self,
        timeout: Duration,
    ) -> Result<AuthorityClientControlAck, RecvTimeoutError> {
        self.acknowledgement_receiver
            .as_ref()
            .ok_or(RecvTimeoutError::Disconnected)?
            .recv_timeout(timeout)
    }

    pub fn recv_clipboard_source_payload_timeout(
        &self,
        timeout: Duration,
    ) -> Result<crate::ClipboardSourcePayload, RecvTimeoutError> {
        self.source_payload_receiver.as_ref().ok_or(RecvTimeoutError::Disconnected)?.recv_timeout(timeout)
    }

    pub(crate) fn take_clipboard_payload_receiver(&mut self) -> Option<Receiver<crate::ClipboardSourcePayload>> {
        self.source_payload_receiver.take()
    }

    /// Put this broker under a coordinator.
    ///
    /// Absent one, every path here is what it was: the counter is the whole
    /// answer and publication plays no part. Present, stamping and admission
    /// both defer to it, and a transition in flight refuses new work at
    /// enqueue rather than queueing it against a revision being replaced.
    pub fn try_install_control_gate(
        &mut self,
        gate: crate::ControlEpochGate,
    ) -> Result<(), ActivationRefused> {
        // Set once, into a cell every sender already holds. Senders taken
        // before this call observe it too, so there is no ungated escape, and
        // it cannot later be swapped for a different coordinator.
        //
        // Taking &mut self rather than self is the point. A consuming form
        // that refused would have to drop the broker to report it, leaving an
        // instance that was supposed to stay ordinary destroyed instead, with
        // its handles and queued work stranded. Refusing must cost the caller
        // nothing it already had.
        //
        // A second gate is rejected rather than ignored: OnceLock::set fails
        // silently, so discarding its result would tell a caller its
        // coordinator was installed while a different one stayed in charge.
        // Checked before anything observable changes. An instance that cannot
        // become private safely stays exactly as it was.
        if self.raw_ingress_exposed.load(Ordering::Acquire) {
            return Err(ActivationRefused::RawIngressAlreadyExposed);
        }
        match self.control_gate.get() {
            Some(installed)
                if installed.coordinator_incarnation() == gate.coordinator_incarnation() =>
            {
                Ok(())
            }
            Some(_) => Err(ActivationRefused::DifferentGateInstalled),
            None => self
                .control_gate
                .set(gate)
                .map_err(|_| ActivationRefused::DifferentGateInstalled),
        }
    }

    /// Whether a coordinator owns this broker's epoch transitions.
    fn is_gated(&self) -> bool {
        self.control_gate.get().is_some()
    }

    /// Record one admitted synthetic request in the ledger.
    ///
    /// A ledger helper, not the production path. No routing happens here, no
    /// client is written to, and no XKB state moves; `route_pending` does not
    /// call this, so the check-then-act window in ordinary admission remains
    /// open. What it establishes is the shape that closes it: resolving where
    /// a press belongs and recording it occur inside one hold on the common
    /// authority, rather than as two steps a transition could land between.
    ///
    /// Nothing here waits, and nothing here writes to a socket. The X guard is
    /// taken beneath common, used, and dropped before this returns.
    ///
    /// The recipient is resolved now rather than at admission. A grab can be
    /// taken or released between a request being accepted and becoming
    /// runnable, so a recipient chosen earlier would name a client the press
    /// never reached. What the ledger records is what later releases answer
    /// to, which is not always what resolution proposed.
    pub fn execute_synthetic_input(
        &self,
        authority: &mut sophia_input_authority::AuthorityInstance,
        issuer: &sophia_input_authority::IssuerHandle,
        request: crate::SyntheticRequest,
        focused: Option<u64>,
    ) -> Result<crate::SyntheticOutcome, sophia_input_authority::RegistrationError> {
        // Which authority this broker serves, read from the gate WITHOUT
        // taking the coordinator. Holding a &mut AuthorityInstance means the
        // caller already holds common, and opening a transition takes the
        // coordinator and then common, so reaching back for the coordinator
        // from here is that rank inverted. Being earlier than execute_reserved
        // is not the same as being earlier than the caller's own guard.
        //
        // Without this check another authority's grant executes through this
        // broker and creates a hold here that belongs to neither.
        let identity = authority.authority_identity(issuer)?;
        let gate = self
            .control_gate
            .get()
            .ok_or(sophia_input_authority::RegistrationError::RoutingUnavailable)?;
        if gate.authority() != identity {
            return Err(sophia_input_authority::RegistrationError::RoutingUnavailable);
        }

        let mut recorded = None;
        let mut released = None;
        let completion =
            authority.execute_reserved(issuer, request.token, request.connection, |permit| {
                // Beneath common, and on its own: this reads grab ownership
                // and nothing that would need the other two.
                match request.action {
                    crate::SyntheticAction::Press => {
                        // A session lock closes synthetic admission; a press
                        // is refused before any effect. Releases still run,
                        // since they only end holds.
                        if !self.synthetic_admitted.load(Ordering::Acquire) {
                            return Err(
                                sophia_input_authority::RegistrationError::RoutingUnavailable,
                            );
                        }
                        // The guard is held across BOTH the resolution and the
                        // application. Scoping it to the resolution alone left
                        // a window in which a writer could change the grab
                        // that chose this recipient before the press recorded
                        // it, which is the same check-then-act defect one
                        // level down.
                        let input_authority =
                            self.registry.input_authority.lock().map_err(|_| {
                                sophia_input_authority::RegistrationError::RoutingUnavailable
                            })?;
                        let Some(target) = crate::resolve_recipient(
                            &input_authority,
                            request.namespace,
                            focused,
                            request.connection_generation,
                            request.input,
                        ) else {
                            // Nobody is entitled to this input. Refusing
                            // before any effect keeps it distinct from a
                            // delivery that failed.
                            return Err(
                                sophia_input_authority::RegistrationError::RoutingUnavailable,
                            );
                        };
                        let applied = permit.press(request.input, target.recipient)?;
                        // Recorded only once the press succeeded, and only for
                        // a press that actually began a hold. A duplicate or a
                        // join is a ledger transition, not a delivery, and
                        // reporting one as the other would credit this request
                        // with an effect it did not have.
                        recorded = Some(crate::SyntheticRecord {
                            // From the ledger, not from resolution. A press
                            // that joined an existing hold answers to where
                            // that hold went, however the route has moved
                            // since.
                            incarnation: applied.incarnation(),
                            first_press: applied.first_press(),
                            proposed: target,
                        });
                        drop(input_authority);
                    }
                    crate::SyntheticAction::Release => {
                        // No resolution at all. A release answers to the
                        // recipient the press reached, which the ledger holds;
                        // asking the route again would refuse whenever the
                        // grab that chose it has since gone, which is exactly
                        // when a release matters most.
                        released = Some(permit.release(request.input)?);
                    }
                }
                Ok(())
            })?;
        Ok(crate::SyntheticOutcome {
            completion,
            record: recorded,
            release: released,
        })
    }

    /// Routes every value currently available at the bounded ingress.
    pub fn route_pending(&mut self) -> Result<usize, XServerFrontendRouteError> {
        self.registry.route_lease_updates.flush()?;
        // Under a coordinator this application belongs to the ranked apply,
        // not here: running both would clear the same populations from two
        // places, through three sequentially taken locks that no transition
        // owns.
        //
        // Today this guard cannot be observed to matter, because the counter
        // it reads has exactly one writer -- the compare-and-swap below, which
        // a gate already refuses -- so under a gate the counter never moves.
        // It is kept against a second writer appearing, which would otherwise
        // reach this application silently.
        if !self.is_gated() {
            let input_control_epoch = self.input_control_epoch.load(Ordering::Acquire);
            if input_control_epoch != self.applied_input_control_epoch.load(Ordering::Acquire) {
                self.end_synthetic_epoch(input_control_epoch)?;
                // Published only after the grabs, frozen input and server
                // grab of the old epoch are cleared.
                self.applied_input_control_epoch
                    .store(input_control_epoch, Ordering::Release);
            }
        }
        let mut routed = 0usize;
        self.send_owed_releases(self.input_control_epoch.load(Ordering::Acquire))?;
        loop {
            let mut progressed = false;
            match self.route_lease_release_receiver.try_recv() {
                Ok(release) => {
                    self.registry.release_route_lease(release)?;
                    routed = routed.saturating_add(1);
                    progressed = true;
                }
                Err(TryRecvError::Empty | TryRecvError::Disconnected) => {}
            }
            match self.routed_input_receiver.try_recv() {
                Ok(route) if route.completion.as_ref().is_some_and(PrivateBarrierTicket::withdrawn) => {
                    report_completion(
                        route.completion,
                        sophia_input_authority::RequestCompletion::Refused(
                            sophia_input_authority::RegistrationError::StaleGeneration,
                        ),
                    );
                    progressed = true;
                }
                Ok(mut route) => {
                    // Taken before the route is moved into the registry. Answered
                    // below after the effect, for every way the call can end, so
                    // the submitter that armed it is never left waiting on work
                    // that was refused or swallowed.
                    let completion = route.completion.take();
                    let admitted = match self.control_gate.get() {
                        Some(gate) => gate
                            .admits(crate::ControlStamp {
                                control_epoch: route.control_epoch,
                                publication: route.publication,
                            })
                            .is_ok(),
                        None => {
                            route.control_epoch == self.input_control_epoch.load(Ordering::Acquire)
                        }
                    };
                    // Check after the epoch. Only a bound window ticket can
                    // go back to the locked owner for a fenced commit.
                    let ordinary = self.synthetic_admitted.load(Ordering::Acquire);
                    if let Some(window) = route.window {
                        let admitted = admitted
                            && route.route.origin == AuthorityRoutedInputOrigin::Synthetic
                            && window.access.admits(ordinary, route.control_epoch);
                        // The ordinary X resolver may redirect, freeze or fan out.
                        // Only the window owner may deliver this exact request.
                        if window.sender.try_send(admitted.then_some(route.route)).is_ok() {
                            self.registry.owner_wake.notify();
                            routed = routed.saturating_add(1);
                        }
                    } else {
                        let admitted = admitted
                            && (route.route.origin != AuthorityRoutedInputOrigin::Synthetic || ordinary);
                        let synthetic = (admitted
                            && route.route.origin == AuthorityRoutedInputOrigin::Synthetic)
                            .then(|| (route.route.clone(), route.on_root));
                        match self.registry.route_input_or_root(
                            route.route,
                            route.on_root,
                            crate::ControlStamp {
                                control_epoch: route.control_epoch,
                                publication: route.publication,
                            },
                            admitted,
                        ) {
                            Ok(()) => {
                                if let Some((sent, on_root)) = &synthetic {
                                    self.follow_synthetic(sent, *on_root);
                                }
                                routed = routed.saturating_add(1);
                                report_completion(
                                    completion,
                                    sophia_input_authority::RequestCompletion::Processed,
                                );
                            }
                            Err(XServerFrontendRouteError::SyntheticChordRefused) => {
                                report_completion(
                                    completion,
                                    sophia_input_authority::RequestCompletion::Refused(
                                        sophia_input_authority::RegistrationError::ConsumerRefused,
                                    ),
                                );
                            }
                            Err(
                                XServerFrontendRouteError::UnknownSurface { .. }
                                | XServerFrontendRouteError::ClientQueueDisconnected { .. }
                                | XServerFrontendRouteError::UnknownClient { .. }
                                | XServerFrontendRouteError::ClientQueueFull { .. },
                            ) => {
                                // A release that found no room behind a grab is owed.
                                if let Some((sent, _)) = &synthetic
                                    && release_of(sent).as_ref() == Some(sent)
                                {
                                    self.owe_synthetic(sent);
                                }
                                report_completion(
                                    completion,
                                    sophia_input_authority::RequestCompletion::Cancelled,
                                );
                            }
                            Err(error) => {
                                report_completion(
                                    completion,
                                    sophia_input_authority::RequestCompletion::Cancelled,
                                );
                                return Err(error);
                            }
                        }
                    }
                    progressed = true;
                }
                Err(TryRecvError::Empty | TryRecvError::Disconnected) => {}
            }
            match self.input_receiver.try_recv() {
                Ok(route) => {
                    self.registry.observe_direct_query_input(&route)?;
                    if let Err(error) = self.registry.route_input(route) {
                        self.registry.send_input_delivery(
                            route.client,
                            route.delivery,
                            AuthorityInputDeliveryOutcome::RouteRejected,
                        )?;
                        match error {
                            XServerFrontendRouteError::UnknownClient { .. }
                            | XServerFrontendRouteError::ClientQueueDisconnected { .. }
                            | XServerFrontendRouteError::ClientQueueFull { .. } => {}
                            error => return Err(error),
                        }
                    } else {
                        routed = routed.saturating_add(1);
                    }
                    progressed = true;
                }
                Err(TryRecvError::Empty | TryRecvError::Disconnected) => {}
            }
            match self.control_receiver.try_recv() {
                Ok(route) => {
                    match self.registry.route_control(route) {
                        Ok(()) => {}
                        Err(
                            XServerFrontendRouteError::UnknownClient { .. }
                            | XServerFrontendRouteError::ClientQueueDisconnected { .. },
                        ) => {
                            self.registry.acknowledge_stale_control(route)?;
                        }
                        Err(error) => return Err(error),
                    }
                    routed = routed.saturating_add(1);
                    progressed = true;
                }
                Err(TryRecvError::Empty | TryRecvError::Disconnected) => {}
            }
            let thawed = match self.registry.drain_thawed_input(
                self.input_control_epoch.load(Ordering::Acquire),
                self.control_gate.get(),
            ) {
                Ok(thawed) => thawed,
                Err(
                    XServerFrontendRouteError::UnknownSurface { .. }
                    | XServerFrontendRouteError::ClientQueueDisconnected { .. }
                    | XServerFrontendRouteError::UnknownClient { .. }
                    | XServerFrontendRouteError::ClientQueueFull { .. },
                ) => {
                    progressed = true;
                    0
                }
                Err(error) => return Err(error),
            };
            if thawed != 0 {
                routed = routed.saturating_add(thawed);
                progressed = true;
            }
            if !progressed {
                self.take_left_releases();
                self.send_owed_releases(self.input_control_epoch.load(Ordering::Acquire))?;
                return Ok(routed);
            }
        }
    }

    pub fn registered_client_count(&self) -> usize {
        self.registry.registered_client_count()
    }

    pub fn protocol_router(&self) -> XServerFrontendProtocolRouter {
        XServerFrontendProtocolRouter {
            registry: self.registry.clone(),
        }
    }

    pub fn route_present_complete(
        &self,
        transaction: TransactionId,
        ust: u64,
        msc: u64,
        mode: AuthorityPresentCompletionMode,
    ) -> Result<bool, XServerFrontendRouteError> {
        self.registry
            .route_present_complete(transaction, ust, msc, mode)
    }

    pub fn route_present_idle(
        &self,
        transaction: TransactionId,
    ) -> Result<bool, XServerFrontendRouteError> {
        self.registry.route_present_idle(transaction)
    }
}

include!("broker_wake.rs");
