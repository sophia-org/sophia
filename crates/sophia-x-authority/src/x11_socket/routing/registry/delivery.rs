/// The exact connection a protocol delivery could not be queued for.
///
/// MINTED ONLY BY THE ROUTE THAT FAILED, from the identity it captured with
/// the endpoint it used. A caller holding one can end THAT connection; it
/// cannot end whoever holds the number by the time it acts. It carries no
/// other capability and settles nothing.
#[cfg(unix)]
pub(crate) struct XServerFrontendStalledRecipient {
    client: AuthorityClientId,
    occupant: Arc<std::sync::OnceLock<PrivateAppliedClientState>>,
}

#[cfg(unix)]
impl XServerFrontendStalledRecipient {
    pub(crate) fn client(&self) -> AuthorityClientId {
        self.client
    }
}

/// Why a delivery to a watcher did not happen.
#[cfg(unix)]
pub(crate) enum XServerFrontendWatcherRefusal {
    /// It stopped draining. Ending it goes through this value, not the
    /// number.
    Stalled(XServerFrontendStalledRecipient),
    /// Anything else the route reported.
    Route(XServerFrontendRouteError),
}

impl XServerFrontendRouteRegistry {
    fn advance_input_control_epoch(&self) -> Result<usize, XServerFrontendRouteError> {
        self.input_authority
            .lock()
            .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?
            .advance_security_epoch();
        self.pointer_state.lock()
            .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?.clear();
        let drained = {
            let mut frozen = self
                .frozen_input
                .lock()
                .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?;
            std::mem::take(&mut *frozen)
        };
        let count = drained.len();
        for deferred in drained {
            self.send_input_delivery(
                deferred.client,
                deferred.route.delivery,
                AuthorityInputDeliveryOutcome::EpochRevoked,
            )?;
        }
        Ok(count)
    }

    /// Clear everything an X security epoch revokes, in ranked order.
    ///
    /// This is the privileged control path, not input execution. A transition
    /// cancels reservations and revokes grants, so running it through the
    /// execution transaction would demand the very authority the transition is
    /// in the middle of withdrawing, and the cleanup that has to outlive a
    /// grant would deadlock against its own revocation. The caller holds the
    /// common guard; this takes the later-ranked X guards beneath it.
    ///
    /// The order is pointer state, then frozen input, then the input
    /// authority. That is not arbitrary: client teardown already co-holds
    /// pointer state and then the input authority, so taking them the other
    /// way round here would be a reverse nesting against a live caller.
    ///
    /// The three are held together rather than taken and dropped one at a
    /// time, so no observer sees grabs cleared while pointer state still
    /// describes the revision being replaced.
    ///
    /// Nothing is delivered from in here. The frozen queue is handed back so
    /// its receipts can be sent once every guard is released, because a
    /// transition must not wait on anything while it holds them.
    fn clear_revoked_x_populations(
        &self,
    ) -> Result<VecDeque<XDeferredRoutedInput>, XServerFrontendRouteError> {
        let mut pointer_state = self
            .pointer_state
            .lock()
            .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?;
        let mut frozen_input = self
            .frozen_input
            .lock()
            .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?;
        let mut input_authority = self
            .input_authority
            .lock()
            .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?;

        pointer_state.clear();
        let drained = std::mem::take(&mut *frozen_input);
        input_authority.advance_security_epoch();

        Ok(drained)
    }

    /// Send the receipts a cleared transition owes, after its guards are gone.
    fn report_revoked_input(
        &self,
        drained: VecDeque<XDeferredRoutedInput>,
    ) -> Result<usize, XServerFrontendRouteError> {
        let count = drained.len();
        for deferred in drained {
            self.send_input_delivery(
                deferred.client,
                deferred.route.delivery,
                AuthorityInputDeliveryOutcome::EpochRevoked,
            )?;
        }
        Ok(count)
    }

