// The client whose window the pointer left for a window of another client
// (t487). A writer makes the crossings of its own client, from the events that
// it is sent, and the event in the new window is not sent to this one.
// Included into `registry.rs`.

/// The namespaces that hold a seat's pointer.
#[cfg(unix)]
#[derive(Default)]
struct SeatPointer {
    /// Of the window that it is in.
    own: Option<NamespaceId>,
    /// Another, where synthetic input put it last.
    synthetic: Option<NamespaceId>,
}

#[cfg(unix)]
impl XServerFrontendRouteRegistry {
    /// `told` are the clients that are sent the event itself: their writers
    /// make their own crossings from it. Under a grab nothing is due, and the
    /// window stays on record until an event that no grab confines.
    fn route_pointer_departure(
        &self,
        surface: XServerFrontendSurfaceRoute,
        event: XAuthorityInputEvent,
        confined_by_grab: bool,
        told: &[AuthorityClientId],
    ) -> Result<(), XServerFrontendRouteError> {
        let XAuthorityInputEvent::Pointer(pointer) = event else {
            return Ok(());
        };
        if confined_by_grab {
            return Ok(());
        }
        let namespace = surface.namespace;
        let window = self
            .input_authority
            .lock()
            .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?
            .pointer_window(namespace)
            .unwrap_or(surface.window);
        let left = self
            .pointer_told
            .lock()
            .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?
            .insert(namespace, (surface, window));
        let Some((old, left)) = left.filter(|(old, _)| old.client != surface.client) else {
            return Ok(());
        };
        self.tell_of_departure(old, left, surface.window, pointer, told)
    }

    /// The same for a pointer that is now over no window of the namespace.
    fn route_pointer_to_root(
        &self,
        namespace: NamespaceId,
        event: XAuthorityInputEvent,
        told: &[AuthorityClientId],
    ) -> Result<(), XServerFrontendRouteError> {
        let left = self
            .pointer_told
            .lock()
            .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?
            .remove(&namespace);
        let (Some((old, left)), XAuthorityInputEvent::Pointer(pointer)) = (left, event) else {
            return Ok(());
        };
        let root = XResourceId::new(u64::from(X_SETUP_DEFAULT_ROOT), 1);
        self.tell_of_departure(old, left, root, pointer, told)
    }

    /// The seat's own pointer is in a window of namespace `now`, or in no X
    /// window. The namespace that it was in before is told once, as of a move
    /// to the bare root, at the last position that it knew: where the pointer
    /// went is not its business. So is one that synthetic input reached
    /// meanwhile, since the pointer is not there.
    fn seat_pointer_in(
        &self,
        route: &AuthorityRoutedInput,
        now: Option<NamespaceId>,
    ) -> Result<(), XServerFrontendRouteError> {
        let mut seats = self
            .seat_pointer
            .lock()
            .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?;
        let seat = seats.entry(route.request.seat).or_default();
        let mut gone = Vec::new();
        let mut leave = |from: &mut Option<NamespaceId>, to| {
            if let Some(namespace) = from.filter(|namespace| Some(*namespace) != to) {
                // shortcut: Session does not repeat a move to no X window, so one
                // that meets a grab here is lost. Its route leases send a grab's
                // events to the grab; repeat it if that ever changes.
                let Some(event) = self.pointer_to_bare_root(namespace)? else {
                    return Ok(());
                };
                gone.extend(event.map(|event| (namespace, event)));
            }
            *from = to;
            Ok(())
        };
        if route.origin == AuthorityRoutedInputOrigin::Physical {
            if seat.synthetic == now {
                seat.synthetic = None;
            }
            leave(&mut seat.synthetic, None)?;
            leave(&mut seat.own, now)?;
        } else if now.is_some() && now != seat.own {
            leave(&mut seat.synthetic, now)?;
        }
        drop(seats);
        for (namespace, event) in gone {
            // A replay would put the pointer back into the window that it left.
            self.last_pointer_route
                .lock()
                .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?
                .remove(&namespace);
            self.route_pointer_to_root(namespace, event, &[])?;
        }
        Ok(())
    }

    /// The motion that takes a namespace's pointer to the bare root, if it has
    /// one. `None` while a grab confines it.
    fn pointer_to_bare_root(
        &self,
        namespace: NamespaceId,
    ) -> Result<Option<Option<XAuthorityInputEvent>>, XServerFrontendRouteError> {
        let root = XResourceId::new(u64::from(X_SETUP_DEFAULT_ROOT), 1);
        let mut authority = self
            .input_authority
            .lock()
            .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?;
        if authority.pointer_grab_confines(namespace) {
            return Ok(None);
        }
        let query = authority.pointer_query_state(namespace);
        let event = query.position.map(|at| {
            XAuthorityInputEvent::Pointer(XAuthorityPointerEvent {
                kind: XAuthorityPointerEventKind::Motion,
                surface: crate::ROOT_POINTER_SURFACE,
                root_x: at.root_x,
                root_y: at.root_y,
                event_x: at.root_x,
                event_y: at.root_y,
                state: query.mask,
                time_msec: query.last_time_msec,
            })
        });
        if let Some(event) = event {
            authority.observe_query_input(namespace, root, event);
            authority.observe_pointer_window(namespace, root);
        }
        Ok(Some(event))
    }

