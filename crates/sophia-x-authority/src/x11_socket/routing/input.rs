#[cfg(unix)]
const XI_POINTER_EMULATED: u32 = 1 << 16;

#[cfg(unix)]
fn clamp_input_coordinate(value: f64) -> i16 {
    if !value.is_finite() {
        return 0;
    }
    value
        .floor()
        .clamp(f64::from(i16::MIN), f64::from(i16::MAX)) as i16
}

#[cfg(unix)]
fn encode_xi_device_event(
    byte_order: XByteOrder,
    sequence: u16,
    event_type: u16,
    event: XAuthorityInputEvent,
    event_window: XResourceId,
    child_window: XResourceId,
    event_x: i16,
    event_y: i16,
    flags: u32,
) -> Vec<u8> {
    encode_xi_device_frame(byte_order, sequence, event_type, event, event_window,
        child_window, event_x, event_y, flags).as_bytes().to_vec()
}

#[cfg(unix)]
fn encode_xi_crossing_event(
    byte_order: XByteOrder,
    sequence: u16,
    event_type: u16,
    event: XAuthorityInputEvent,
    event_window: XResourceId,
) -> Vec<u8> {
    encode_xi_crossing_frame(byte_order, sequence, event_type, event, event_window)
        .as_bytes().to_vec()
}

#[cfg(unix)]
fn write_xi_u16(byte_order: XByteOrder, out: &mut [u8], value: u16) {
    match byte_order {
        XByteOrder::LittleEndian => out.copy_from_slice(&value.to_le_bytes()),
        XByteOrder::BigEndian => out.copy_from_slice(&value.to_be_bytes()),
    }
}

#[cfg(unix)]
fn write_xi_u32(byte_order: XByteOrder, out: &mut [u8], value: u32) {
    match byte_order {
        XByteOrder::LittleEndian => out.copy_from_slice(&value.to_le_bytes()),
        XByteOrder::BigEndian => out.copy_from_slice(&value.to_be_bytes()),
    }
}

#[cfg(unix)]
enum X11InputEventReceiver {
    Plain(Receiver<XAuthorityInputEvent>),
    Routed {
        receiver: sophia_wake::channel::Receiver<XAuthorityClientInputEvent>,
        deliveries: Option<Sender<AuthorityClientInputDelivery>>,
        recovery: Option<InputRecovery>,
    },
}

#[cfg(unix)]
type X11ReceivedInputEvent = (
    XAuthorityInputEvent,
    Option<XResourceId>,
    Option<u16>,
    Option<XResourceId>,
    Option<u16>,
    Option<XResourceId>,
    u16,
    Option<crate::XPointerGrabCrossing>,
    Option<crate::XPointerGrabTarget>,
    Option<XResourceId>,
    Option<XResourceId>,
    Option<AuthorityInputDeliveryId>,
);

#[cfg(unix)]
impl X11InputEventReceiver {
    fn wake(&self) -> Option<sophia_wake::Notifier> {
        match self {
            Self::Plain(_) => None,
            Self::Routed { receiver, .. } => receiver.notifier(),
        }
    }

    #[cfg(test)]
    fn recv_timeout(&self, client: AuthorityClientId) -> Result<X11ReceivedInputEvent, RecvTimeoutError> {
        self.receive_with_wait(client, &AtomicBool::new(false), Some(Duration::from_millis(10)))
    }

    fn receive(
        &self,
        client: AuthorityClientId,
        stop: &AtomicBool,
    ) -> Result<X11ReceivedInputEvent, RecvTimeoutError> {
        self.receive_with_wait(client, stop, None)
    }