    /// Route an event whose admission has already been decided.
    ///
    /// The decision is a parameter because comparing two epochs is only how it
    /// is reached without a coordinator. With one, admission also depends on
    /// the publication and on whether a transition is in flight, none of which
    /// a single equality can express.
    fn route_engine_input_admitted(
        &self,
        route: AuthorityRoutedInput,
        stamp: crate::ControlStamp,
        admitted: bool,
    ) -> Result<(), XServerFrontendRouteError> {
        // Reserve before routing or grab mutation. An unused reservation is
        // returned on every early refusal and on routes producing no update.
        let mut notification = if admitted && route.route_lease.is_some() {
            self.route_lease_updates.reserve()?
        } else {
            None
        };
        if !self.input_recovery.begin_routing(route.delivery) { return Ok(()); }
        // An event stamped with a closed epoch is one the session revoked
        // between routing and delivery, not one that failed to route.
        if !admitted {
            // Preserve the known target owner in the receipt without binding
            // it as the receiving client: grab routing never happened.
            let client = self.surfaces.lock()
                .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?
                .get(&route.request.target_surface).map_or(AuthorityClientId::from_raw(0), |route| route.client);
            self.send_input_delivery(client, route.delivery,
                AuthorityInputDeliveryOutcome::EpochRevoked)?;
            return Ok(());
        }
        // A pointer position for cursor resolution alone: no client hears of
        // it, no focus moves and no lease is taken.
        if let AuthorityRoutedInputMode::PointerCursorContext { generation } = route.mode {
            return self.set_pointer_cursor_context(&route.request, generation);
        }
        if route.mode == AuthorityRoutedInputMode::StateOnly {
            if let InputEventKind::Key { keycode, pressed } = route.request.kind {
                let mapped = self.xkb_worker.request(XkbWorkerCommand::Key {
                    seat: route.request.seat,
                    keycode,
                    pressed,
                    layout: route.seat_layout,
                })?;
                let surface = self.surfaces.lock()
                    .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?
                    .get(&route.request.target_surface).copied();
                if let (Some(surface), Some((_, _, modifiers))) = (surface, mapped) {
                    let mut authority = self.input_authority.lock()
                        .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?;
                    if !authority.keyboard_frozen(surface.namespace) {
                        authority.observe_query_modifiers(surface.namespace, modifiers);
                    }
                }
            }
            return Ok(());
        }
        self.refuse_reserved_chord(&route)?;
        let surface_route = self
            .surfaces
            .lock()
            .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?
            .get(&route.request.target_surface)
            .copied()
            ;
        let Some(surface_route) = surface_route else {
            return self.send_input_delivery(AuthorityClientId::from_raw(0), route.delivery,
                AuthorityInputDeliveryOutcome::TargetGone);
        };
        self.observe_pointer_cursor_route(&route.request, route.origin)?;
        if self.route_is_frozen(&route, surface_route.namespace)? {
            let mut frozen = self
                .frozen_input
                .lock()
                .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?;
            if frozen.len() >= self.per_client_input_capacity.get() {
                drop(frozen);
                tracing::warn!("sophia_x11_input_route status=rejected reason=frozen_queue_full client={} content=redacted", surface_route.client.raw());
                self.send_input_delivery(
                    surface_route.client,
                    route.delivery,
                    AuthorityInputDeliveryOutcome::RouteRejected,
                )?;
                return Err(XServerFrontendRouteError::ClientQueueFull {
                    client: surface_route.client,
                });
            }
            frozen.push_back(XDeferredRoutedInput {
                publication: stamp.publication,
                client: surface_route.client,
                control_epoch: stamp.control_epoch,
                route,
                on_root: None,
            });
            return Ok(());
        }
        if matches!(
            route.request.kind,
            InputEventKind::PointerMotion
                | InputEventKind::PointerButton { .. }
                | InputEventKind::PointerAxis { .. }
        ) {
            if let Ok(mut memory) = self.last_pointer_route.lock() {
                memory.insert(surface_route.namespace, XPointerRouteMemory::of(&route.request));
            }
            self.seat_pointer_in(&route, Some(surface_route.namespace))?;
            let at = route.request.local_position;
            self.observe_routed_pointer(
                surface_route,
                clamp_input_coordinate(at.x),
                clamp_input_coordinate(at.y),
            )?;
        }
        let mut client = surface_route.client;
        let mut button_lease_update = None;
        let mut ended_lease = None;
        let mut grab_crossing: Option<crate::XPointerGrabCrossing> = None;
        let mut fan_out_confined;
        let mut grab_target: Option<crate::XPointerGrabTarget> = None;
        let mut propagation_stop: Option<XResourceId> = None;
        let mut source_window: Option<XResourceId> = None;
        // Engine already selected the committed target surface. Preserve its
        // owning window as the start of core propagation; X grabs may replace
        // it below, but event-mask update order must never choose the target.
        let mut target_window = Some(surface_route.window);
        let mut pointers = self
            .pointer_state
            .lock()
            .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?;
        // The release that the client has had already is nobody's, in whatever
        // namespace the pointer is by now (t488).
        if let InputEventKind::PointerButton { button, pressed } = route.request.kind
            && let Some(physical) = crate::XCorePointerMapper::peek_evdev_button(button)
        {
            let ended = pointers
                .iter_mut()
                .filter(|((_, seat), _)| *seat == route.request.seat)
                .fold(false, |ended, (_, pointer)| pointer.take_early_end(physical) | ended);
            if ended && !pressed {
                drop(pointers);
                return self.send_input_delivery(client, route.delivery, AuthorityInputDeliveryOutcome::Flushed);
            }
        }
        let pointer = pointers
            .entry((surface_route.namespace, route.request.seat))
            .or_insert_with(crate::XCorePointerMapper::new);
        let time_msec = u32::try_from(route.request.time_msec).unwrap_or(u32::MAX);
        let event = match route.request.kind {
            InputEventKind::Key { .. } => {
                let XKeyboardRouteResolution::Routed(resolved) = resolve_x_keyboard_input(
                    &route,
                    surface_route,
                    &self.input_authority,
                    &self.xkb_worker,
                    pointer.state(),
                    time_msec,
                    |window| self.window_ancestors(window),
                )?
                else {
                    tracing::warn!("sophia_x11_input_route status=rejected reason=keyboard_mapping client={} content=redacted", client.raw());
                    return self.send_input_delivery(
                        client,
                        route.delivery,
                        AuthorityInputDeliveryOutcome::RouteRejected,
                    );
                };
                client = resolved.client;
                target_window = resolved.target_window;
                grab_target = resolved.grab_target;
                propagation_stop = resolved.kept_in;
                // Asked before the release ended a passive grab (t467).
                fan_out_confined = grab_target.is_some();
                resolved.event
            }
            InputEventKind::PointerMotion => {
                let (pointer_grab_before, implicit) = {
                    let authority = self
                        .input_authority
                        .lock()
                        .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?;
                    fan_out_confined = authority.pointer_grab_confines(surface_route.namespace);
                    (
                        authority.pointer_grab(surface_route.namespace),
                        authority.pointer_grab_is_implicit(surface_route.namespace),
                    )
                };
                if let Some(grab) = pointer_grab_before {
                    client = AuthorityClientId::from_raw(grab.owner);
                    // The surface's own client keeps the surface as the
                    // writer's base under its implicit grab; the grab
                    // window itself travels as the grab target (t158).
                    target_window = Some(
                        if (grab.owner_events || implicit) && client == surface_route.client {
                            surface_route.window
                        } else {
                            grab.window
                        },
                    );
                    // A grab that confines delivers by its own rule: the
                    // grab window, relative to it, when owner events are
                    // off or nothing of the client's selected the event.
                    if fan_out_confined {
                        grab_target = Some(grab.target());
                    }
                }
                // A grab's activation or end replayed the pointer with the
                // crossing it owes: every selecting client is told, grab or
                // no grab, as the reference's DoEnterLeaveEvents does.
                if let Some(crossing) = self
                    .pending_grab_crossing
                    .lock()
                    .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?
                    .remove(&surface_route.namespace)
                {
                    grab_crossing = Some(crossing);
                    fan_out_confined = false;
                }
                XAuthorityInputEvent::Pointer(XAuthorityPointerEvent {
                    kind: XAuthorityPointerEventKind::Motion,
                    surface: route.request.target_surface,
                    root_x: clamp_input_coordinate(route.request.global_position.x),
                    root_y: clamp_input_coordinate(route.request.global_position.y),
                    event_x: clamp_input_coordinate(route.request.local_position.x),
                    event_y: clamp_input_coordinate(route.request.local_position.y),
                    state: self
                        .xkb_worker
                        .request(XkbWorkerCommand::Modifiers {
                            seat: route.request.seat,
                        })?
                        .map_or(0, |(_, state, _)| state)
                        | pointer.state(),
                    time_msec,
                })
            }
            InputEventKind::PointerButton { button, pressed } => {
                let (pointer_grab_before, implicit) = {
                    let authority = self
                        .input_authority
                        .lock()
                        .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?;
                    fan_out_confined = authority.pointer_grab_confines(surface_route.namespace);
                    (
                        authority.pointer_grab(surface_route.namespace),
                        authority.pointer_grab_is_implicit(surface_route.namespace),
                    )
                };
                // Its release may end a lease that it does not name.
                if !pressed && implicit && notification.is_none()
                    && pointer_grab_before.is_some_and(|grab| grab.route_lease.is_some())
                {
                    notification = self.route_lease_updates.reserve()?;
                }
                if let Some(grab) = pointer_grab_before {
                    client = AuthorityClientId::from_raw(grab.owner);
                    // The surface's own client keeps the surface as the
                    // writer's base under its implicit grab; the grab
                    // window itself travels as the grab target (t158).
                    target_window = Some(
                        if (grab.owner_events || implicit) && client == surface_route.client {
                            surface_route.window
                        } else {
                            grab.window
                        },
                    );
                    // A grab that confines delivers by its own rule: the
                    // grab window, relative to it, when owner events are
                    // off or nothing of the client's selected the event.
                    if fan_out_confined {
                        grab_target = Some(grab.target());
                    }
                }
                // Under the client's button mapping (t166): the physical
                // button is what is held, the logical one what is delivered,
                // and a disabled one is held and delivered to nobody.
                let mapping = self
                    .input_authority
                    .lock()
                    .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?
                    .pointer_mapping(surface_route.namespace);
                let mapped = pointer.map_evdev_button_mapped(mapping, button, pressed);
                // A press that no client gets takes no grab. Session must hear
                // that, or its lease keeps the seat (t520).
                // shortcut: if it followed a finished click while another button
                // is held, Session has no lease until the next press; restore the
                // click's lease there if a client is seen to need it.
                if pressed
                    && mapped.is_none_or(|mapped| mapped.logical.is_none())
                    && let Some(identity) = route.route_lease
                    && let Ok(senders) = self.client_senders(surface_route.client)
                    && let Some(admission) = senders.admission
                    && let Some(notification) = notification.take()
                {
                    notification.commit(AuthorityRouteLeaseUpdate {
                        identity,
                        target_surface: route.request.target_surface,
                        admission,
                        kind: AuthorityRouteLeaseUpdateKind::Rejected,
                    })?;
                }
                let Some(mapped) = mapped else {
                    tracing::warn!("sophia_x11_input_route status=rejected reason=button_mapping client={} content=redacted", client.raw());
                    return self.send_input_delivery(
                        client,
                        route.delivery,
                        AuthorityInputDeliveryOutcome::RouteRejected,
                    );
                };
                self.input_authority.lock().map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?
                    .observe_routed_button(surface_route.namespace, mapped.physical, pressed,
                        (route.origin == AuthorityRoutedInputOrigin::Physical).then_some(surface_route.client.raw()));
                let Some(button) = mapped.logical else {
                    // Consumed, not a fault: the button is held physically and
                    // no client is owed it.
                    return self.send_input_delivery(
                        client,
                        route.delivery,
                        AuthorityInputDeliveryOutcome::Flushed,
                    );
                };
                let state = mapped.state_before;
                if pressed {
                    // The source window's ancestry, root down, for the
                    // passive grab search. Read and walked before the
                    // authority is held.
                    let pointer_window = self
                        .input_authority
                        .lock()
                        .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?
                        .pointer_window(surface_route.namespace)
                        .unwrap_or(surface_route.window);
                    let mut ancestry = self.window_ancestry(surface_route.client, pointer_window)?;
                    ancestry.reverse();
                    // The implicit grab belongs to the client the press is
                    // delivered to: at the first window up from the source
                    // with a ButtonPress selection, the last client the
                    // reference would try, the oldest other than the
                    // surface's own; its selection there is the grab's mask
                    // and OwnerGrabButton its owner_events. A press nobody
                    // selected activates no grab in the reference; here the
                    // surface's own client holds one for the route lease's
                    // custody, undelivered, which confines nothing (t230).
                    let mut implicit = None;
                    for window in ancestry.iter().rev() {
                        let subscribers = self.core_event_subscribers(surface_route.namespace, *window, 1 << 2)?;
                        if subscribers.is_empty() {
                            // The window's do-not-propagate mask ends the
                            // search: the press is delivered to nobody.
                            if self.core_do_not_propagate(surface_route.namespace, *window, 1 << 2)? {
                                break;
                            }
                            continue;
                        }
                        let delivered_to = subscribers
                            .iter()
                            .copied()
                            .filter(|candidate| *candidate != surface_route.client)
                            .min()
                            .unwrap_or(surface_route.client);
                        let mask = self.core_event_mask(delivered_to, *window)?;
                        // The grab window is the window the press was
                        // delivered to, for the surface's own client as for
                        // a peer, and OwnerGrabButton its owner events: the
                        // writer reports to it under the grab (t158).
                        implicit = Some(crate::XActiveInputGrab {
                            owner: delivered_to.raw(),
                            window: *window,
                            owner_events: mask & (1 << 24) != 0,
                            pointer_mode: 1,
                            keyboard_mode: 1,
                            event_mask: u16::try_from(mask & 0xffff).unwrap_or(u16::MAX),
                            xi_event_mask: [0; 8],
                            xi_event_mask_words: 0,
                            route_lease: route.route_lease,
                        });
                        break;
                    }
                    let mut authority = self
                        .input_authority
                        .lock()
                        .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?;
                    let running = authority.pointer_grab(surface_route.namespace);
                    // Another button kept the automatic grab: Session gave this
                    // press the lease that holds the seat now.
                    if let Some(grab) = running
                        && authority.pointer_grab_is_implicit(surface_route.namespace)
                        && let Some(next) = route.route_lease.filter(|next| grab.route_lease != Some(*next))
                    {
                        let _ = authority.set_pointer_route_lease(surface_route.namespace, grab.owner, next);
                        button_lease_update = Some(AuthorityRouteLeaseUpdateKind::Confirmed);
                    }
                    if running.is_none() {
                        button_lease_update = Some(AuthorityRouteLeaseUpdateKind::Confirmed);
                    }
                    let delivered = implicit.is_some();
                    let implicit = implicit.unwrap_or(crate::XActiveInputGrab {
                        owner: surface_route.client.raw(),
                        window: surface_route.window,
                        owner_events: true,
                        pointer_mode: 1,
                        keyboard_mode: 1,
                        event_mask: u16::MAX,
                        xi_event_mask: [0; 8],
                        xi_event_mask_words: 0,
                        route_lease: route.route_lease,
                    });
                    let grab = authority.activate_button_within(
                        surface_route.namespace,
                        button,
                        state & 0xff,
                        implicit,
                        delivered,
                        &ancestry,
                    );
                    // A passive grab on another window than the pointer's
                    // warps the pointer there, as far as the crossing
                    // events tell it (NotifyGrab).
                    if authority.explicit_pointer_grab(surface_route.namespace).is_some()
                        && grab.window != pointer_window
                    {
                        grab_crossing = Some(crate::XPointerGrabCrossing { window: grab.window, mode: 1 });
                    }
                    client = AuthorityClientId::from_raw(grab.owner);
                    let implicit_now = authority.pointer_grab_is_implicit(surface_route.namespace);
                    target_window = Some(
                        if (grab.owner_events || implicit_now) && client == surface_route.client {
                            surface_route.window
                        } else {
                            grab.window
                        },
                    );
                } else {
                    let mut authority = self
                        .input_authority
                        .lock()
                        .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?;
                    let pointer_window = authority.pointer_window(surface_route.namespace);
                    match authority.release_button(surface_route.namespace, button, pointer.state() == 0) {
                        // Session names a lease only with its initiating
                        // button, and any button may be the last.
                        Some((ended, true)) => ended_lease = ended.route_lease,
                        Some((ended, false))
                            if pointer_window.is_some_and(|window| ended.window != window) =>
                        {
                            grab_crossing = Some(crate::XPointerGrabCrossing { window: ended.window, mode: 2 });
                        }
                        _ => {}
                    }
                    if authority.pointer_grab(surface_route.namespace).is_none() {
                        button_lease_update = Some(AuthorityRouteLeaseUpdateKind::Released);
                    }
                }
                // One propagation for every recipient of a button event: it
                // happened in the pointer window recorded above, and
                // the registry decides from there up where any client
                // selected it (t220). A grab that took the writer's base
                // from the surface decides delivery by its own rule; a
                // motion keeps each writer's walk, as the pointer window
                // it changes is resolved after it is routed.
                if target_window == Some(surface_route.window) {
                    let source = self
                        .input_authority
                        .lock()
                        .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?
                        .pointer_window(surface_route.namespace)
                        .unwrap_or(surface_route.window);
                    source_window = Some(source);
                    propagation_stop = self.pointer_propagation_stop(
                        surface_route.namespace,
                        surface_route.client,
                        source,
                        surface_route.window,
                        if pressed { 1 << 2 } else { 1 << 3 },
                    )?;
                }
                XAuthorityInputEvent::Pointer(XAuthorityPointerEvent {
                    kind: XAuthorityPointerEventKind::Button { button, pressed },
                    surface: route.request.target_surface,
                    root_x: clamp_input_coordinate(route.request.global_position.x),
                    root_y: clamp_input_coordinate(route.request.global_position.y),
                    event_x: clamp_input_coordinate(route.request.local_position.x),
                    event_y: clamp_input_coordinate(route.request.local_position.y),
                    state: self
                        .xkb_worker
                        .request(XkbWorkerCommand::Modifiers {
                            seat: route.request.seat,
                        })?
                        .map_or(0, |(_, state, _)| state)
                        | state,
                    time_msec,
                })
            }
            InputEventKind::PointerAxis {
                horizontal_v120,
                vertical_v120,
            } => {
                let (pointer_grab_before, implicit) = {
                    let authority = self
                        .input_authority
                        .lock()
                        .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?;
                    fan_out_confined = authority.pointer_grab_confines(surface_route.namespace);
                    (
                        authority.pointer_grab(surface_route.namespace),
                        authority.pointer_grab_is_implicit(surface_route.namespace),
                    )
                };
                if let Some(grab) = pointer_grab_before {
                    client = AuthorityClientId::from_raw(grab.owner);
                    // The surface's own client keeps the surface as the
                    // writer's base under its implicit grab; the grab
                    // window itself travels as the grab target (t158).
                    target_window = Some(
                        if (grab.owner_events || implicit) && client == surface_route.client {
                            surface_route.window
                        } else {
                            grab.window
                        },
                    );
                    // A grab that confines delivers by its own rule: the
                    // grab window, relative to it, when owner events are
                    // off or nothing of the client's selected the event.
                    if fan_out_confined {
                        grab_target = Some(grab.target());
                    }
                }
                let Some(axis) = pointer.map_axis(horizontal_v120, vertical_v120) else {
                    tracing::warn!("sophia_x11_input_route status=rejected reason=axis_mapping client={} content=redacted", client.raw());
                    return self.send_input_delivery(
                        client,
                        route.delivery,
                        AuthorityInputDeliveryOutcome::RouteRejected,
                    );
                };
                let state = self
                    .xkb_worker
                    .request(XkbWorkerCommand::Modifiers {
                        seat: route.request.seat,
                    })?
                    .map_or(0, |(_, state, _)| state)
                    | pointer.state();
                let release_state = state | pointer.axis_release_state(axis.button);
                let pointer_event = |pressed| {
                    XAuthorityInputEvent::Pointer(XAuthorityPointerEvent {
                        kind: XAuthorityPointerEventKind::Axis {
                            button: axis.button,
                            pressed,
                            horizontal_position_v120: pressed
                                .then_some(axis.horizontal_position_v120)
                                .flatten(),
                            vertical_position_v120: pressed
                                .then_some(axis.vertical_position_v120)
                                .flatten(),
                        },
                        surface: route.request.target_surface,
                        root_x: clamp_input_coordinate(route.request.global_position.x),
                        root_y: clamp_input_coordinate(route.request.global_position.y),
                        event_x: clamp_input_coordinate(route.request.local_position.x),
                        event_y: clamp_input_coordinate(route.request.local_position.y),
                        state: if pressed { state } else { release_state },
                        time_msec,
                    })
                };
                drop(pointers);
                if let Err(error) = self.route_resolved_input(
                    surface_route.namespace,
                    client,
                    surface_route.window,
                    target_window,
                    pointer_event(true),
                    None,
                    None,
                    grab_target,
                    None,
                ) {
                    self.send_input_delivery(
                        client,
                        route.delivery,
                        AuthorityInputDeliveryOutcome::RouteRejected,
                    )?;
                    return Err(error);
                }
                return self.route_resolved_input(
                    surface_route.namespace,
                    client,
                    surface_route.window,
                    target_window,
                    pointer_event(false),
                    route.delivery,
                    None,
                    grab_target,
                    None,
                );
            }
            // A device announcement is consumed on the session's physical
            // turn and never routed. One that reaches a client route is
            // rejected the way an unmappable button is, so the sender hears
            // that nothing was delivered.
            InputEventKind::DeviceAdded { .. } | InputEventKind::DeviceRemoved => {
                tracing::warn!("sophia_x11_input_route status=rejected reason=device_announcement client={} content=redacted", client.raw());
                return self.send_input_delivery(
                    client,
                    route.delivery,
                    AuthorityInputDeliveryOutcome::RouteRejected,
                );
            }
        };
        drop(pointers);
        let lease_update = ended_lease.or(route.route_lease).and_then(|identity| {
            let kind = button_lease_update?;
            let admission = self.client_senders(client).ok()?.admission?;
            Some((identity, kind, admission))
        });
        // The peers' copies are queued before the recipient's own: an
        // injector's return waits for the recipient's writer alone, and a
        // peer whose barrier is read after that return must find its copy
        // already queued for its own writer's drain to order it (t229).
        let peers = self.route_to_selecting_peers(
            surface_route.namespace,
            client,
            surface_route.window,
            target_window,
            event,
            fan_out_confined,
            grab_crossing,
            source_window,
            surface_route.client,
        );
        let told = peers.and_then(|mut told| {
            told.push(client);
            self.route_pointer_departure(surface_route, event, fan_out_confined, &told)
        });
        if let Err(error) = told {
            tracing::warn!("sophia_x11_input_route status=peer_fanout_failed reason={error:?} content=redacted");
        }
        let result = self.route_resolved_input(
            surface_route.namespace,
            client,
            surface_route.window,
            target_window,
            event,
            route.delivery,
            grab_crossing,
            grab_target,
            propagation_stop,
        );
        if let Some((identity, kind, admission)) = lease_update {
            let reported_kind = if result.is_ok() {
                kind
            } else {
                if kind == AuthorityRouteLeaseUpdateKind::Confirmed {
                    self.input_authority
                        .lock()
                        .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?
                        .ungrab_pointer(surface_route.namespace, client.raw());
                }
                AuthorityRouteLeaseUpdateKind::Rejected
            };
            if let Some(notification) = notification {
                notification.commit(AuthorityRouteLeaseUpdate {
                    identity,
                    target_surface: route.request.target_surface,
                    admission,
                    kind: reported_kind,
                })?;
            }
        }
        result
    }

