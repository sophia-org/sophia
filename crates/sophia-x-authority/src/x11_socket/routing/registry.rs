/// The seat and device the pointer last arrived on in a namespace, and where.
#[cfg(unix)]
#[derive(Clone, Copy, Debug)]
struct XPointerRouteMemory {
    seat: SeatId,
    device: sophia_protocol::DeviceId,
    surface: SurfaceId,
    global: sophia_protocol::Point,
    local: sophia_protocol::Point,
}

#[cfg(unix)]
impl XPointerRouteMemory {
    const fn of(request: &sophia_protocol::RoutedInputRequest) -> Self {
        Self {
            seat: request.seat,
            device: request.device,
            surface: request.target_surface,
            global: request.global_position,
            local: request.local_position,
        }
    }
}

/// Tells a test that a sender has stopped, and waits to be told to go on.
#[cfg(all(test, unix))]
type MetadataSendStop = (SyncSender<()>, Receiver<()>);

#[cfg(unix)]
#[derive(Clone)]
struct XServerFrontendRouteRegistry {
    input_recovery: InputRecovery,
    runtime: Arc<std::sync::OnceLock<std::sync::Weak<XRuntimeMutex>>>,
    present_clock_interests: Arc<std::sync::OnceLock<crate::runtime::XPresentClockInterests>>,
    private_applied: Arc<std::sync::OnceLock<PrivateAppliedRegistryOwner>>,
    /// Where a connection's ordered continuation will go if it ever needs one.
    ///
    /// Set for a private instance, so registering can take a connection's place
    /// BEFORE it publishes that connection's sender. Unset elsewhere, where
    /// there is no ordered output to hand over.
    continuation_owner: Arc<std::sync::OnceLock<PrivateSettlementRef>>,
    /// Who keeps this instance's connections' evidence custodies.
    ///
    /// Set for a private instance built over a service owner, so registering
    /// can reserve a connection's external keeper BEFORE its row is
    /// published. Held weakly, like the store above and for the same reason.
    custody_keeper: Arc<std::sync::OnceLock<PrivateCustodyKeeper>>,
    /// Who holds which client number in this registry's namespace.
    ///
    /// A NUMBER IS AN INDEX, NOT AN IDENTITY. This is what keeps one
    /// connection's ending from acting by number on the connection that took
    /// the number next.
    occupancy: PrivateNumberOccupancy,
    clients: Arc<Mutex<BTreeMap<AuthorityClientId, XServerFrontendClientRouteSenders>>>,
    surfaces: Arc<Mutex<BTreeMap<SurfaceId, XServerFrontendSurfaceRoute>>>,
    focused_surface: Arc<Mutex<Option<XServerFrontendSurfaceRoute>>>,
    window_parents:
        Arc<Mutex<BTreeMap<(AuthorityClientId, XResourceId), XResourceId>>>,
    core_event_subscriptions: XCoreEventSubscriptions,
    /// A window's do-not-propagate mask. It is the window's, not a
    /// client's: whoever set it, it stops the propagation of every client in
    /// the namespace. The root is one window in each namespace.
    core_do_not_propagate: Arc<Mutex<BTreeMap<(NamespaceId, XResourceId), u32>>>,
    randr_subscriptions: Arc<Mutex<BTreeMap<AuthorityClientId, (XResourceId, u16)>>>,
    /// Selections a client watches, keyed by the window it named when it
    /// subscribed. One client may watch several selections, and the same
    /// selection through different windows, so the window is part of the key
    /// rather than a value that the next subscription overwrites.
    xfixes_selection_subscriptions: XFixesSelectionSubscriptions,
    xfixes_cursor_subscriptions: XFixesCursorSubscriptions,
    present_subscriptions:
        Arc<Mutex<BTreeMap<(AuthorityClientId, XResourceId), XPresentSubscription>>>,
    pending_presentations: Arc<XPendingPresentRegistry>,
    /// The last (ust, msc) any completion carried: the presentation clock a
    /// NotifyMSC answer reads. `None` until the first frame completes.
    present_clock: Arc<Mutex<Option<(u64, u64)>>>,
    /// MSC notifications whose target is still ahead of the clock, flushed as
    /// completions advance it.
    pending_msc_notifies: Arc<Mutex<Vec<XPendingMscNotify>>>,
    pointer_state: Arc<Mutex<BTreeMap<(NamespaceId, SeatId), crate::XCorePointerMapper>>>,
    /// The seat and device of the last pointer event routed in each
    /// namespace: what a replay of the pointer's position after a
    /// hierarchy change is sent as (t211).
    last_pointer_route: Arc<Mutex<BTreeMap<NamespaceId, XPointerRouteMemory>>>,
    /// Where such a replay goes: the broker's own ingress, so it takes the
    /// ordinary route to every writer. None in a registry without one.
    pointer_replay: Arc<std::sync::OnceLock<XAuthorityRoutedInputSender>>,
    replay_serial: Arc<std::sync::atomic::AtomicU64>,
    /// The crossing a grab's activation or end owes, attached to the next
    /// replayed motion of the namespace and told to every selecting client.
    pending_grab_crossing: Arc<Mutex<BTreeMap<NamespaceId, crate::XPointerGrabCrossing>>>,
    /// The surface and the window in it that the pointer is in, as far as the
    /// clients of the namespace were told (t487).
    pointer_told: Arc<Mutex<BTreeMap<NamespaceId, (XServerFrontendSurfaceRoute, XResourceId)>>>,
    /// The namespace in whose window each seat's own pointer is. An injected
    /// pointer is not in it.
    seat_pointer: Arc<Mutex<BTreeMap<SeatId, NamespaceId>>>,
    input_authority: Arc<Mutex<crate::XInputAuthorityState>>,
    frozen_input: Arc<Mutex<VecDeque<XDeferredRoutedInput>>>,
    xkb_config: crate::XkbRmlvoConfig,
    xkb_worker: XkbKeyboardWorker,
    /// The completion registry of the private instance that owns this
    /// registry, installed once at construction.
    ///
    /// Absent on the public path, which has no private instance to answer to.
    /// A client writer reads it here because this is what both routing sites
    /// and every client registration already reach.
    control_completion: Arc<std::sync::OnceLock<ControlCompletionRegistry>>,
    acknowledgement_sender: sophia_wake::SignalSender<AuthorityClientControlAck>,
    input_delivery_sender: Option<Sender<AuthorityClientInputDelivery>>,
    metadata_candidate_sender: sophia_wake::SignalSender<AuthorityClientMetadataCandidate>,
    /// Stops this registry's next metadata sender just before its send.
    #[cfg(all(test, unix))]
    before_metadata_send: Arc<Mutex<Option<MetadataSendStop>>>,
    /// Stops the next connection between its registration and its control source.
    #[cfg(all(test, unix))]
    before_control_source: Arc<Mutex<Option<MetadataSendStop>>>,
    route_lease_updates: RouteLeaseOutbox,
    /// Configured before serving clients, only by a caller that services the
    /// per-window admission clock. Standalone frontends keep immediate Present.
    present_clock_owner: Option<sophia_wake::Notifier>,
    owner_wake: sophia_wake::WakeSlot,
    service_wake: sophia_wake::WakeSlot,
    placed_draw_pending: Arc<AtomicBool>,
    pointer_cursor: Arc<Mutex<XPointerCursorDemand>>,
    explicit_pointer_grabs: Option<crate::XAuthorityExplicitPointerGrabClient>,
    input_control_epoch: Arc<AtomicU64>,
    per_client_input_capacity: NonZeroUsize,
    per_client_control_capacity: NonZeroUsize,
    per_client_protocol_capacity: NonZeroUsize,
    per_client_presentation_capacity: NonZeroUsize,
    source_payload_sender: SyncSender<crate::ClipboardSourcePayload>,
    /// Controls a full per-client channel would not take, kept per client in
    /// the order they were routed; the private path's, see
    /// `registry/control_backlog.rs` for its bound and its lock order.
    control_backlog: Arc<Mutex<BTreeMap<AuthorityClientId, VecDeque<XDeferredRoutedControl>>>>,
}