    fn receive_with_wait(&self, client: AuthorityClientId, stop: &AtomicBool, timeout: Option<Duration>) -> Result<X11ReceivedInputEvent, RecvTimeoutError> {
        match self {
            Self::Plain(receiver) => receiver
                .recv_timeout(Duration::from_millis(10))
                .map(|event| (event, None, None, None, None, None, 0, None, None, None, None, None)),
            Self::Routed { receiver, .. } => {
                let received = match timeout {
                    Some(timeout) => receiver.recv_timeout(timeout),
                    None => receiver.recv_until_stopped(stop)
                        .map_err(|_| RecvTimeoutError::Disconnected)?
                        .ok_or(RecvTimeoutError::Disconnected),
                };
                match received {
                    Ok(route) if route.client == client => Ok((
                        route.event,
                        route.target_window,
                        route.xi_event_type,
                        route.xi_event_window,
                        route.xi_emulated_button_type,
                        route.xi_emulated_button_window,
                        route.xi_pointer_crossing_mask,
                        route.grab_crossing,
                        route.grab_target,
                        route.propagation_stop,
                        route.pointer_left_for,
                        route.delivery,
                    )),
                    // Drop one misaddressed route, then let the writer loop
                    // observe its stop flag before it receives again.
                    Ok(route) => {
                        let _ = self.send_delivery(route.client, route.delivery,
                            AuthorityInputDeliveryOutcome::RouteRejected);
                        Err(RecvTimeoutError::Timeout)
                    },
                    Err(error) => Err(error),
                }
            }
        }
    }

    fn send_delivery(
        &self,
        client: AuthorityClientId,
        delivery: Option<AuthorityInputDeliveryId>,
        outcome: AuthorityInputDeliveryOutcome,
    ) -> Result<(), X11SetupSocketError> {
        if let Self::Routed { recovery: Some(recovery), .. } = self {
            return recovery.finish(client, delivery, outcome)
                .map_err(|error| X11SetupSocketError::new(error.to_string()));
        }
        let Some(delivery) = delivery else { return Ok(()); };
        let Self::Routed {
            deliveries: Some(sender),
            ..
        } = self
        else {
            return Ok(());
        };
        match sender.send(AuthorityClientInputDelivery {
            client,
            delivery,
            outcome,
        }) {
            Ok(()) | Err(_) => Ok(()),
        }
    }
}

#[cfg(unix)]
enum X11ControlChannels {
    Routed {
        receiver: Receiver<AuthorityClientControlCommand>,
        acknowledgements: sophia_wake::SignalSender<AuthorityClientControlAck>,
        /// Present only on a private instance, where every accepted control
        /// has a registration waiting for its outcome.
        completion: Option<ControlCompletionRegistry>,
    },
    ClientBound {
        receiver: sophia_wake::channel::Receiver<X11RoutedControl>,
        acknowledgements: sophia_wake::SignalSender<AuthorityClientControlAck>,
        completion: Option<ControlCompletionRegistry>,
    },
}

#[cfg(unix)]
impl X11ControlChannels {
    fn wake(&self) -> Option<sophia_wake::Notifier> {
        match self {
            Self::Routed { .. } => None,
            Self::ClientBound { receiver, .. } => receiver.notifier(),
        }
    }

    #[cfg(test)]
    fn recv_timeout(&self, client: AuthorityClientId) -> Result<X11RoutedControl, RecvTimeoutError> {
        match self {
            Self::ClientBound { receiver, .. } => receiver.recv_timeout(Duration::from_millis(10)),
            Self::Routed { .. } => self.receive(client, &AtomicBool::new(false)),
        }
    }

    fn receive(
        &self,
        client: AuthorityClientId,
        stop: &AtomicBool,
    ) -> Result<X11RoutedControl, RecvTimeoutError> {
        match self {
            Self::Routed { receiver, .. } => {
                match receiver.recv_timeout(Duration::from_millis(10)) {
                    Ok(route) if route.client == client => Ok(X11RoutedControl::Authority {
                        command: route.command,
                        focus: None,
                        claim: None,
                        // This path takes a command straight off the shared
                        // receiver rather than from a private producer, so
                        // there is no registration to carry.
                        completion: None,
                    }),
                    // Drop one misaddressed route, then let the writer
                    // loop observe its stop flag before it receives again.
                    Ok(_) => Err(RecvTimeoutError::Timeout),
                    Err(error) => Err(error),
                }
            }
            Self::ClientBound { receiver, .. } => receiver.recv_until_stopped(stop)
                .map_err(|_| RecvTimeoutError::Disconnected)?
                .ok_or(RecvTimeoutError::Disconnected),
        }
    }

