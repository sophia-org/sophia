// Passive key grabs: which one a press takes, and its end. Included by
// input_authority.rs.

impl XInputAuthorityState {
    /// A press takes the first passive grab met on `path`, which
    /// [`Self::key_grab_path`] gives: of two nested grabs the outer one, and
    /// none beside the path. While the keyboard is held, by whichever client
    /// and however it took it, no passive grab starts.
    pub fn activate_key(
        &mut self,
        namespace: NamespaceId,
        key: u8,
        modifiers: u16,
        path: &[XResourceId],
    ) -> Option<XActiveInputGrab> {
        let state = self.namespaces.get_mut(&namespace)?;
        if state.keyboard.is_some() {
            return None;
        }
        let passive = path.iter().find_map(|window| {
            state.keys.iter().copied().find(|grab| {
                grab.window == *window
                    && (grab.detail == 0 || grab.detail == key)
                    && (grab.modifiers == X_ANY_MODIFIER || grab.modifiers == modifiers)
            })
        })?;
        let active = active_from_passive(passive);
        let activation =
            KeyboardActivationStamp::reserve(&mut self.keyboard_activation_high_water, namespace);
        state.keyboard_activation = KeyboardActivationState::Changing;
        state.keyboard = Some(active);
        state.keyboard_passive_detail = Some(key);
        state.freeze.activate_keyboard(activation, active);
        state.keyboard_activation = activation.map_or(
            KeyboardActivationState::Changing,
            KeyboardActivationState::Applied,
        );
        Some(active)
    }

    pub fn release_key(&mut self, namespace: NamespaceId, key: u8) {
        if let Some(state) = self.namespaces.get_mut(&namespace)
            && state.keyboard_passive_detail == Some(key)
        {
            state.keyboard_activation = KeyboardActivationState::Changing;
            state.keyboard = None;
            state.keyboard_passive_detail = None;
            state.freeze.keyboard = None;
            state.keyboard_activation = KeyboardActivationState::Absent;
        }
    }

    /// The clients that selected this XI2 key event on `window`.
    pub(crate) fn xi_key_selectors(
        &self,
        namespace: NamespaceId,
        window: XResourceId,
        event_type: u16,
    ) -> Vec<u64> {
        let mut owners = self
            .xi_selections
            .keys()
            .filter(|(selected_in, _, selected, _)| *selected_in == namespace && *selected == window)
            .map(|(_, owner, _, _)| *owner)
            .filter(|owner| self.xi_event_selected(namespace, *owner, window, 3, event_type))
            .collect::<Vec<_>>();
        owners.sort_unstable();
        owners.dedup();
        owners
    }

    /// The clients that selected this XI2 pointer event on `window`.
    pub(crate) fn xi_pointer_selectors(
        &self,
        namespace: NamespaceId,
        window: XResourceId,
        event_type: u16,
    ) -> Vec<u64> {
        self.xi_selections
            .keys()
            .filter(|(selected_in, _, selected, _)| *selected_in == namespace && *selected == window)
            .map(|(_, owner, _, _)| *owner)
            .filter(|owner| {
                [2, crate::X_INPUT_POINTER_SOURCE_ID].into_iter().any(|device| {
                    self.xi_event_selected(namespace, *owner, window, device, event_type)
                })
            })
            .collect()
    }

    pub(crate) fn observe_focus(&mut self, namespace: NamespaceId, focus: XResourceId) {
        self.namespaces.entry(namespace).or_default().focus = Some(focus);
    }

    /// The windows whose passive grabs a key press may take, in the order
    /// they are asked: from the root down to the focus and, when the pointer
    /// is inside the focus, on down to the pointer's window. PointerRoot is a
    /// focus on the root, and with no focus there are none. `ancestry` lists
    /// a window and its ancestors, the window first.
    pub(crate) fn key_grab_path<E>(
        &self,
        namespace: NamespaceId,
        pointer_fallback: XResourceId,
        ancestry: impl Fn(XResourceId) -> Result<Vec<XResourceId>, E>,
    ) -> Result<Vec<XResourceId>, E> {
        let root = XResourceId::new(u64::from(crate::X_SETUP_DEFAULT_ROOT), 1);
        let state = self.namespaces.get(&namespace);
        let focus = match state.and_then(|state| state.focus).unwrap_or(root) {
            none if none.local.raw() == 0 => return Ok(Vec::new()),
            pointer_root if pointer_root.local.raw() == 1 => root,
            window => window,
        };
        let pointer = state.and_then(|state| state.pointer_window).unwrap_or(pointer_fallback);
        let mut path = ancestry(pointer)?;
        if focus != root && !path.contains(&focus) {
            path = ancestry(focus)?;
        }
        path.reverse();
        Ok(path)
    }
}
