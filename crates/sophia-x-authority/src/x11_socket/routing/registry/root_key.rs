// A key with the focus on the root and the pointer over no window, and a motion
// onto the root (t464).
// Included into `registry.rs`.

#[cfg(unix)]
impl XServerFrontendRouteRegistry {
    fn refuse_reserved_chord(
        &self,
        route: &AuthorityRoutedInput,
    ) -> Result<(), XServerFrontendRouteError> {
        // THE RESERVED CHORD IS NOT SUPPLIED SYNTHETICALLY, on this path as on
        // the private executor's. A synthetic press of the key that completes
        // Ctrl-Alt-Backspace, while both modifiers are held on the seat, is
        // refused before it can reach a client as ordinary keys. Only the
        // completing press, and only with both held: either modifier may be
        // pressed synthetically on its own, and Ctrl-Backspace is a key. A
        // physical route never carries this origin and is never delayed by it.
        if route.origin == AuthorityRoutedInputOrigin::Synthetic
            && let InputEventKind::Key { keycode, pressed: true } = route.request.kind
            && keycode == crate::X_AUTHORITY_RESERVED_CHORD_KEY
        {
            let held = self
                .xkb_worker
                .request(XkbWorkerCommand::Modifiers { seat: route.request.seat })?
                .map_or(0, |(_, state, _)| state);
            if held & crate::X_AUTHORITY_RESERVED_CHORD_MODIFIERS
                == crate::X_AUTHORITY_RESERVED_CHORD_MODIFIERS
            {
                tracing::warn!(
                    "sophia_x11_input_route status=refused reason=reserved_chord origin=synthetic"
                );
                return Err(XServerFrontendRouteError::SyntheticChordRefused);
            }
        }
        Ok(())
    }

    fn route_input_or_root(
        &self,
        route: AuthorityRoutedInput,
        on_root: Option<NamespaceId>,
        stamp: crate::ControlStamp,
        admitted: bool,
    ) -> Result<(), XServerFrontendRouteError> {
        match on_root {
            Some(_) if !admitted => Ok(()),
            Some(namespace) if matches!(route.request.kind, InputEventKind::Key { .. }) => {
                self.route_root_key(namespace, route, stamp)
            }
            Some(namespace) => self.route_root_motion(namespace, route, stamp),
            // Only a motion: a key that only changes the seat's state names no
            // surface either.
            None if matches!(route.request.kind, InputEventKind::PointerMotion)
                && route.request.target_surface == crate::ROOT_POINTER_SURFACE =>
            {
                if admitted { self.seat_pointer_in(&route, None) } else { Ok(()) }
            }
            None => self.route_engine_input_admitted(route, stamp, admitted),
        }
    }

    /// Whether a grab has frozen the device. The event waits for it then.
    fn hold_frozen_on_root(
        &self,
        namespace: NamespaceId,
        route: &AuthorityRoutedInput,
        stamp: crate::ControlStamp,
    ) -> Result<bool, XServerFrontendRouteError> {
        if !self.route_is_frozen(route, namespace)? {
            return Ok(false);
        }
        let client = AuthorityClientId::from_raw(0);
        let mut frozen = self
            .frozen_input
            .lock()
            .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?;
        if frozen.len() >= self.per_client_input_capacity.get() {
            return Err(XServerFrontendRouteError::ClientQueueFull { client });
        }
        frozen.push_back(XDeferredRoutedInput {
            client,
            control_epoch: stamp.control_epoch,
            publication: stamp.publication,
            route: route.clone(),
            on_root: Some(namespace),
        });
        Ok(true)
    }

    /// The position is kept whoever hears of it: the next key and every
    /// query go by it. Told are a pointer grab's client, or those that
    /// selected motion on the root.
    fn route_root_motion(
        &self,
        namespace: NamespaceId,
        route: AuthorityRoutedInput,
        stamp: crate::ControlStamp,
    ) -> Result<(), XServerFrontendRouteError> {
        if self.hold_frozen_on_root(namespace, &route, stamp)? {
            return Ok(());
        }
        let seat = route.request.seat;
        self.last_pointer_route
            .lock()
            .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?
            .insert(namespace, XPointerRouteMemory { seat, device: route.request.device });
        let modifiers = self
            .xkb_worker
            .request(XkbWorkerCommand::Modifiers { seat })?
            .map_or(0, |(_, state, _)| state);
        let root = XResourceId::new(u64::from(X_SETUP_DEFAULT_ROOT), 1);
        let (x, y) = (
            clamp_input_coordinate(route.request.global_position.x),
            clamp_input_coordinate(route.request.global_position.y),
        );
        let event = XAuthorityInputEvent::Pointer(XAuthorityPointerEvent {
            kind: XAuthorityPointerEventKind::Motion,
            surface: crate::ROOT_POINTER_SURFACE,
            root_x: x,
            root_y: y,
            event_x: x,
            event_y: y,
            state: modifiers | self.buttons_held(namespace, seat)?,
            time_msec: u32::try_from(route.request.time_msec).unwrap_or(u32::MAX),
        });
        let (grab, confined) = {
            let mut authority = self
                .input_authority
                .lock()
                .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?;
            authority.observe_query_input(namespace, root, event);
            authority.observe_pointer_window(namespace, root);
            (authority.pointer_grab(namespace), authority.pointer_grab_confines(namespace))
        };
        if let Some(grab) = grab.filter(|_| confined) {
            let client = AuthorityClientId::from_raw(grab.owner);
            return self.route_resolved_input(
                namespace, client, root, Some(grab.window), event, None, None, Some(grab.target()), None,
            );
        }
        let nobody = AuthorityClientId::from_raw(0);
        let told = self.route_to_selecting_peers(
            namespace, nobody, root, Some(root), event, false, None, None, nobody,
        )?;
        self.route_pointer_to_root(namespace, event, &told)
    }