    fn completion(&self) -> Option<&ControlCompletionRegistry> {
        match self {
            Self::Routed { completion, .. } | Self::ClientBound { completion, .. } => {
                completion.as_ref()
            }
        }
    }

    /// Send, and say which of the three things happened.
    ///
    /// Delivered, retained because the channel is full, or not published at
    /// all because the receiver is gone. The last two are different facts and
    /// neither is a delivery.
    fn emit_ack(&self, acknowledgement: AuthorityClientControlAck) -> ControlPublication {
        match self {
            Self::Routed {
                acknowledgements, ..
            }
            | Self::ClientBound {
                acknowledgements, ..
            } => match acknowledgements.try_send(acknowledgement) {
                Ok(()) => ControlPublication::Delivered,
                Err(TrySendError::Disconnected(_)) => ControlPublication::ReceiverGone,
                Err(TrySendError::Full(_)) => ControlPublication::Retained,
            },
        }
    }

    /// Ask whether this writer may go on to apply a control.
    ///
    /// A writer is a continuation, not a beginning: routing the command into
    /// this queue was already an authoritative effect, and the claim was taken
    /// there. Everything after this can leave the runtime changed with no
    /// acknowledgement sent, which is exactly the state that must not later be
    /// reported as unexecuted -- so the answer is checked, not announced.
    fn resume_execution(
        &self,
        token: Option<ControlCompletionToken>,
    ) -> ControlExecutionClaim {
        match (self.completion(), token) {
            (Some(registry), Some(token)) => registry.resume_execution(token),
            // No registration was made for this operation, so no record
            // governs it. The ordinary path works exactly as before.
            (_, None) => ControlExecutionClaim::Ungoverned,
            // A registration with no registry to answer to. Nothing here can
            // establish who owns the outcome, so nothing here may produce one.
            (None, Some(_)) => {
                ControlExecutionClaim::Refused(ControlClaimRefusal::Unavailable)
            }
        }
    }

    /// Report that this operation has reached one step.
    ///
    /// Failing to record that a step is beginning prevents the step: an
    /// effect nobody recorded the intent for cannot afterwards be told from
    /// one that never happened.
    fn record_progress(
        &self,
        token: Option<ControlCompletionToken>,
        progress: ControlProgress,
    ) -> Result<(), ControlProgressRefusal> {
        match (self.completion(), token) {
            (Some(registry), Some(token)) => registry.record_progress(token, progress),
            // No record governs this operation, so there is nothing to report
            // to and nothing gating the effect.
            (_, None) => Ok(()),
            // A registration whose registry cannot be reached. The effect must
            // not happen: an effect nothing recorded the intent for cannot be
            // told afterwards from one that never happened.
            (None, Some(_)) => Err(ControlProgressRefusal::Unavailable),
        }
    }


    /// Publish an acknowledgement against a private completion registration.
    ///
    /// The registration authorises the send and the send happens under the
    /// same hold, so an acknowledgement the record refuses is refused before
    /// anyone outside can see it. Sending first and reporting afterwards
    /// refused nothing: a contradicting or duplicate acknowledgement was
    /// already at the receiver, and no later verdict could recall it.
    ///
    /// The command is never replayed from here. Whatever its effect was, it
    /// has already happened; only the acknowledgement is retained.
    fn send_ack_for(
        &self,
        client: AuthorityClientId,
        acknowledgement: AuthorityControlAck,
        token: Option<ControlCompletionToken>,
    ) -> Result<(), X11SetupSocketError> {
        let owned = AuthorityClientControlAck {
            client,
            acknowledgement,
        };
        let publication = match (self.completion(), token) {
            (Some(registry), Some(token)) => {
                match registry.publish_with(token, owned, |owned| self.emit_ack(*owned)) {
                    Ok(publication) => publication,
                    // Nothing was sent. Another owner holds this operation's
                    // outcome, so there is nothing here to deliver and nothing
                    // to retain.
                    Err(refusal) => {
                        return Err(X11SetupSocketError::new(format!(
                            "X11 control acknowledgement refused by its completion record: \
                             {refusal:?}"
                        )));
                    }
                }
            }
            // No registration governs it, exactly as the ordinary path has
            // always been.
            (_, None) => self.emit_ack(owned),
            // A registration whose registry cannot be reached. Nothing here
            // can establish whether this acknowledgement may be published.
            (None, Some(_)) => {
                return Err(X11SetupSocketError::new(
                    "X11 control acknowledgement has a registration with no registry",
                ));
            }
        };
        match publication {
            // A gone receiver has always been tolerated here, and that stays
            // the ordinary behaviour: the writer is not failed because nobody
            // is listening. It is reported precisely to the registry above,
            // because a caller that sees only Ok cannot tell publication from
            // the receiver having disappeared.
            ControlPublication::Delivered | ControlPublication::ReceiverGone => Ok(()),
            ControlPublication::Retained => Err(X11SetupSocketError::new(
                "X11 control acknowledgement channel is full",
            )),
        }
    }
}