#[cfg(unix)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct XServerFrontendSurfaceRoute {
    client: AuthorityClientId,
    namespace: NamespaceId,
    admission: Option<ClientAdmissionContext>,
    window: XResourceId,
}

#[cfg(unix)]
#[derive(Clone, Copy, Debug)]
struct XPresentSubscription {
    namespace: NamespaceId,
    event_id: XResourceId,
    window: XResourceId,
    mask: u32,
}

/// Its namespace, window, serial and target MSC.
#[cfg(unix)]
type XPendingMscNotify = (NamespaceId, XResourceId, u32, u64);

#[cfg(unix)]
#[derive(Clone, Copy, Debug)]
struct XPendingPresent {
    // This reservation follows the request when execution changes its transaction.
    request_transaction: TransactionId,
    accepted_usec: u64,
    client: AuthorityClientId,
    admission: Option<ClientAdmissionContext>,
    namespace: NamespaceId,
    window: XResourceId,
    pixmap: XResourceId,
    serial: u32,
    idle_fence: Option<XResourceId>,
    // Advice is permitted only when opted in without forced copying.
    suboptimal: bool,
    phases: crate::XPresentFeedbackPhases,
    // Set when timed execution transfers the preparation's reservation.
    // Later source selection or a mirror sibling cannot replace this binding.
    clock: Option<XPresentCompletionState>,
    allocation_subject: Option<crate::runtime::XPresentAllocationSubject>,
}

