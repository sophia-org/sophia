// What the pointer should show over the surface the Session says it is
// over: the Session's current context, whether anything may have changed
// the answer, and what was last answered. The answer itself is resolved on
// the service thread, never on a pointer event's path.

#[cfg(unix)]
#[derive(Debug, Default)]
struct XPointerCursorDemand {
    /// The Session's context and the point inside its surface.
    context: Option<(sophia_protocol::AuthorityPointerCursorContext, (i32, i32))>,
    dirty: bool,
    /// The context and cursor identity last given a place in the ordered
    /// stream. A new context is answered even when the cursor is the same.
    answered: Option<(sophia_protocol::AuthorityPointerCursorContext, u64)>,
}

#[cfg(unix)]
impl XServerFrontendRouteRegistry {
    fn pointer_cursor_demand(
        &self,
    ) -> Result<std::sync::MutexGuard<'_, XPointerCursorDemand>, XServerFrontendRouteError> {
        self.pointer_cursor
            .lock()
            .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)
    }

    /// The Session's pointer is over this surface, at this point, in this
    /// generation. Nothing is delivered to any client for it.
    fn set_pointer_cursor_context(
        &self,
        request: &sophia_protocol::RoutedInputRequest,
        generation: u64,
    ) -> Result<(), XServerFrontendRouteError> {
        let context = sophia_protocol::AuthorityPointerCursorContext {
            seat: request.seat,
            surface: request.target_surface,
            generation,
        };
        let local = request.local_position;
        let mut demand = self.pointer_cursor_demand()?;
        demand.context = Some((context, (local.x.floor() as i32, local.y.floor() as i32)));
        demand.dirty = true;
        Ok(())
    }

    /// Delivered motion inside the context's surface moves its point, and a
    /// button may begin or end a grab, which decides the cursor.
    fn observe_pointer_cursor_route(
        &self,
        request: &sophia_protocol::RoutedInputRequest,
    ) -> Result<(), XServerFrontendRouteError> {
        let (surface, local) = (request.target_surface, request.local_position);
        match request.kind {
            InputEventKind::PointerMotion => {}
            InputEventKind::PointerButton { .. } => {
                self.mark_pointer_cursor_dirty();
                return Ok(());
            }
            _ => return Ok(()),
        }
        let mut demand = self.pointer_cursor_demand()?;
        let point = (local.x.floor() as i32, local.y.floor() as i32);
        if let Some((context, held)) = demand.context.as_mut()
            && context.surface == surface
            && *held != point
        {
            *held = point;
            demand.dirty = true;
        }
        Ok(())
    }

    /// Something that may change the answer happened: a window, a cursor
    /// attribute or a grab. Rings the service only on the first mark.
    fn mark_pointer_cursor_dirty(&self) {
        let Ok(mut demand) = self.pointer_cursor.lock() else {
            return;
        };
        if demand.context.is_some() && !demand.dirty {
            demand.dirty = true;
            drop(demand);
            self.service_wake.notify();
        }
    }

    /// The answer to give now, if it differs from the last one given.
    ///
    /// Called only when the cursor's place in the ordered stream is free, so
    /// what is wanted is coalesced here, before a ticket exists for it.
    fn resolve_pointer_cursor(
        &self,
        runtime: &Mutex<XAuthorityRuntime>,
    ) -> Result<Option<sophia_protocol::AuthorityPointerCursor>, XServerFrontendRouteError> {
        let wanted = {
            let mut demand = self.pointer_cursor_demand()?;
            if !demand.dirty {
                return Ok(None);
            }
            if demand.context.is_none() {
                demand.dirty = false;
            }
            demand.context
        };
        let Some((context, local)) = wanted else {
            return Ok(None);
        };
        let route = self
            .surfaces
            .lock()
            .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?
            .get(&context.surface)
            .copied();
        let choice = match route {
            Some(route) => runtime
                .lock()
                .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?
                .pointer_cursor_at(route.namespace, route.window, local),
            // A surface this authority no longer routes shows the Session's.
            None => crate::XPointerCursorChoice::Unresolved,
        };
        let (identity, appearance) = match choice {
            crate::XPointerCursorChoice::Cursor(cursor) => (
                cursor.identity().raw(),
                match cursor.form() {
                    crate::XCursorForm::Argb(image) => {
                        sophia_protocol::AuthorityCursorAppearance::Image(Arc::clone(image))
                    }
                    _ => cursor.standard_name().map_or(
                        sophia_protocol::AuthorityCursorAppearance::Unresolved,
                        sophia_protocol::AuthorityCursorAppearance::Named,
                    ),
                },
            ),
            crate::XPointerCursorChoice::None | crate::XPointerCursorChoice::Unresolved => {
                (0, sophia_protocol::AuthorityCursorAppearance::Unresolved)
            }
        };
        let mut demand = self.pointer_cursor_demand()?;
        if demand.context != Some((context, local)) {
            // Moved on while this was resolved: still dirty, answered next.
            return Ok(None);
        }
        demand.dirty = false;
        if demand.answered == Some((context, identity)) {
            return Ok(None);
        }
        demand.answered = Some((context, identity));
        Ok(Some(sophia_protocol::AuthorityPointerCursor {
            context,
            identity,
            appearance,
        }))
    }
}