    fn route_protocol(
        &self,
        client: AuthorityClientId,
        event: XClientEvent,
    ) -> Result<(), XServerFrontendRouteError> {
        self.route_protocol_to_watcher(client, event)
            .map_err(|refusal| match refusal {
                XServerFrontendWatcherRefusal::Stalled(stalled) => {
                    XServerFrontendRouteError::ClientQueueFull {
                        client: stalled.client,
                    }
                }
                XServerFrontendWatcherRefusal::Route(error) => error,
            })
    }

    /// `route_protocol` with the recipient's failure kept to the recipient
    /// (t090). A connection that cannot take what it is owed is ended --
    /// exactly, by the identity this route captured, never whoever holds
    /// the number next -- and one that has already gone owes nobody
    /// anything. Neither is the sender's failure, and neither is dropped
    /// quietly for a client that stays connected: the ended one reads EOF,
    /// as a departed peer does. Poisoned shared state and every other
    /// refusal stay the caller's error. Every peer delivery of the socket
    /// layer and the Present routes go through this; the XFixes watcher path
    /// adds its own row removal on top.
    pub(crate) fn route_protocol_contained(
        &self,
        client: AuthorityClientId,
        event: XClientEvent,
    ) -> Result<(), XServerFrontendRouteError> {
        match self.route_protocol_to_watcher(client, event) {
            Ok(()) => Ok(()),
            Err(XServerFrontendWatcherRefusal::Stalled(stalled)) => {
                self.end_stalled_recipient(stalled)
            }
            Err(XServerFrontendWatcherRefusal::Route(error)) => Err(error),
        }
    }