#[cfg(unix)]
impl From<XAuthorityKeyEvent> for XAuthorityInputEvent {
    fn from(event: XAuthorityKeyEvent) -> Self {
        Self::Key(event)
    }
}

#[cfg(unix)]
impl XServerFrontendRouteRegistry {
    fn route_resolved_input(
        &self,
        namespace: NamespaceId,
        client: AuthorityClientId,
        surface_window: XResourceId,
        target_window: Option<XResourceId>,
        event: XAuthorityInputEvent,
        delivery: Option<AuthorityInputDeliveryId>,
        grab_crossing: Option<crate::XPointerGrabCrossing>,
        grab_target: Option<crate::XPointerGrabTarget>,
        propagation_stop: Option<XResourceId>,
    ) -> Result<(), XServerFrontendRouteError> {
        // This is logical input already admitted past epoch and freeze checks.
        // Publish it before subscription filtering or a possibly stalled writer.
        self.input_authority.lock()
            .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?
            .observe_query_input(namespace, surface_window, event);
        // A grab's client that does not own the surface is told of the
        // event on the grab window (t060).
        let event = match (event, target_window) {
            (XAuthorityInputEvent::Pointer(pointer), Some(window)) => {
                let owner = self
                    .surfaces
                    .lock()
                    .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?
                    .get(&pointer.surface)
                    .map(|surface| surface.client);
                match owner {
                    Some(owner) if owner != client => {
                        self.point_relative_to(owner, surface_window, window, event)?
                    }
                    _ => event,
                }
            }
            _ => event,
        };
        let (xi_device, selected_type) = match event {
            // The writer finds a key's window from the focus, for core and XI2.
            XAuthorityInputEvent::Key(_) => (3, None),
            XAuthorityInputEvent::Pointer(XAuthorityPointerEvent {
                kind: XAuthorityPointerEventKind::Button { pressed, .. },
                ..
            }) => (2, Some(if pressed { 4 } else { 5 })),
            XAuthorityInputEvent::Pointer(XAuthorityPointerEvent {
                kind:
                    XAuthorityPointerEventKind::Axis {
                        horizontal_position_v120,
                        vertical_position_v120,
                        ..
                    },
                ..
            }) => (
                2,
                (horizontal_position_v120.is_some() || vertical_position_v120.is_some())
                    .then_some(6),
            ),
            XAuthorityInputEvent::Pointer(_) => (2, Some(6)),
        };
        let event_window = target_window.unwrap_or(surface_window);
        let event_ancestry = self.window_ancestry(client, event_window)?;
        let xi_event_window = if let Some(selected_type) = selected_type {
            let authority = self
                .input_authority
                .lock()
                .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?;
            (xi_device == 2)
                .then(|| authority.pointer_grab(namespace))
                .flatten()
                .filter(|grab| {
                    grab.owner == client.raw() && grab.selects_xi_event(selected_type)
                })
                .map(|grab| grab.window)
                .or_else(|| {
                    event_ancestry
                        .iter()
                        .find(|window| {
                            authority.xi_event_selected(
                                namespace,
                                client.raw(),
                                **window,
                                xi_device,
                                selected_type,
                            )
                        })
                        .copied()
                })
        } else {
            None
        };
        let xi_event_type = xi_event_window.and(selected_type);
        let xi_emulated_button_selected_type = match event {
            XAuthorityInputEvent::Pointer(XAuthorityPointerEvent {
                kind: XAuthorityPointerEventKind::Axis { pressed, .. },
                ..
            }) => Some(if pressed { 4 } else { 5 }),
            _ => None,
        };
        let xi_emulated_button_window =
            if let Some(selected_type) = xi_emulated_button_selected_type {
                let authority = self
                    .input_authority
                    .lock()
                    .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?;
                authority
                    .pointer_grab(namespace)
                    .filter(|grab| {
                        grab.owner == client.raw() && grab.selects_xi_event(selected_type)
                    })
                    .map(|grab| grab.window)
                    .or_else(|| {
                        event_ancestry
                            .iter()
                            .find(|window| {
                                authority.xi_event_selected(
                                    namespace,
                                    client.raw(),
                                    **window,
                                    xi_device,
                                    selected_type,
                                )
                            })
                            .copied()
                    })
            } else {
                None
            };
        let xi_emulated_button_type =
            xi_emulated_button_window.and(xi_emulated_button_selected_type);
        let transition_types: &[u16] = if xi_device == 2 { &[7, 8] } else { &[] };
        let authority = self
            .input_authority
            .lock()
            .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?;
        let xi_pointer_crossing_mask = transition_types.iter().fold(0u16, |mask, event_type| {
            if event_ancestry.iter().any(|window| {
                authority.xi_event_selected(
                    namespace,
                    client.raw(),
                    *window,
                    xi_device,
                    *event_type,
                )
            }) {
                mask | (1 << event_type)
            } else {
                mask
            }
        });
        // Queue saturation can revoke this client and clean its grabs. Do
        // not carry the subscription-read lock into that recovery path.
        drop(authority);
        let route = XAuthorityClientInputEvent {
            client,
            event,
            target_window,
            xi_event_type,
            xi_event_window,
            xi_emulated_button_type,
            xi_emulated_button_window,
            xi_pointer_crossing_mask,
            grab_crossing,
            grab_target,
            propagation_stop,
            pointer_left_for: None,
            delivery,
        };
        match self.route_input(route) {
            Ok(()) => Ok(()),
            Err(error) => {
                tracing::warn!("sophia_x11_input_route status=rejected reason={error:?} content=redacted");
                match error {
                    XServerFrontendRouteError::ClientQueueFull { .. }
                    | XServerFrontendRouteError::ClientQueueDisconnected { .. } => {
                        self.input_recovery.reject_bound_route(client, delivery)?;
                    }
                    _ => self.send_input_delivery(
                        client,
                        delivery,
                        AuthorityInputDeliveryOutcome::RouteRejected,
                    )?,
                }
                Err(error)
            }
        }
    }