    fn buttons_held(
        &self,
        namespace: NamespaceId,
        seat: sophia_protocol::SeatId,
    ) -> Result<u16, XServerFrontendRouteError> {
        Ok(self
            .pointer_state
            .lock()
            .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?
            .get(&(namespace, seat))
            .map_or(0, |pointer| pointer.state()))
    }

    /// The client that holds the keyboard hears it, else one with a passive
    /// grab on the root, else those that selected the key there: through XI2
    /// if any did, as a window gives an event to one kind only. With no focus
    /// only an active grab counts. Everything asked here is `namespace`'s.
    fn route_root_key(
        &self,
        namespace: NamespaceId,
        route: AuthorityRoutedInput,
        stamp: crate::ControlStamp,
    ) -> Result<(), XServerFrontendRouteError> {
        const KEY_PRESS: u32 = 1 << 0;
        const KEY_RELEASE: u32 = 1 << 1;
        self.refuse_reserved_chord(&route)?;
        if self.hold_frozen_on_root(namespace, &route, stamp)? {
            return Ok(());
        }
        let nobody = AuthorityClientId::from_raw(0);
        let root = XResourceId::new(u64::from(X_SETUP_DEFAULT_ROOT), 1);
        let only_root = |_| Ok::<_, XServerFrontendRouteError>(vec![root]);
        let buttons = self.buttons_held(namespace, route.request.seat)?;
        let XKeyboardRouteResolution::Routed(resolved) = resolve_x_keyboard_input(
            &route,
            XServerFrontendSurfaceRoute { client: nobody, namespace, admission: None, window: root },
            &self.input_authority,
            &self.xkb_worker,
            buttons,
            u32::try_from(route.request.time_msec).unwrap_or(u32::MAX),
            only_root,
        )?
        else {
            tracing::warn!("sophia_x11_input_route status=rejected reason=keyboard_mapping target=root content=redacted");
            return Ok(());
        };
        let pressed = matches!(resolved.event, XAuthorityInputEvent::Key(key) if key.pressed);
        // A selection on the root is delivered as a grab there would be: the
        // recipient's writer then writes this window and kind, and does not
        // ask its own record of the focus.
        let on_root = |xi_key| crate::XPointerGrabTarget {
            window: root,
            owner_events: false,
            event_mask: 0,
            xi_key,
        };
        let (focused, xi) = {
            let mut authority = self
                .input_authority
                .lock()
                .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?;
            // Kept here too, for a key that nobody hears.
            authority.observe_query_input(namespace, root, resolved.event);
            (
                !authority.key_grab_path(namespace, root, only_root)?.is_empty(),
                authority.xi_key_selectors(namespace, root, xi_key_event_type(pressed)),
            )
        };
        let mut selected = Vec::new();
        if focused {
            let mask = if pressed { KEY_PRESS } else { KEY_RELEASE };
            selected.extend(xi.into_iter().map(|client| (AuthorityClientId::from_raw(client), on_root(Some(true)))));
            let core = self.core_event_subscribers(namespace, root, mask)?;
            selected.extend(core.into_iter().map(|client| (client, on_root(None))));
        }
        let recipients = if let Some(grab) = resolved.grab_target {
            // Under owner_events the grabbing client's own selection on the
            // root comes before the grab.
            let own = selected
                .into_iter()
                .find(|(client, _)| grab.owner_events && *client == resolved.client);
            vec![own.unwrap_or((resolved.client, crate::XPointerGrabTarget { owner_events: false, ..grab }))]
        } else {
            let kind = selected.first().map(|(_, target)| target.xi_key);
            selected.retain(|(_, target)| Some(target.xi_key) == kind);
            selected
        };
        for (client, target) in recipients {
            match self.route_resolved_input(
                namespace, client, root, Some(target.window), resolved.event, None, None, Some(target), None,
            ) {
                // One recipient that has gone or cannot take it is reported
                // there and costs the others nothing.
                Ok(())
                | Err(
                    XServerFrontendRouteError::ClientQueueDisconnected { .. }
                    | XServerFrontendRouteError::UnknownClient { .. }
                    | XServerFrontendRouteError::ClientQueueFull { .. },
                ) => {}
                Err(error) => return Err(error),
            }
        }
        Ok(())
    }
}
