/// The pointer cursor a window asks for, and what the pointer is showing.
///
/// A cursor attribute changes no pixels this authority owns and produces no
/// surface transaction: it is a statement about what the pointer should look
/// like inside a window, kept so the question can be answered. Rendering it
/// is a separate obligation and belongs to whoever draws the pointer.
///
/// `None` is a real value and not an absence of information. A window with no
/// cursor of its own shows its parent's, so the answer to what a window shows
/// is found by walking towards the root, and a tree with no cursor anywhere
/// shows none -- which is a thing XTEST can ask about and be told.
/// What the pointer shows over one of a namespace's windows.
#[derive(Clone, Debug)]
pub enum XPointerCursorChoice {
    Cursor(Arc<XCursorObject>),
    /// No window on the way to the root has a cursor.
    None,
    /// Not this authority's to say: the window is not the namespace's, or a
    /// grab decides and its cursor is not kept.
    Unresolved,
}

impl XAuthorityRuntime {
    /// Set or clear a window's own cursor.
    ///
    /// Zero is `None` in the attribute, meaning this window stops having one
    /// of its own and goes back to showing its parent's, so it removes rather
    /// than storing a zero. Anything else has to be a cursor this namespace
    /// can reach, checked here, because an attribute that named a freed or
    /// foreign id would answer questions about a cursor nobody owns.
    pub fn set_window_cursor(
        &mut self,
        namespace: NamespaceId,
        window: crate::XResourceId,
        cursor: u32,
    ) -> Result<(), XAuthorityRuntimeError> {
        if window.local.raw() != u64::from(crate::X_SETUP_DEFAULT_ROOT) {
            self.resources
                .lookup(namespace, window, XResourceKind::Window)?;
        }
        if cursor == 0 {
            self.window_cursors.remove(&(namespace, window));
            self.prune_cursor_namespace(namespace);
            return Ok(());
        }
        let cursor = crate::XResourceId::new(u64::from(cursor), 1);
        self.validate_cursor_access(namespace, cursor)?;
        let object = self
            .cursors
            .get(&cursor)
            .ok_or(XAuthorityRuntimeError::UnknownResource)?;
        self.install_window_cursor(namespace, window, Arc::clone(object));
        Ok(())
    }

    /// Give a window of this namespace a cursor already known to be one the
    /// namespace can reach. The root is each namespace's own.
    pub(crate) fn install_window_cursor(
        &mut self,
        namespace: NamespaceId,
        window: crate::XResourceId,
        cursor: Arc<XCursorObject>,
    ) {
        self.window_cursors.insert((namespace, window), cursor);
    }

    /// Forget a namespace's root cursor: the reset the protocol makes when
    /// the last connection closes, made for the namespace whose last
    /// connection and last retained range have gone.
    pub(crate) fn end_namespace_cursors(&mut self, namespace: NamespaceId) {
        let root = crate::XResourceId::new(u64::from(crate::X_SETUP_DEFAULT_ROOT), 1);
        self.window_cursors.remove(&(namespace, root));
        self.prune_cursor_namespace(namespace);
    }

    /// What a window shows: its own cursor, or the nearest ancestor's.
    ///
    /// Bounded by the same depth the rest of the tree walks use. A cycle
    /// cannot be built through the window table, but a bound costs nothing
    /// and makes that a property of this function rather than of its callers.
    pub fn window_effective_cursor(
        &self,
        namespace: NamespaceId,
        window: crate::XResourceId,
    ) -> Option<&Arc<XCursorObject>> {
        let root = crate::XResourceId::new(u64::from(crate::X_SETUP_DEFAULT_ROOT), 1);
        let mut candidate = window;
        for _ in 0..64 {
            if candidate == root {
                return self.window_cursors.get(&(namespace, root));
            }
            // Each window on the way is checked before its attribute is
            // read: another namespace's window answers nothing.
            let record = self.windows.get(candidate)?;
            if record.namespace != namespace {
                return None;
            }
            if let Some(cursor) = self.window_cursors.get(&(namespace, candidate)) {
                return Some(cursor);
            }
            candidate = record.parent;
        }
        None
    }