#[cfg(unix)]
#[derive(Default)]
struct XPendingPresentRegistry {
    entries: Mutex<BTreeMap<TransactionId, XPendingPresent>>,
    // Clocked completion selection AND enqueue are serialized. Marking phases
    // under entries alone prevents duplicates but can still reorder events
    // after that lock is released. Never wait on runtime while holding this.
    completion_delivery: Mutex<XPresentTiming>,
    capacity_changed: Condvar,
    capacity_waits: std::sync::atomic::AtomicU64,
    rejected_clock_samples: std::sync::atomic::AtomicU64,
    completed: std::sync::atomic::AtomicU64,
    source_observations: std::sync::atomic::AtomicU64,
    observation_runtime_locks: std::sync::atomic::AtomicU64,
    completion_runtime_locks: std::sync::atomic::AtomicU64,
    completion_historical_samples: std::sync::atomic::AtomicU64,
}

#[cfg(unix)]
#[derive(Clone, Debug)]
struct XDeferredRoutedInput {
    client: AuthorityClientId,
    control_epoch: u64,
    /// Kept alongside the epoch so a thaw validates the stamp the work was
    /// given, rather than half of it. Zero where no coordinator is present.
    publication: u64,
    route: AuthorityRoutedInput,
    on_root: Option<NamespaceId>,
}

#[cfg(unix)]
#[derive(Debug)]
struct XAuthorityEpochRoutedInput {
    /// Return this exact route to the Session owner for a fenced window commit.
    window: Option<window_input::Reply>,
    control_epoch: u64,
    /// Zero when no coordinator is present, where publication plays no part.
    publication: u64,
    route: AuthorityRoutedInput,
    /// Set for a key or a motion on the root window of this namespace.
    on_root: Option<NamespaceId>,
    /// The request reserved for this work, when it was reserved before being
    /// published.
    ///
    /// Owned rather than named. Travelling as a value is what makes the two
    /// ends of the window the only reachable ones: the work is accepted and
    /// the reservation goes on with it, or it is refused and dropping what
    /// comes back disposes the cell. `None` on the ordinary path, which
    /// reserves nothing.
    ///
    /// Not `Clone` for the same reason -- two copies of custody would let one
    /// request be executed twice, or disposed while the other still expects to
    /// publish for it.
    reservation: Option<PrivateReservation>,
    /// Where this route's internal-processing outcome is reported, when a
    /// submitter asked to be told. Armed by the submitter, carried with the
    /// work, answered by the receiver once the registry has taken the effect
    /// -- after, never on acceptance, which is the ordering FakeInput owes its
    /// next request. `None` for every route the session's own input phase
    /// sends, which is answered to nobody.
    completion: Option<PrivateBarrierTicket>,
}


#[cfg(unix)]
#[derive(Clone)]
struct XServerFrontendClientRouteSenders {
    connection_state: Arc<std::sync::OnceLock<PrivateAppliedClientState>>,
    input: sophia_wake::channel::Sender<XAuthorityClientInputEvent>,
    /// What has been queued to `input` and what its writer has finished
    /// with, shared with the connection that owns the writer.
    input_watermark: Arc<X11InputWatermark>,
    control: sophia_wake::channel::Sender<X11RoutedControl>,
    protocol: X11ProtocolSender,
    admission: Option<ClientAdmissionContext>,
    /// The namespace the connection was registered into, known from the
    /// moment it is registered (t195). The applied connection state, which
    /// also names it, is attached later in setup; a broadcast that consulted
    /// only that state skipped a client between its setup reply and that
    /// attachment, and a MappingNotify it was owed never came.
    namespace: Option<NamespaceId>,
    /// Where ordered deliveries go, kept apart from the ordinary input queue.
    ///
    /// A separate queue because the two carry different things: an ordinary
    /// route is resolved by the writer as it writes, and an ordered delivery
    /// is resolved once and written as it stands. Sharing one queue would put
    /// them behind each other and give the writer two shapes to tell apart on
    /// a path where it must not be deciding anything.
    ///
    /// Bounded by the same per-client input capacity, as an explicit queue
    /// policy for this client. That bound is about this queue's length and
    /// says nothing about retained output or holds across turns, which are
    /// reserved before acceptance and not by anything the queue does.
    #[allow(dead_code)]
    ordered: PrivateGatedOrderedSender,
    /// Set when this client's control writer stops, however it stopped.
    ///
    /// Lives with the route senders rather than in a ledger of its own, so it
    /// is bounded by the clients that exist and goes when the registration
    /// goes. A separate ledger grew with every client an instance ever served
    /// and had to evict, and an evicted entry silently stopped protecting a
    /// client whose writer was gone.
    control_writer_gone: Arc<AtomicBool>,
}

#[cfg(unix)]
struct XServerFrontendClientRouteChannels {
    input: sophia_wake::channel::Receiver<XAuthorityClientInputEvent>,
    input_watermark: Arc<X11InputWatermark>,
    protocol_watermark: Arc<X11ProtocolWatermark>,
    control: sophia_wake::channel::Receiver<X11RoutedControl>,
    protocol: X11ProtocolReceiver,
    #[allow(dead_code)]
    ordered: XAuthorityOrderedReceiver,
}