    /// Ends the exact connection a delivery could not be queued for. Its
    /// own thread then runs its own teardown, retiring its subscriptions and
    /// resources as any departure does.
    pub(crate) fn end_stalled_recipient(
        &self,
        stalled: XServerFrontendStalledRecipient,
    ) -> Result<(), XServerFrontendRouteError> {
        let client = stalled.client;
        let ended = self.input_recovery.disconnect_exact(
            stalled.client,
            &stalled.occupant,
            crate::AuthorityInputDeliveryOutcome::ClientDisconnected,
            None,
        )?;
        tracing::warn!(
            "sophia_x11_route status=ended cause=saturated_recipient client={} ended={ended}",
            client.raw()
        );
        Ok(())
    }

    /// As `route_protocol`, but a recipient that has stopped draining is named
    /// exactly.
    ///
    /// THE NUMBER IN A `ClientQueueFull` IS NOT ENOUGH TO ACT ON. The caller
    /// that ends a stalled watcher does so after this returns, and by then the
    /// number can belong to a successor. What comes back here is the identity
    /// this route captured with the sender it used, so the ending reaches the
    /// connection that stalled and not whoever holds its number next.
    fn route_protocol_to_watcher(
        &self,
        client: AuthorityClientId,
        event: XClientEvent,
    ) -> Result<(), XServerFrontendWatcherRefusal> {
        let (incarnation, sender) = match self.client_senders(client) {
            Ok(senders) => (senders.connection_state.clone(), senders.protocol),
            Err(XServerFrontendRouteError::UnknownClient { .. }) => {
                crate::evidence::present_event(client, None, "peer_gone", event);
                return Ok(());
            }
            Err(error) => return Err(XServerFrontendWatcherRefusal::Route(error)),
        };
        let result = self.route_to_client(client, &incarnation, sender, event);
        let status = match &result {
            Ok(()) => "queued",
            Err(
                XServerFrontendRouteError::UnknownClient { .. }
                | XServerFrontendRouteError::ClientQueueDisconnected { .. },
            ) => "peer_gone",
            Err(_) => "queue_failed",
        };
        crate::evidence::present_event(client, None, status, event);
        match result {
            Ok(()) => Ok(()),
            Err(
                XServerFrontendRouteError::UnknownClient { .. }
                | XServerFrontendRouteError::ClientQueueDisconnected { .. },
            ) => Ok(()),
            Err(XServerFrontendRouteError::ClientQueueFull { .. }) => {
                Err(XServerFrontendWatcherRefusal::Stalled(
                    XServerFrontendStalledRecipient {
                        client,
                        occupant: incarnation,
                    },
                ))
            }
            Err(error) => Err(XServerFrontendWatcherRefusal::Route(error)),
        }
    }