    /// What the pointer is showing, from where it is.
    ///
    /// The deepest mapped window containing the point decides, which is the
    /// same rule that decides which window the pointer is in. Children are
    /// visited top of the stack first, so an overlapping sibling shows its
    /// own cursor rather than the one beneath it.
    pub fn cursor_under_point(
        &self,
        namespace: NamespaceId,
        root_x: i32,
        root_y: i32,
    ) -> Option<&Arc<XCursorObject>> {
        let root = crate::XResourceId::new(u64::from(crate::X_SETUP_DEFAULT_ROOT), 1);
        let deepest = self.deepest_window_at(namespace, root, root_x, root_y);
        self.window_effective_cursor(namespace, deepest)
    }

    /// The deepest viewable window under `start` containing a root point,
    /// children visited top of the stack first; `start` itself if none does.
    fn deepest_window_at(
        &self,
        namespace: NamespaceId,
        start: crate::XResourceId,
        root_x: i32,
        root_y: i32,
    ) -> crate::XResourceId {
        let mut deepest = start;
        for _ in 0..64 {
            let mut descended = None;
            for child in self
                .windows
                .direct_children_bottom_to_top(namespace, deepest)
                .into_iter()
                .rev()
            {
                let Some(record) = self.windows.get(child) else {
                    continue;
                };
                if record.map_state != crate::XMapState::Viewable {
                    continue;
                }
                let Some((origin_x, origin_y)) = self.window_root_position(child) else {
                    continue;
                };
                let local_x = root_x - origin_x;
                let local_y = root_y - origin_y;
                if local_x >= 0
                    && local_y >= 0
                    && local_x < record.geometry.width
                    && local_y < record.geometry.height
                {
                    descended = Some(child);
                    break;
                }
            }
            match descended {
                Some(child) => deepest = child,
                None => break,
            }
        }
        deepest
    }

    /// What the pointer shows at a point inside one of this namespace's
    /// top-level windows, given in that window's own coordinates.
    ///
    /// The deepest viewable window containing the point decides, unless the
    /// pointer is grabbed. A grab known to have asked for no cursor shows
    /// the ordinary cursor while the pointer is in the grab window or below
    /// it, and the grab window's otherwise. Any other grab is `Unresolved`:
    /// its own cursor is not shown yet, and an application's ordinary cursor
    /// must not stand in for it.
    pub fn pointer_cursor_at(
        &self,
        namespace: NamespaceId,
        toplevel: crate::XResourceId,
        local: (i32, i32),
    ) -> XPointerCursorChoice {
        let Some(record) = self.windows.get(toplevel) else {
            return XPointerCursorChoice::Unresolved;
        };
        if record.namespace != namespace {
            return XPointerCursorChoice::Unresolved;
        }
        let Some((origin_x, origin_y)) = self.window_root_position(toplevel) else {
            return XPointerCursorChoice::Unresolved;
        };
        let mut window =
            self.deepest_window_at(namespace, toplevel, origin_x + local.0, origin_y + local.1);
        let grab = self
            .input_authority
            .lock()
            .ok()
            .and_then(|authority| authority.pointer_grab_cursor(namespace));
        match grab {
            None => {}
            Some((grab, crate::XGrabCursorChoice::None)) => {
                let mut ancestor = Some(window);
                let mut inside = false;
                for _ in 0..64 {
                    let Some(candidate) = ancestor else { break };
                    if candidate == grab.window {
                        inside = true;
                        break;
                    }
                    ancestor = self.windows.get(candidate).map(|record| record.parent);
                }
                if !inside {
                    window = grab.window;
                }
            }
            Some(_) => return XPointerCursorChoice::Unresolved,
        }
        self.window_effective_cursor(namespace, window)
            .map_or(XPointerCursorChoice::None, |cursor| {
                XPointerCursorChoice::Cursor(Arc::clone(cursor))
            })
    }

    /// Forget the cursor attribute of a window that has gone.
    pub(crate) fn release_window_cursor(
        &mut self,
        namespace: NamespaceId,
        window: crate::XResourceId,
    ) {
        self.window_cursors.remove(&(namespace, window));
        self.prune_cursor_namespace(namespace);
    }
}