#[cfg(unix)]
struct XServerFrontendClientRouteRegistration {
    /// This connection's way back to the evidence custody reserved for it.
    ///
    /// RESERVED BEFORE THIS ROW WAS PUBLISHED and kept by the service owner,
    /// not here: this is a capability that names one custody, and asking it
    /// twice names the same home. `None` where no service owner was installed,
    /// which is not a claim that evidence is kept somewhere else.
    ///
    /// NOT RELEASED BY THIS REGISTRATION GOING. A connection ending is not its
    /// evidence being disposed of, and an entry that vanished with the
    /// registration would make a service exit look like a settlement.
    ordered_custody: Option<PrivateRegisteredCustody>,
    /// What this connection's destruction is responsible for.
    ///
    /// SHARED WITH ITS KEEPER, and reached by everything that used to read
    /// these as fields of this handle. The responsibility outlives the handle;
    /// what still triggers it is this handle's own `Drop`, unchanged.
    cleanup: Arc<PrivateCleanupRecord>,
}

/// A registration reads as the connection it is a handle to.
///
/// ITS STATE MOVED, NOT ITS MEANING. Everything that asked this handle for its
/// home, its gate, its client or its routing tables is asking the connection,
/// and that is where those now live.
#[cfg(unix)]
impl std::ops::Deref for XServerFrontendClientRouteRegistration {
    type Target = PrivateCleanupRecord;

    fn deref(&self) -> &Self::Target {
        &self.cleanup
    }
}

#[cfg(unix)]
#[derive(Clone, Copy, Debug)]
enum XkbWorkerCommand {
    Key {
        seat: SeatId,
        keycode: u32,
        pressed: bool,
        layout: Option<u32>,
    },
    Modifiers {
        seat: SeatId,
    },
}

#[cfg(unix)]
type XkbKeyboardReply = Option<(u8, u16, u16)>;

/// A thread, because the state of xkbcommon may not move between threads. It
/// is used like a lock around that state.
#[cfg(unix)]
#[derive(Clone)]
struct XkbKeyboardWorker(Arc<Mutex<(SyncSender<XkbWorkerCommand>, Receiver<XkbKeyboardReply>)>>);

#[cfg(unix)]
impl XkbKeyboardWorker {
    fn spawn(config: crate::XkbRmlvoConfig) -> Self {
        let (commands, command_receiver) = sync_channel(1);
        let (reply_sender, replies) = sync_channel(1);
        std::thread::Builder::new()
            .name("sophia-xkb-authority".to_owned())
            .spawn(move || {
                let mut seats = BTreeMap::<SeatId, crate::XkbKeyboardState>::new();
                while let Ok(command) = command_receiver.recv() {
                    let seat_id = match command {
                        XkbWorkerCommand::Key { seat, .. }
                        | XkbWorkerCommand::Modifiers { seat } => seat,
                    };
                    // A keymap that no longer compiles is a real fault, but
                    // panicking here would take the thread down and leave every
                    // later request looking like a poisoned lock. Answering
                    // `None` reports the failure through the same channel as
                    // any other unmappable key.
                    let state = match seats.entry(seat_id) {
                        std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
                        std::collections::btree_map::Entry::Vacant(entry) => {
                            match crate::XkbKeyboardState::new(&config) {
                                Ok(state) => entry.insert(state),
                                Err(_) => {
                                    if reply_sender.send(None).is_err() {
                                        break;
                                    }
                                    continue;
                                }
                            }
                        }
                    };
                    let reply = match command {
                        XkbWorkerCommand::Key {
                            keycode, pressed, layout, ..
                        } => {
                            if let Some(layout) = layout {
                                state.select_layout(layout);
                            }
                            state.map_evdev_key(keycode, pressed).map(|(keycode, before)| {
                                (keycode, before, state.event_state())
                            })
                        }
                        XkbWorkerCommand::Modifiers { .. } => {
                            let modifiers = state.event_state();
                            Some((0, modifiers, modifiers))
                        }
                    };
                    if reply_sender.send(reply).is_err() {
                        break;
                    }
                }
            })
            .expect("Sophia XKB authority worker must start");
        Self(Arc::new(Mutex::new((commands, replies))))
    }

    /// One question and its answer, under one lock, so that no caller gets
    /// the answer of another.
    ///
    /// It waits for as long as the worker runs, which does a table lookup and
    /// takes no lock. A deadline here once ended the service, and every client
    /// with it, when a busy machine did not run the worker in time.
    fn request(
        &self,
        command: XkbWorkerCommand,
    ) -> Result<Option<(u8, u16, u16)>, XServerFrontendRouteError> {
        let worker = self
            .0
            .lock()
            .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?;
        let (commands, replies) = &*worker;
        commands
            .send(command)
            .map_err(|_| XServerFrontendRouteError::XkbWorkerUnavailable)?;
        replies
            .recv()
            .map_err(|_| XServerFrontendRouteError::XkbWorkerUnavailable)
    }
}

#[cfg(unix)]
impl XServerFrontendRouteRegistry {
    #[cfg_attr(not(test), allow(dead_code))]
    fn register_client(
        &self,
        client: AuthorityClientId,
    ) -> Result<
        (
            XServerFrontendClientRouteRegistration,
            XServerFrontendClientRouteChannels,
        ),
        XServerFrontendRouteError,
    > {
        self.register_client_with_admission(client, None)
    }