    /// The client's own table of its windows. The clients lock is released
    /// before the caller takes the table.
    fn window_table(
        &self,
        client: AuthorityClientId,
    ) -> Result<Option<Arc<Mutex<XCoreEventSelectionState>>>, XServerFrontendRouteError> {
        Ok(self
            .clients
            .lock()
            .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?
            .get(&client)
            .and_then(|senders| senders.connection_state.get())
            .map(|state| state.selections.clone()))
    }

    /// Records the window that the pointer is in from this event on: the
    /// innermost one of the surface owner's there, or the root outside the
    /// surface. It is settled here, in the order of the events. A writer
    /// handles a motion later, and the press after it must not meet the window
    /// that the pointer has left (t485). An owner without a table has the
    /// surface's window. Not to be called with the pointer state locked.
    fn observe_routed_pointer(
        &self,
        surface: XServerFrontendSurfaceRoute,
        event_x: i16,
        event_y: i16,
    ) -> Result<(), XServerFrontendRouteError> {
        let window = match self.window_table(surface.client)? {
            Some(selections) => {
                let selections = selections
                    .lock()
                    .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?;
                if selections.surface_contains(surface.window, event_x, event_y) {
                    selections.pointer_event_target(surface.window, event_x, event_y)
                } else {
                    XResourceId::new(u64::from(X_SETUP_DEFAULT_ROOT), 1)
                }
            }
            None => surface.window,
        };
        self.input_authority
            .lock()
            .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?
            .observe_pointer_window(surface.namespace, window);
        Ok(())
    }