    fn release_route_lease(
        &self,
        release: AuthorityRouteLeaseRelease,
    ) -> Result<(), XServerFrontendRouteError> {
        let notification = self.route_lease_updates.reserve()?;
        let client = self
            .clients
            .lock()
            .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?
            .iter()
            .find_map(|(client, route)| {
                (route.admission == Some(release.admission)).then_some(*client)
            });
        if let Some(client) = client {
            self.release_held_buttons(&release, client)?;
            self.input_authority
                .lock()
                .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?
                .ungrab_pointer(release.admission.namespace.id, client.raw());
        }
        let Some(notification) = notification else {
            return Ok(());
        };
        notification.commit(AuthorityRouteLeaseUpdate {
            identity: release.identity,
            target_surface: self
                .surfaces
                .lock()
                .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?
                .iter()
                .find_map(|(surface, route)| {
                    (route.admission == Some(release.admission)).then_some(*surface)
                })
                .unwrap_or(SurfaceId::INVALID),
            admission: release.admission,
            kind: AuthorityRouteLeaseUpdateKind::Released,
        })
    }

    /// Session ends a lease while a button is down, because the pointer went
    /// where the lease does not reach: the bar, the empty desktop, a native
    /// window, another namespace. The real release will not come here, so the
    /// client that holds the grab gets one for each button now (t488).
    ///
    /// The point is just outside the window that the pointer was last in, by
    /// its nearest edge, and the client hears first that the pointer left. At
    /// the last point inside, the release would click what is there.
    ///
    /// Only the implicit grab ends so. The holder of an explicit one may be
    /// the source of a drag, which would drop on the release: nothing changes
    /// for it. Without a grab or that window no client is owed a release, but
    /// the buttons are up all the same.
    fn release_held_buttons(
        &self,
        release: &AuthorityRouteLeaseRelease,
        client: AuthorityClientId,
    ) -> Result<(), XServerFrontendRouteError> {
        // The evdev codes of the buttons that a device can press.
        const BUTTONS: std::ops::RangeInclusive<u32> = 272..=276;
        let namespace = release.admission.namespace.id;
        let seat = release.identity.seat;
        let root = XResourceId::new(u64::from(X_SETUP_DEFAULT_ROOT), 1);
        let (grab, confines, mapping, query) = {
            let authority = self
                .input_authority
                .lock()
                .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?;
            let grab = authority.pointer_grab(namespace);
            // The buttons are those of another lease's grab.
            if authority.explicit_pointer_grab(namespace).is_some() || grab.is_some_and(|grab| {
                grab.route_lease
                    .map_or(grab.owner != client.raw(), |lease| {
                        // Or of an earlier press of the same run: the
                        // newest one has not been read here yet.
                        lease != release.identity
                            && (lease.seat != seat
                                || !(release.run_start..release.identity.frontend_sequence)
                                    .contains(&lease.frontend_sequence))
                    })
            }) {
                return Ok(());
            }
            (
                grab,
                authority.pointer_grab_confines(namespace),
                authority.pointer_mapping(namespace),
                authority.pointer_query_state(namespace),
            )
        };
        let last = self
            .last_pointer_route
            .lock()
            .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?
            .get(&namespace)
            .copied();
        let owed = match grab.zip(last) {
            Some((grab, last)) => self
                .surfaces
                .lock()
                .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?
                .get(&last.surface)
                .map(|surface| (grab, last, *surface)),
            None => None,
        };
        let (outside, (root_x, root_y)) = match owed {
            None => ((0, 0), query.position.map_or((0, 0), |at| (at.root_x, at.root_y))),
            Some((_, last, surface)) => {
                let inside = (clamp_input_coordinate(last.local.x), clamp_input_coordinate(last.local.y));
                let outside = match self.window_table(surface.client)? {
                    Some(selections) => selections
                        .lock()
                        .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?
                        .nearest_point_outside(surface.window, inside),
                    None => (-1, inside.1),
                };
                let shifted = |global: f64, inside: i16, outside: i16| {
                    clamp_input_coordinate(global + f64::from(outside) - f64::from(inside))
                };
                let root = (
                    shifted(last.global.x, inside.0, outside.0),
                    shifted(last.global.y, inside.1, outside.1),
                );
                (outside, root)
            }
        };
        let modifiers = self
            .xkb_worker
            .request(XkbWorkerCommand::Modifiers { seat })?
            .map_or(0, |(_, state, _)| state);
        for evdev in BUTTONS {
            let pointer = {
                let mut pointers = self
                    .pointer_state
                    .lock()
                    .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?;
                let Some(pointer) = pointers.get_mut(&(namespace, seat)).filter(|pointer| {
                    crate::XCorePointerMapper::peek_evdev_button(evdev)
                        .is_some_and(|physical| pointer.button_is_pressed(physical))
                }) else {
                    continue;
                };
                let Some(mapped) = pointer.map_evdev_button_mapped(mapping, evdev, false) else {
                    continue;
                };
                pointer.end_button_early(mapped.physical);
                let mut authority = self
                    .input_authority
                    .lock()
                    .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?;
                authority.observe_routed_button(namespace, mapped.physical, false, None);
                let Some(button) = mapped.logical else {
                    continue;
                };
                authority.release_button(namespace, button, pointer.state() == 0);
                let pointer = XAuthorityPointerEvent {
                    kind: XAuthorityPointerEventKind::Button { button, pressed: false },
                    surface: crate::ROOT_POINTER_SURFACE,
                    root_x,
                    root_y,
                    event_x: root_x,
                    event_y: root_y,
                    state: modifiers | mapped.state_before,
                    time_msec: query.last_time_msec,
                };
                authority.observe_query_input(namespace, root, XAuthorityInputEvent::Pointer(pointer));
                authority.observe_pointer_window(namespace, root);
                pointer
            };
            let Some((grab, last, surface)) = owed else {
                continue;
            };
            let holder = AuthorityClientId::from_raw(grab.owner);
            let route = XAuthorityClientInputEvent {
                client: holder,
                event: XAuthorityInputEvent::Pointer(XAuthorityPointerEvent {
                    surface: last.surface,
                    event_x: outside.0,
                    event_y: outside.1,
                    ..pointer
                }),
                target_window: Some(if holder == surface.client { surface.window } else { grab.window }),
                xi_event_type: None,
                xi_event_window: None,
                xi_emulated_button_type: None,
                xi_emulated_button_window: None,
                xi_pointer_crossing_mask: 0,
                grab_crossing: None,
                grab_target: confines.then(|| grab.target()),
                propagation_stop: None,
                pointer_left_for: Some(root),
                delivery: None,
            };
            if let Err(error) = self.route_input(route) {
                tracing::warn!(
                    "sophia_x11_input_route status=release_rejected reason={error:?} client={} content=redacted",
                    holder.raw()
                );
            }
        }
        Ok(())
    }