    fn register_client_with_admission(
        &self,
        client: AuthorityClientId,
        admission: Option<ClientAdmissionContext>,
    ) -> Result<
        (
            XServerFrontendClientRouteRegistration,
            XServerFrontendClientRouteChannels,
        ),
        XServerFrontendRouteError,
    > {
        self.register_client_in_namespace(client, admission, None)
    }

    /// Give this registry the store its connections take their places from,
    /// against the declared client limit.
    ///
    /// BEFORE ANY ROW CAN BE PUBLISHED. A registry that admitted connections
    /// first and was given a store afterwards would have exposed queues whose
    /// accepted work has nowhere to go, and no later installation can go back
    /// and reserve for them. Once installed it does not change: the places
    /// held under it belong to it.
    ///
    /// The bound is declared, not imposed -- a durable store that already
    /// carries places from an earlier instance keeps the bound those were
    /// taken against. Reports the bound in force, or nothing if the store
    /// cannot be read or an owner is already installed.
    pub(crate) fn install_continuation_owner(
        &self,
        owner: &PrivateSettlementOwner,
        connections: NonZeroUsize,
    ) -> Option<usize> {
        let bound = owner.declare_connection_bound(connections)?;
        // Held weakly. The store retains inventories that hold this registry,
        // so owning it back would close a ring neither end could leave.
        self.continuation_owner.set(owner.settlement_ref()).ok()?;
        Some(bound)
    }

    /// Give this registry the owner that keeps its connections' evidence.
    ///
    /// BEFORE ANY ROW CAN BE PUBLISHED, for the same reason as the store: a
    /// connection exposed first would be one whose external keeper was decided
    /// after it was already admitted.
    ///
    /// ONCE, AND NOT AGAIN. A registry that could be given a second keeper
    /// could put one connection's evidence in one owner's inventory and the
    /// next connection's in another, and nothing afterwards could say which
    /// owner was responsible for what.
    pub(crate) fn install_custody_keeper(&self, keeper: PrivateCustodyKeeper) -> bool {
        self.custody_keeper.set(keeper).is_ok()
    }

    /// Whether this registry's connections' evidence is kept by that owner.
    ///
    /// BY INVENTORY IDENTITY, not by store or by bound. Two owners over one
    /// store are two separate inventories, and a service told they were
    /// interchangeable would reserve into one and look in the other.
    /// Whether this lease is on the owner that keeps this registry's
    /// connections' evidence.
    pub(crate) fn leased_by(&self, service: &PrivateServiceLease<'_>) -> bool {
        self.custody_keeper
            .get()
            .is_some_and(|keeper| service.keeps_for(keeper))
    }

    pub(crate) fn custody_keeper_is(&self, owner: &PrivateServiceOwner) -> bool {
        self.custody_keeper
            .get()
            .is_some_and(|keeper| keeper.kept_by(owner))
    }