    /// The event with its point made relative to `window`. A recipient that
    /// does not own the surface holds no geometry for it, and its writer
    /// reads the point against the window it is told of, so the conversion
    /// is made here from the surface owner's table (t060). Without that
    /// table, or a window it does not know, the point is left as it came.
    fn point_relative_to(
        &self,
        tree_owner: AuthorityClientId,
        surface_window: XResourceId,
        window: XResourceId,
        event: XAuthorityInputEvent,
    ) -> Result<XAuthorityInputEvent, XServerFrontendRouteError> {
        let XAuthorityInputEvent::Pointer(mut pointer) = event else {
            return Ok(event);
        };
        if window == surface_window {
            return Ok(event);
        }
        if let Some(selections) = self.window_table(tree_owner)? {
            (pointer.event_x, pointer.event_y) = selections
                .lock()
                .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?
                .pointer_event_coordinates(surface_window, window, pointer.event_x, pointer.event_y);
        }
        Ok(XAuthorityInputEvent::Pointer(pointer))
    }

    /// A core device event reaches every client that selected it on the
    /// event window or an ancestor, not only the surface's owner (t220):
    /// each peer's writer resolves the window it selected on, propagation
    /// and coordinates from its own selection table, given the surface
    /// window to start from. A pointer grab active before the event,
    /// implicit or explicit, confines it to the grab's client, as the
    /// reference's TryClientEvents refuses any other (t230); the press that
    /// activates a grab still reaches every client that selected it. A
    /// keyboard grab confines a key, the press that activates a passive one
    /// and the release that ends it included (t467). A peer whose queue
    /// refuses the copy loses only its copy. Returns the peers.
    fn route_to_selecting_peers(
        &self,
        namespace: NamespaceId,
        owner: AuthorityClientId,
        surface_window: XResourceId,
        target_window: Option<XResourceId>,
        event: XAuthorityInputEvent,
        confined_by_grab: bool,
        grab_crossing: Option<crate::XPointerGrabCrossing>,
        source_window: Option<XResourceId>,
        // Whose window tree the walk reads. `owner` is the first recipient,
        // which a grab the press activated makes another client.
        tree_owner: AuthorityClientId,
    ) -> Result<Vec<AuthorityClientId>, XServerFrontendRouteError> {
        const KEY_PRESS: u32 = 1 << 0;
        const KEY_RELEASE: u32 = 1 << 1;
        const BUTTON_PRESS: u32 = 1 << 2;
        const BUTTON_RELEASE: u32 = 1 << 3;
        const ENTER_WINDOW: u32 = 1 << 4;
        const LEAVE_WINDOW: u32 = 1 << 5;
        const POINTER_MOTION: u32 = 1 << 6;
        const BUTTON_MOTION: u32 = (1 << 8) | (1 << 9) | (1 << 10) | (1 << 11) | (1 << 12) | (1 << 13);
        if confined_by_grab {
            return Ok(Vec::new());
        }
        let mask = match event {
            XAuthorityInputEvent::Key(key) => if key.pressed { KEY_PRESS } else { KEY_RELEASE },
            XAuthorityInputEvent::Pointer(pointer) => match pointer.kind {
                XAuthorityPointerEventKind::Button { pressed, .. }
                | XAuthorityPointerEventKind::Axis { pressed, .. } => {
                    if pressed { BUTTON_PRESS } else { BUTTON_RELEASE }
                }
                // A motion is also what a crossing rides on: a peer that
                // selected EnterWindow or LeaveWindow on the path is told of
                // the motion so its writer can generate the crossings it
                // selected (XTS Xlib11 KeymapNotify 3).
                XAuthorityPointerEventKind::Motion => {
                    POINTER_MOTION | BUTTON_MOTION | ENTER_WINDOW | LEAVE_WINDOW
                }
            },
        };
        // Propagation is one decision for every client: the event goes to
        // the first window up from the source where any client selected
        // it, and to every client that selected it there; a client that
        // selected only higher up hears nothing.
        // A button event's walk starts where it happened: the pointer
        // window the owner's writer resolved for the last motion, so the
        // fan-out and the owner's delivery share one propagation (t220).
        let event_window = self
            .source_under_surface(tree_owner, source_window, surface_window)?
            .unwrap_or_else(|| target_window.unwrap_or(surface_window));
        let mut propagated_to = None;
        let mut peers = Vec::new();
        for window in self.window_ancestry(tree_owner, event_window)? {
            let subscribers = self.core_event_subscribers(namespace, window, mask)?;
            if !subscribers.is_empty() {
                propagated_to = Some(window);
                peers = subscribers.into_iter().filter(|peer| *peer != owner).collect();
                break;
            }
            // Nobody selected a button here and the window's mask says it
            // goes no further. Keys and motion keep the walks they had
            // (t220).
            if mask & (BUTTON_PRESS | BUTTON_RELEASE) != 0
                && self.core_do_not_propagate(namespace, window, mask)?
            {
                return Ok(Vec::new());
            }
        }
        let Some(propagated_to) = propagated_to else {
            return Ok(Vec::new());
        };
        peers.sort_unstable();
        peers.dedup();
        let event = self.point_relative_to(tree_owner, surface_window, propagated_to, event)?;
        for peer in peers.iter().copied() {
            let route = XAuthorityClientInputEvent {
                client: peer,
                event,
                target_window: Some(propagated_to),
                xi_event_type: None,
                xi_event_window: None,
                xi_emulated_button_type: None,
                xi_emulated_button_window: None,
                xi_pointer_crossing_mask: 0,
                grab_crossing,
                grab_target: None,
                propagation_stop: None,
                pointer_left_for: None,
                delivery: None,
            };
            if let Err(error) = self.route_input(route) {
                tracing::warn!(
                    "sophia_x11_input_route status=peer_copy_rejected reason={error:?} client={} content=redacted",
                    peer.raw()
                );
            }
        }
        Ok(peers)
    }

