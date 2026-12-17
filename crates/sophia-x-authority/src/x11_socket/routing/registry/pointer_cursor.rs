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

/// Marks the answer as possibly changed, waking the service on the first
/// mark since it last took the flag.
#[cfg(unix)]
fn mark_pointer_cursor(demand: &Mutex<XPointerCursorDemand>, wake: &sophia_wake::WakeSlot) {
    let Ok(mut demand) = demand.lock() else {
        return;
    };
    if demand.context.is_some() && !demand.dirty {
        demand.dirty = true;
        drop(demand);
        wake.notify();
    }
}

#[cfg(unix)]
type XPointerCursorWanted = (sophia_protocol::AuthorityPointerCursorContext, (i32, i32));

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
        self.pointer_cursor_demand()?.context =
            Some((context, (local.x.floor() as i32, local.y.floor() as i32)));
        self.mark_pointer_cursor_dirty();
        Ok(())
    }

    /// Physical motion delivered inside the context's surface, on its seat,
    /// moves its point. A synthetic route did not move the presented
    /// pointer and never does. A button may begin or end a grab; the grab
    /// itself signals when it is installed, so the button only marks.
    fn observe_pointer_cursor_route(
        &self,
        request: &sophia_protocol::RoutedInputRequest,
        origin: AuthorityRoutedInputOrigin,
    ) -> Result<(), XServerFrontendRouteError> {
        match request.kind {
            InputEventKind::PointerMotion if origin == AuthorityRoutedInputOrigin::Physical => {}
            InputEventKind::PointerButton { .. } => {
                self.mark_pointer_cursor_dirty();
                return Ok(());
            }
            _ => return Ok(()),
        }
        let local = request.local_position;
        let point = (local.x.floor() as i32, local.y.floor() as i32);
        let mut demand = self.pointer_cursor_demand()?;
        let moved = demand.context.as_mut().is_some_and(|(context, held)| {
            let moved = context.seat == request.seat
                && context.surface == request.target_surface
                && *held != point;
            if moved {
                *held = point;
            }
            moved
        });
        drop(demand);
        if moved {
            self.mark_pointer_cursor_dirty();
        }
        Ok(())
    }

    /// Something that may change the answer happened: a window, a cursor
    /// attribute or a grab. Rings the service only on the first mark.
    fn mark_pointer_cursor_dirty(&self) {
        mark_pointer_cursor(&self.pointer_cursor, &self.service_wake);
    }

    /// The answer to give now, if it differs from the last one given.
    ///
    /// Called only when the cursor's place in the ordered stream is free, so
    /// what is wanted is coalesced here, before a ticket exists for it.
    fn resolve_pointer_cursor(
        &self,
        runtime: &Mutex<XAuthorityRuntime>,
    ) -> Result<Option<sophia_protocol::AuthorityPointerCursor>, XServerFrontendRouteError> {
        let Some(wanted) = self.take_pointer_cursor_demand()? else {
            return Ok(None);
        };
        let previous = self.pointer_cursor_demand()?.answered.map(|(_, identity)| identity);
        let sampled = self.sample_pointer_cursor(wanted, runtime)?;
        let settled = self.settle_pointer_cursor(wanted, sampled)?;
        if let Some(cursor) = &settled
            && cursor.identity != 0
            && previous != Some(cursor.identity)
        {
            self.notify_cursor_change(wanted, runtime)?;
        }
        Ok(settled)
    }

    /// XFIXES CursorNotify for a newly shown cursor, to the watchers of the
    /// namespace whose window shows it. Serial and name are what
    /// GetCursorImage and GetCursorName answer for the same cursor.
    fn notify_cursor_change(
        &self,
        (context, local): XPointerCursorWanted,
        runtime: &Mutex<XAuthorityRuntime>,
    ) -> Result<(), XServerFrontendRouteError> {
        let Some(route) = self
            .surfaces
            .lock()
            .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?
            .get(&context.surface)
            .copied()
        else {
            return Ok(());
        };
        let crate::XPointerCursorChoice::Cursor(cursor) = runtime
            .lock()
            .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?
            .pointer_cursor_at(route.namespace, route.window, local)
        else {
            return Ok(());
        };
        let name = cursor.name().map_or(0, |(atom, _)| atom);
        self.notify_xfixes_cursor_watchers(route.namespace, cursor.identity().raw() as u32, name)
    }

    /// Takes the flag before anything is read. A change made while the
    /// answer is being read then finds the flag clear, sets it and wakes the
    /// service again, so it cannot be lost to this reading.
    fn take_pointer_cursor_demand(
        &self,
    ) -> Result<Option<XPointerCursorWanted>, XServerFrontendRouteError> {
        let mut demand = self.pointer_cursor_demand()?;
        if !std::mem::take(&mut demand.dirty) {
            return Ok(None);
        }
        Ok(demand.context)
    }

    fn sample_pointer_cursor(
        &self,
        (context, local): XPointerCursorWanted,
        runtime: &Mutex<XAuthorityRuntime>,
    ) -> Result<(u64, sophia_protocol::AuthorityCursorAppearance), XServerFrontendRouteError> {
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
        Ok(match choice {
            crate::XPointerCursorChoice::Cursor(cursor) => (
                cursor.identity().raw(),
                match cursor.displayed().form() {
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
        })
    }

    fn settle_pointer_cursor(
        &self,
        wanted: XPointerCursorWanted,
        (identity, appearance): (u64, sophia_protocol::AuthorityCursorAppearance),
    ) -> Result<Option<sophia_protocol::AuthorityPointerCursor>, XServerFrontendRouteError> {
        let context = wanted.0;
        let mut demand = self.pointer_cursor_demand()?;
        if demand.context != Some(wanted) {
            // Moved on while this was read. Whatever moved it marked it.
            return Ok(None);
        }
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