    /// Registers a connection with the namespace it serves, known from the
    /// setup that admitted it, so a namespace-wide notice reaches it from
    /// this moment on (t195).
    fn register_client_in_namespace(
        &self,
        client: AuthorityClientId,
        admission: Option<ClientAdmissionContext>,
        namespace: Option<NamespaceId>,
    ) -> Result<
        (
            XServerFrontendClientRouteRegistration,
            XServerFrontendClientRouteChannels,
        ),
        XServerFrontendRouteError,
    > {
        let (input_sender, input) = sophia_wake::channel::bounded(self.per_client_input_capacity.get())
            .map_err(|_| XServerFrontendRouteError::ContinuationUnavailable { client })?;
        let (control_sender, control) = sophia_wake::channel::bounded(self.per_client_control_capacity.get())
            .map_err(|_| XServerFrontendRouteError::ContinuationUnavailable { client })?;
        let (protocol_sender, protocol) =
            sophia_wake::channel::bounded(self.per_client_protocol_capacity.get())
                .map_err(|_| XServerFrontendRouteError::ContinuationUnavailable { client })?;
        let (ordered_sender, ordered) = sync_channel(self.per_client_input_capacity.get());
        // Capacity changes release deferred controls in the frontend owner.
        if let Some(wake) = self.service_wake.notifier() {
            control.set_capacity_wake(wake);
        }
        // MINTED WITH THE QUEUE, so there is no moment at which this
        // registration's queue is reachable through a sender that no close can
        // serialize with. Bound to this registration: a replacement for the
        // same client mints its own, and closing this endpoint cannot reach it.
        let gate = Arc::new(PrivateHandoverGate::open());
        // Minted with the queue as well, and for the same reason: there is no
        // moment at which this connection has a sender that nothing counts.
        let wake = Arc::new(PrivateOrderedWake::for_first_sender());
        let ordered_sender = PrivateGatedOrderedSender {
            sender: Some(ordered_sender),
            gate: gate.clone(),
            wake: wake.clone(),
        };
        // THE PLACE IS TAKEN BEFORE THE ROW IS PUBLISHED, and before the
        // client table is held. The senders above already exist; what
        // publication does is make one reachable, and from that moment a
        // capsule can be accepted into that queue -- so a connection whose
        // accepted work would have nowhere to go must not be exposed at all.
        // Taking the settlement
        // store beneath the client table would reverse the order the retained
        // drive already uses -- it holds settlement and then takes clients to
        // release a lease. Two orders, one deadlock.
        let mut continuation = match self.continuation_owner.get() {
            // A store that has gone is not a store with room. This registry
            // does not own it, so the connection is refused rather than
            // exposed with nowhere to hand over to.
            Some(store) => {
                let owner = store
                    .owner()
                    .ok_or(XServerFrontendRouteError::ContinuationUnavailable { client })?;
                Some(
                    owner
                        .reserve_ordered_continuation()
                        .map_err(|_| XServerFrontendRouteError::ContinuationUnavailable {
                            client,
                        })?,
                )
            }
            None => None,
        };
        // Both halves are minted from the one cell, which is what makes the
        // question "did this registration make this receiver" answerable.
        let connection_state: Arc<std::sync::OnceLock<PrivateAppliedClientState>> =
            Arc::new(std::sync::OnceLock::new());
        let input_watermark = Arc::new(X11InputWatermark::default());
        let protocol_watermark = Arc::new(X11ProtocolWatermark::default());
        let senders = XServerFrontendClientRouteSenders {
            connection_state: connection_state.clone(),
            input: input_sender,
            input_watermark: input_watermark.clone(),
            control: control_sender,
            protocol: X11ProtocolSender {
                sender: protocol_sender,
                free: Arc::new(AtomicUsize::new(self.per_client_protocol_capacity.get())),
                watermark: protocol_watermark.clone(),
            },
            admission,
                namespace,
            ordered: ordered_sender,
            control_writer_gone: Arc::new(AtomicBool::new(false)),
        };
        // THE HOME THE RESERVATION MADE, when there is one. A reservation
        // allocates the home along with the place, so the registration and the
        // place hold the same one and nothing has to be moved between them
        // later. Without a store there is no place, so this connection gets a
        // home of its own that goes when it does.
        let home = match continuation.as_ref().and_then(PrivateOrderedContinuationSlot::home) {
            Some(home) => home,
            None => Arc::new(PrivateOrderedHome::empty()),
        };
        home.origin.set(Arc::downgrade(&self.clients))
            .map_err(|_| XServerFrontendRouteError::ContinuationUnavailable { client })?;
        // AND THIS CONNECTION'S EXTERNAL KEEPER, on the same reservation and
        // before the same boundary. The place and the maintenance destination
        // above are storage inside the store; this is the custody outside it
        // that will hold whatever this connection's worker leaves. All three
        // are set aside before the row goes in, because after that this
        // connection has work that can be accepted and nowhere honest to put
        // the evidence of how it ended.
        //
        // NO KEEPER INSTALLED MEANS NO CUSTODY, which is the public frontend's
        // shape: there is no private service owner, so there is nothing to
        // reserve from and nothing is claimed about one.
        // THIS CONNECTION'S TEARDOWN RESPONSIBILITY, prepared before its row
        // is published and before any accepted work can depend on it. The
        // place moves into it here: one home for the reservation, so a later
        // conversion or a late lifecycle attachment reaches the same state
        // this connection's destruction will act on.
        let mut cleanup = Some(Arc::new(PrivateCleanupRecord::prepared_for(
            self,
            client,
            continuation.take(),
            home,
            Arc::clone(&gate),
            connection_state.clone(),
        )));
        let mut custody = match (self.custody_keeper.get(), cleanup.as_ref()) {
            (Some(keeper), Some(record)) if record.holds_a_place() => {
                // THE GATE THIS CONNECTION'S QUEUE WAS MINTED WITH, handed to
                // its custody here -- before the row goes in, on the same
                // reservation. The sender above already has it, and this is
                // what makes the source's gate the same gate rather than one
                // that merely matches.
                match keeper.reserve_for(
                    &record.maintenance_identity().expect("it holds a place"),
                    Arc::clone(&gate),
                    Arc::clone(record),
                ) {
                    PrivateCustodyReserved::Reserved(registered) => Some(registered),
                    // REFUSED BEFORE EXPOSURE, and the place above goes back
                    // with it: this connection is not admitted at all rather
                    // than admitted without a keeper. A saturated inventory is
                    // a limitation to report, and nothing here retires another
                    // connection's evidence to make room.
                    PrivateCustodyReserved::AlreadyKept
                    | PrivateCustodyReserved::Saturated
                    | PrivateCustodyReserved::Foreign
                    | PrivateCustodyReserved::Unreadable => {
                        // THIS ATTEMPT'S OWN RESERVATIONS, AND ONLY THOSE. The
                        // record was never published, so nothing outside this
                        // call has it and disposing of the place is all it
                        // owes.
                        if let Some(unexposed) = cleanup.take() {
                            unexposed.relinquish_unexposed();
                        }
                        return Err(XServerFrontendRouteError::EvidenceCustodyUnavailable {
                            client,
                        });
                    }
                }
            }
            _ => None,
        };
        let published = self.publish_registered_client(
            client,
            senders,
            &mut cleanup,
            &mut custody,
        );
        // The client table is released here, before the place is disposed of.
        //
        // A RESERVATION THAT PUBLISHED NOTHING IS NOT RETAINED WORK. Every
        // refusal above happened with no row and no reachable queue, so no
        // capsule could have been accepted for this connection and the place
        // owes nothing. Publication is what takes it: on success the
        // registration holds it, and this is None.
        if let Some(unexposed) = cleanup.take() {
            unexposed.relinquish_unexposed();
        }
        // THE SAME FOR THE KEEPER'S ENTRY, and only for an attempt that was
        // never exposed. Publication takes it exactly as it takes the place,
        // so this is None on success. A refusal here -- a duplicate client
        // arriving after preparation, say -- gives back the entry THIS attempt
        // reserved and nothing else: the live sibling this attempt collided
        // with keeps its own custody, its own home and its own accounting.
        if let Some(unexposed) = custody.take() {
            unexposed.release_unexposed();
        }
        let registration = published?;
        Ok((
            registration,
            XServerFrontendClientRouteChannels {
                input,
                input_watermark,
                control,
                protocol: X11ProtocolReceiver::Tracked {
                    receiver: protocol,
                    registration: connection_state.clone(),
                    watermark: protocol_watermark.clone(),
                },
                protocol_watermark,
                ordered: XAuthorityOrderedReceiver {
                    receiver: ordered,
                    registration: connection_state,
                    capacity: self.per_client_input_capacity.get(),
                    wake,
                },
            },
        ))
    }