    // Compatibility ingress already supplies X input rather than an Engine
    // packet. It must publish query state too, without running XKB twice.
    fn observe_direct_query_input(
        &self,
        route: &XAuthorityClientInputEvent,
    ) -> Result<(), XServerFrontendRouteError> {
        let source = {
            let surfaces = self.surfaces.lock()
                .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?;
            match route.event {
                XAuthorityInputEvent::Pointer(pointer) => surfaces.get(&pointer.surface).copied(),
                XAuthorityInputEvent::Key(_) => surfaces.values()
                    .find(|surface| surface.client == route.client).copied(),
            }
        };
        if let Some(source) = source {
            if let XAuthorityInputEvent::Pointer(pointer) = route.event {
                self.observe_routed_pointer(source, pointer.event_x, pointer.event_y)?;
            }
            self.input_authority.lock()
                .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?
                .observe_query_input(source.namespace, source.window, route.event);
        }
        Ok(())
    }

    fn route_is_frozen(
        &self,
        route: &AuthorityRoutedInput,
        namespace: NamespaceId,
    ) -> Result<bool, XServerFrontendRouteError> {
        let authority = self
            .input_authority
            .lock()
            .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?;
        Ok(match route.request.kind {
            InputEventKind::Key { .. } => authority.keyboard_frozen(namespace),
            InputEventKind::PointerMotion
            | InputEventKind::PointerButton { .. }
            | InputEventKind::PointerAxis { .. } => authority.pointer_frozen(namespace),
            // An announcement is never frozen: it is not delivered, so there
            // is nothing a grab could hold back.
            InputEventKind::DeviceAdded { .. } | InputEventKind::DeviceRemoved => false,
        })
    }

