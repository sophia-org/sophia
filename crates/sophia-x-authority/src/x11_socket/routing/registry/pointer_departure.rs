// The client whose window the pointer left for a window of another client
// (t487). A writer makes the crossings of its own client, from the events that
// it is sent, and the event in the new window is not sent to this one.
// Included into `registry.rs`.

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
        const LEAVE_WINDOW: u32 = 1 << 5;
        const XI_LEAVE: u16 = 8;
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
        // The root is above both windows, so the pointer has not left it.
        let root = XResourceId::new(u64::from(X_SETUP_DEFAULT_ROOT), 1);
        let mut path = self.window_ancestry(old.client, left)?;
        path.retain(|window| *window != root);
        let mut leavers = Vec::new();
        for window in &path {
            leavers.extend(self.core_event_subscribers(namespace, *window, LEAVE_WINDOW)?);
        }
        {
            let authority = self
                .input_authority
                .lock()
                .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?;
            for window in &path {
                let selectors = authority.xi_pointer_selectors(namespace, *window, XI_LEAVE);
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
                pointer_left_for: Some(surface.window),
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