    /// Insert the row and mint the registration that owns it.
    ///
    /// Separated so the client table is held for exactly this, and released
    /// before the caller disposes of anything held elsewhere.
    ///
    /// The place is taken out of `continuation` only once the row is in. A
    /// caller that gets an error back still owns it, and one that gets a
    /// registration back does not: taken means published.
    fn publish_registered_client(
        &self,
        client: AuthorityClientId,
        senders: XServerFrontendClientRouteSenders,
        cleanup: &mut Option<Arc<PrivateCleanupRecord>>,
        custody: &mut Option<PrivateRegisteredCustody>,
    ) -> Result<XServerFrontendClientRouteRegistration, XServerFrontendRouteError> {
        let mut clients = self
            .clients
            .lock()
            .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?;
        if clients.contains_key(&client) {
            return Err(XServerFrontendRouteError::DuplicateClient { client });
        }
        // THE NUMBER ITSELF, TAKEN BEFORE ANYTHING IS ESTABLISHED UNDER IT.
        // The recovery ledger below and the expected writer after it are both
        // keyed by this number, so a claim placed only before the row would
        // let a predecessor's unfinished ending reach state a successor had
        // already reset.
        //
        // NO ROW IS NOT NO OCCUPANT. A row is removed when a send finds its
        // endpoint gone and when a client stops draining its queue, so the
        // check above says nothing about whether the connection that had this
        // number has finished with it.
        //
        // LOCK ORDER: the client table, then this. Nothing takes the client
        // table while holding the occupancy record.
        let record = cleanup.as_ref().expect("a publication has its record");
        let number = match self.occupancy.claim(client, &record.connection_state) {
            Ok(right) => right,
            Err(PrivateNumberRefusal::Excluded) => {
                return Err(XServerFrontendRouteError::ClientNumberExcluded { client });
            }
            // NOT THE SAME REFUSAL. Excluded says an incumbent owns this
            // number; an unreadable record has established no such thing, and
            // saying it had would be reporting a fact nobody checked. Startup
            // is refused either way.
            Err(PrivateNumberRefusal::Unreadable) => {
                return Err(XServerFrontendRouteError::RegistryPoisoned);
            }
        };
        if let Err(refusal) = self
            .input_recovery
            .register(client, Some(&record.connection_state))
        {
            // Nothing was established under it, so it goes straight back.
            number.relinquish_unpublished();
            return Err(refusal);
        }
        // KEPT WITH THE RESPONSIBILITY, which is what ends it. A right held by
        // the frame that published would be one a lost row or an ended view
        // could hand to somebody else.
        record
            .number
            .set(number)
            .unwrap_or_else(|_| panic!("a record is published once"));
        // A writer for this client exists or is about to: registration comes
        // before the spawn, and control accepted in that window is not control
        // with nowhere to go. The writer stopping is what clears it.
        if let Some(completion) = self.control_completion.get() {
            completion.expect_writer(client);
        }
        clients.insert(client, senders);
        Ok(XServerFrontendClientRouteRegistration {
            // TAKEN WITH THE ROW, like the place. What this registration gets
            // is a capability naming the one custody reserved for it -- not a
            // licence to make a publication home later, and not a handle that
            // keeps one alive. Asking twice names the same home.
            ordered_custody: custody.take(),
            // AND THE RESPONSIBILITY THIS HANDLE CARRIES, which its keeper
            // also reaches. Taken with the row for the same reason as the
            // place: from publication onwards this connection's destruction
            // owes what is in here.
            cleanup: cleanup.take().expect("a published row has its record"),
        })
    }