    /// Re-route what a grab had frozen.
    ///
    /// Each item is validated again here against the stamp it was given, not
    /// against whatever is current. A thaw is a second chance to execute, so
    /// it is also a second place a revoked revision could slip through.
    fn drain_thawed_input(
        &self,
        current_control_epoch: u64,
        gate: Option<&crate::ControlEpochGate>,
    ) -> Result<usize, XServerFrontendRouteError> {
        let queued = self
            .frozen_input
            .lock()
            .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?
            .len();
        let mut routed = 0usize;
        for _ in 0..queued {
            let deferred = self
                .frozen_input
                .lock()
                .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?
                .pop_front();
            let Some(deferred) = deferred else { break };
            let route = deferred.route;
            // Cancellation must consume its tombstone even while the grab
            // remains frozen; waiting for a thaw would leak queue credit.
            if !self.input_recovery.begin_routing(route.delivery) { continue; }
            let surface_namespace = self
                .surfaces
                .lock()
                .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?
                .get(&route.request.target_surface)
                .map(|surface| surface.namespace);
            let Some(namespace) = deferred.on_root.or(surface_namespace) else {
                tracing::warn!("sophia_x11_input_route status=rejected reason=deferred_target_gone client={} content=redacted", deferred.client.raw());
                self.send_input_delivery(
                    deferred.client,
                    route.delivery,
                    AuthorityInputDeliveryOutcome::RouteRejected,
                )?;
                continue;
            };
            if self.route_is_frozen(&route, namespace)? {
                self.frozen_input
                    .lock()
                    .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?
                    .push_back(XDeferredRoutedInput {
                        client: deferred.client,
                        control_epoch: deferred.control_epoch,
                        publication: deferred.publication,
                        route,
                        on_root: deferred.on_root,
                    });
            } else {
                let stamp = crate::ControlStamp {
                    control_epoch: deferred.control_epoch,
                    publication: deferred.publication,
                };
                let admitted = match gate {
                    Some(gate) => gate.admits(stamp).is_ok(),
                    None => deferred.control_epoch == current_control_epoch,
                };
                self.route_input_or_root(route, deferred.on_root, stamp, admitted)?;
                routed = routed.saturating_add(1);
            }
        }
        Ok(routed)
    }
}

#[cfg(unix)]
impl XServerFrontendRouteRegistry {
    /// The window a button event propagates to, from the source window up
    /// to the first any client selected it on or whose do-not-propagate
    /// mask stops it; None when neither is found (t220).
    /// The source window when it lies under the surface the event is for;
    /// None when it is stale (unmapped or destroyed under the pointer, or
    /// the last window of another surface), so the walk starts at the
    /// surface as it did before.
    fn source_under_surface(
        &self,
        owner: AuthorityClientId,
        source_window: Option<XResourceId>,
        surface_window: XResourceId,
    ) -> Result<Option<XResourceId>, XServerFrontendRouteError> {
        let Some(source) = source_window else {
            return Ok(None);
        };
        Ok(self
            .window_ancestry(owner, source)?
            .contains(&surface_window)
            .then_some(source))
    }

    pub(crate) fn pointer_propagation_stop(
        &self,
        namespace: NamespaceId,
        owner: AuthorityClientId,
        source_window: XResourceId,
        surface_window: XResourceId,
        mask: u32,
    ) -> Result<Option<XResourceId>, XServerFrontendRouteError> {
        let start = self
            .source_under_surface(owner, Some(source_window), surface_window)?
            .unwrap_or(surface_window);
        for window in self.window_ancestry(owner, start)? {
            // A do-not-propagate mask with no selector on the window is a
            // stop as well: nobody has a selection there or nearer, so no
            // writer delivers.
            if !self.core_event_subscribers(namespace, window, mask)?.is_empty()
                || self.core_do_not_propagate(namespace, window, mask)?
            {
                return Ok(Some(window));
            }
        }
        Ok(None)
    }
}