    /// Sends the move from `left` to `to` to the clients that selected a
    /// crossing on its way and are not among `told`.
    fn tell_of_departure(
        &self,
        old: XServerFrontendSurfaceRoute,
        left: XResourceId,
        to: XResourceId,
        pointer: XAuthorityPointerEvent,
        told: &[AuthorityClientId],
    ) -> Result<(), XServerFrontendRouteError> {
        const ENTER_WINDOW: u32 = 1 << 4;
        const LEAVE_WINDOW: u32 = 1 << 5;
        const XI_ENTER: u16 = 7;
        const XI_LEAVE: u16 = 8;
        let namespace = old.namespace;
        // The root is above every window, so the pointer never leaves it. It
        // enters the root itself where no window is under it.
        let root = XResourceId::new(u64::from(X_SETUP_DEFAULT_ROOT), 1);
        let mut path = self.window_ancestry(old.client, left)?;
        path.retain(|window| *window != root);
        let mut crossed = path
            .into_iter()
            .map(|window| (window, LEAVE_WINDOW, XI_LEAVE))
            .collect::<Vec<_>>();
        if to == root {
            crossed.push((root, ENTER_WINDOW, XI_ENTER));
        }
        let mut leavers = Vec::new();
        for (window, mask, _) in &crossed {
            leavers.extend(self.core_event_subscribers(namespace, *window, *mask)?);
        }
        {
            let authority = self
                .input_authority
                .lock()
                .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?;
            for (window, _, xi) in &crossed {
                let selectors = authority.xi_pointer_selectors(namespace, *window, *xi);
                leavers.extend(selectors.into_iter().map(AuthorityClientId::from_raw));
            }
        }
        leavers.sort_unstable();
        leavers.dedup();
        leavers.retain(|client| !told.contains(client));
        for client in leavers {
            let route = XAuthorityClientInputEvent {
                client,
                event: XAuthorityInputEvent::Pointer(XAuthorityPointerEvent {
                    kind: XAuthorityPointerEventKind::Motion,
                    ..pointer
                }),
                target_window: None,
                xi_event_type: None,
                xi_event_window: None,
                xi_emulated_button_type: None,
                xi_emulated_button_window: None,
                xi_pointer_crossing_mask: 0,
                grab_crossing: None,
                grab_target: None,
                propagation_stop: None,
                pointer_left_for: Some(to),
                delivery: None,
            };
            if let Err(error) = self.route_input(route) {
                tracing::warn!(
                    "sophia_x11_input_route status=leave_rejected reason={error:?} client={} content=redacted",
                    client.raw()
                );
            }
        }
        Ok(())
    }
}