    fn route_input(
        &self,
        route: XAuthorityClientInputEvent,
    ) -> Result<(), XServerFrontendRouteError> {
        let senders = self.client_senders(route.client)?;
        let incarnation = senders.connection_state.clone();
        let watermark = senders.input_watermark.clone();
        if !self.input_recovery.bind(route.delivery, route.client)? {
            return Ok(());
        }
        match self.route_to_client(route.client, &incarnation, senders.input, route) {
            Ok(()) => {
                watermark.queued();
                Ok(())
            }
            Err(error @ XServerFrontendRouteError::ClientQueueFull { client }) => {
                // A client that stops draining its private input queue has
                // failed as an endpoint. Remove every sender for that client
                // so later routes cannot repeatedly pressure the shared
                // broker and its worker observes channel disconnection.
                // BOTH BY IDENTITY. The recovery disconnect is as keyed by
                // the number as the removal is, so a successor would be
                // disconnected as readily as it would be removed. Neither
                // happens unless the row under this number is still the
                // connection whose sender failed.
                if self.remove_row_of(client, &incarnation)? {
                    // AND THE DISCONNECT COMPARES AGAIN, under its own
                    // acquisition. The row check above released the client
                    // table before this line; a successor can publish in
                    // between, and its recovery entry would then be the one
                    // under this number. The identity travels to the act.
                    self.input_recovery.disconnect_exact(
                        client,
                        &incarnation,
                        AuthorityInputDeliveryOutcome::ClientDisconnected,
                        route.delivery,
                    )?;
                }
                Err(error)
            }
            result => result,
        }
    }

    fn register_surface(
        &self,
        client: AuthorityClientId,
        namespace: NamespaceId,
        surface: SurfaceId,
        window: XResourceId,
    ) -> Result<(), XServerFrontendRouteError> {
        let admission = self.client_senders(client)?.admission;
        let mut surfaces = self
            .surfaces
            .lock()
            .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?;
        if surfaces.contains_key(&surface) {
            return Err(XServerFrontendRouteError::DuplicateSurface { surface });
        }
        surfaces.insert(
            surface,
            XServerFrontendSurfaceRoute {
                client,
                namespace,
                admission,
                window,
            },
        );
        Ok(())
    }

    fn remove_surface(
        &self,
        surface: SurfaceId,
    ) -> Result<bool, XServerFrontendRouteError> {
        Ok(self
            .surfaces
            .lock()
            .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?
            .remove(&surface)
            .is_some())
    }

    fn surface_route_observation(
        &self,
        surface: SurfaceId,
    ) -> Result<Option<AuthoritySurfaceRouteObservation>, XServerFrontendRouteError> {
        Ok(self
            .surfaces
            .lock()
            .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?
            .get(&surface)
            .map(|route| AuthoritySurfaceRouteObservation {
                surface,
                client: route.client,
                admission: route.admission,
            }))
    }

    fn emit_metadata_candidate(
        &self,
        candidate: sophia_protocol::ReducedMetadataCandidate,
    ) -> Result<(), XServerFrontendRouteError> {
        let client = self
            .surfaces
            .lock()
            .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?
            .get(&candidate.surface)
            .map(|route| route.client)
            .ok_or(XServerFrontendRouteError::UnknownSurface {
                surface: candidate.surface,
            })?;
        #[cfg(all(test, unix))]
        {
            // Taken out first: a sender that overtakes must not wait here.
            let stop = self.before_metadata_send.lock().unwrap().take();
            if let Some((arrived, resume)) = stop {
                let _ = arrived.send(());
                let _ = resume.recv_timeout(Duration::from_secs(5));
            }
        }
        match self
            .metadata_candidate_sender
            .try_send(AuthorityClientMetadataCandidate { client, candidate })
        {
            Ok(()) => Ok(()),
            Err(TrySendError::Full(_)) => Err(XServerFrontendRouteError::MetadataQueueFull),
            Err(TrySendError::Disconnected(_)) => {
                Err(XServerFrontendRouteError::MetadataQueueDisconnected)
            }
        }
    }
}
include!("registry/present.rs");
include!("registry/present_clock_completion.rs");
include!("registry/ordered.rs");
include!("registry/delivery.rs");
include!("registry/delivery_control.rs");
include!("registry/pointer_replay.rs");
include!("registry/pointer_departure.rs");
include!("registry/pointer_cursor.rs");
include!("registry/control_backlog.rs");
include!("registry/present_msc.rs");

include!("registry/present_layout.rs");

include!("registry/window_parents.rs");
include!("registry/root_key.rs");