    fn client_senders(
        &self,
        client: AuthorityClientId,
    ) -> Result<XServerFrontendClientRouteSenders, XServerFrontendRouteError> {
        self.clients
            .lock()
            .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?
            .get(&client)
            .cloned()
            .ok_or(XServerFrontendRouteError::UnknownClient { client })
    }

    /// THE REMOVAL IS THE SENDER'S CONNECTION'S, NOT THE NUMBER'S. A send can
    /// fail long after the connection that handed out this sender has gone,
    /// and by then the number may be somebody else's. Removing by number then
    /// would revoke a connection nothing was wrong with.
    fn route_to_client<T>(
        &self,
        client: AuthorityClientId,
        incarnation: &Arc<std::sync::OnceLock<PrivateAppliedClientState>>,
        sender: impl X11RouteSender<T>,
        value: T,
    ) -> Result<(), XServerFrontendRouteError> {
        match sender.try_route_send(value) {
            Ok(()) => Ok(()),
            Err(TrySendError::Full(_)) => {
                Err(XServerFrontendRouteError::ClientQueueFull { client })
            }
            Err(TrySendError::Disconnected(_)) => {
                self.remove_row_of(client, incarnation)?;
                Err(XServerFrontendRouteError::ClientQueueDisconnected { client })
            }
        }
    }

    /// Remove this number's row only while it is still this connection's.
    ///
    /// ASKED AND ACTED ON UNDER THE ONE ACQUISITION, so a successor published
    /// between a check and a removal is not the one removed.
    fn remove_row_of(
        &self,
        client: AuthorityClientId,
        incarnation: &Arc<std::sync::OnceLock<PrivateAppliedClientState>>,
    ) -> Result<bool, XServerFrontendRouteError> {
        let mut clients = self
            .clients
            .lock()
            .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?;
        let ours = clients
            .get(&client)
            .is_some_and(|row| Arc::ptr_eq(&row.connection_state, incarnation));
        if ours {
            clients.remove(&client);
        }
        Ok(ours)
    }

    fn registered_client_count(&self) -> usize {
        self.clients
            .lock()
            .map(|clients| clients.len())
            .unwrap_or(0)
    }

    fn send_input_delivery(
        &self,
        client: AuthorityClientId,
        delivery: Option<AuthorityInputDeliveryId>,
        outcome: AuthorityInputDeliveryOutcome,
    ) -> Result<(), XServerFrontendRouteError> {
        self.input_recovery.finish(client, delivery, outcome)
    }

}

#[cfg(unix)]
impl Drop for XServerFrontendClientRouteRegistration {
    /// STILL THE ONLY PRODUCTION TRIGGER, at the same point. What it runs is
    /// now decided rather than assumed.
    ///
    /// A REGISTRATION WITH NO PRIVATE SOURCE RUNS WHAT IT ALWAYS RAN: the
    /// public path, and a private connection that holds no place, have no
    /// registered start to close and nothing that could have been started,
    /// so the synchronous body runs here in the same order as before.
    ///
    /// A REGISTRATION WITH ONE DECIDES FIRST. Its startup admission is closed
    /// and an admitted start is told to stop before anything is waited for;
    /// the synchronous body runs only if that decision establishes that
    /// nothing was ever started. Otherwise the duty and the number stay with
    /// the custody's keeper, recorded as deferred, and this frame returns
    /// without touching the home, the gate, the place or the tables. Nothing
    /// here joins.
    fn drop(&mut self) {
        match self.ordered_custody.as_ref() {
            None => self.cleanup.run_synchronous_cleanup(),
            Some(registered) => self.destroy_registered(registered),
        }
    }
}
