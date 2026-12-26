use std::collections::BTreeMap;

use sophia_protocol::NamespaceId;

use crate::XResourceId;

include!("input_authority/pointer_query.rs");
include!("input_authority/ordered_pointer.rs");
include!("input_authority/ordered_keyboard.rs");
include!("input_authority/ordered_freeze.rs");
include!("input_authority/ordered_keyboard_retirement.rs");
include!("input_authority/owner_cleanup.rs");
#[cfg(unix)]
include!("input_authority/ordered_keyboard_press.rs");

pub const X_ANY_MODIFIER: u16 = 0x8000;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum XInputGrabError {
    AlreadyGrabbed,
    AccessConflict,
    InvalidMode,
}

/// What an active pointer grab said about the cursor. Only a grab known to
/// have said None follows the None rule; one whose request was not kept is
/// not assumed to have said it.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum XGrabCursorChoice {
    /// The wire's None, or an automatic grab, which has no cursor to give.
    None,
    /// A cursor of the grab's own. Not shown yet: the Session's is.
    Supplied,
    /// The grab was made by a path that does not keep the field.
    #[default]
    Unrecorded,
}

impl XGrabCursorChoice {
    pub fn of(cursor: Option<XResourceId>) -> Self {
        cursor.map_or(Self::None, |_| Self::Supplied)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct XActiveInputGrab {
    pub owner: u64,
    pub window: XResourceId,
    pub owner_events: bool,
    pub pointer_mode: u8,
    pub keyboard_mode: u8,
    pub event_mask: u16,
    pub xi_event_mask: [u32; 8],
    pub xi_event_mask_words: u8,
    pub route_lease: Option<sophia_protocol::ApplicationRouteLeaseIdentity>,
}

impl XActiveInputGrab {
    /// The grab as an event delivered under it carries it.
    pub(crate) fn target(self) -> crate::XPointerGrabTarget {
        crate::XPointerGrabTarget {
            window: self.window,
            owner_events: self.owner_events,
            event_mask: self.event_mask,
            xi_key: None,
        }
    }

    pub fn selects_xi_event(self, event_type: u16) -> bool {
        let word = usize::from(event_type / 32);
        word < usize::from(self.xi_event_mask_words)
            && self.xi_event_mask[word] & (1_u32 << (event_type % 32)) != 0
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct XPassiveInputGrab {
    pub owner: u64,
    pub window: XResourceId,
    pub detail: u8,
    pub modifiers: u16,
    pub owner_events: bool,
    pub pointer_mode: u8,
    pub keyboard_mode: u8,
    pub event_mask: u16,
    /// An XI2 passive grab's event mask, carried into the active grab it
    /// becomes. Zero words for a core grab.
    pub xi_event_mask: [u32; 8],
    pub xi_event_mask_words: u8,
}

#[derive(Clone, Debug, Default)]
struct XNamespaceInputAuthority {
    query: XPointerQueryState,
    /// A prepared private instance owns its pointer across client departures.
    /// Only the root position survives; client query scopes still retire.
    query_root: Option<XResourceId>,
    query_scope: OrderedQueryScope,
    query_clients: std::collections::BTreeSet<u64>,
    pointer: Option<XActiveInputGrab>,
    pointer_activation: PointerActivationState,
    keyboard: Option<XActiveInputGrab>,
    keyboard_activation: KeyboardActivationState,
    buttons: Vec<XPassiveInputGrab>,
    keys: Vec<XPassiveInputGrab>,
    server_owner: Option<u64>,
    /// Connections parked because another client holds the server grab.
    server_grab_waiters: crate::connection_wait::NotifierRegistry,
    freeze: OrderedFreezeState,
    pointer_implicit: bool,
    pointer_grab_cursor: XGrabCursorChoice,
    pointer_passive_detail: Option<u8>,
    keyboard_passive_detail: Option<u8>,
    /// The window the pointer is in, as the surface owner's writer last
    /// resolved it: the source window of the next press.
    pointer_window: Option<XResourceId>,
    /// Whether the implicit grab's press was delivered to its client. A
    /// press nobody selected activates no grab in the reference; here one
    /// holds the route lease for the Engine, and confines nothing.
    pointer_implicit_delivered: bool,
    /// The core button mapping a client set (SetPointerMapping); identity
    /// until then. Read by the button routing under this lock.
    pub pointer_mapping: crate::XPointerButtonMapping,
    /// Physical buttons currently held, bit `n - 1` for button `n`, as the
    /// button routing observes them: what SetPointerMapping's Busy asks.
    pub held_physical_buttons: u16,
    /// Buttons held from physical-origin presses only, and the surface owner
    /// the first of them pressed on: the gesture an Xdnd source must hold.
    /// Synthetic and XTEST presses never set it.
    gesture_buttons: u16,
    gesture_client: Option<u64>,
    /// Keys currently down, one bit per keycode, the union over the seats
    /// that reported through this namespace: what QueryKeymap reports.
    pub pressed_keys: [u8; 32],
}

impl XNamespaceInputAuthority {
    fn end_gesture(&mut self) {
        self.gesture_buttons = 0;
        self.gesture_client = None;
    }
}

/// Told whenever the active pointer grab may have been installed, changed or
/// ended, by whichever thread did it. Called with the authority locked.
#[derive(Clone)]
pub(crate) struct XPointerGrabSignal(pub(crate) std::sync::Arc<dyn Fn() + Send + Sync>);

impl std::fmt::Debug for XPointerGrabSignal {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("XPointerGrabSignal")
    }
}

#[derive(Clone, Debug, Default)]
pub struct XInputAuthorityState {
    /// Advanced with every security epoch; an armed drag is bound to one.
    security_epoch: u64,
    pointer_grab_signal: Option<XPointerGrabSignal>,
    namespaces: BTreeMap<NamespaceId, XNamespaceInputAuthority>,
    xi_selections: BTreeMap<(NamespaceId, u64, XResourceId, u16), Vec<u32>>,
    // Kept outside namespace storage: removing and recreating a namespace must
    // not make an old automatic-grab identity current again.
    pointer_activation_high_water: u64,
    keyboard_activation_high_water: u64,
}

impl XInputAuthorityState {
    pub(crate) fn set_pointer_grab_signal(&mut self, signal: XPointerGrabSignal) {
        self.pointer_grab_signal = Some(signal);
    }

    /// The reader takes this lock before it reads the grab, so the signal
    /// may be given anywhere in the function that changes it.
    pub(crate) fn pointer_grab_changed(&self) {
        if let Some(signal) = &self.pointer_grab_signal {
            (signal.0)();
        }
    }

    pub fn grab_pointer(
        &mut self,
        namespace: NamespaceId,
        grab: XActiveInputGrab,
    ) -> Result<(), XInputGrabError> {
        self.pointer_grab_changed();
        validate_modes(grab.pointer_mode, grab.keyboard_mode)?;
        let state = self.namespaces.entry(namespace).or_default();
        if state
            .pointer
            .is_some_and(|active| active.owner != grab.owner)
        {
            return Err(XInputGrabError::AlreadyGrabbed);
        }
        let activation =
            PointerActivationStamp::reserve(&mut self.pointer_activation_high_water, namespace);
        state.pointer_activation = PointerActivationState::Changing;
        state.pointer = Some(grab);
        state.pointer_implicit = false;
        state.pointer_grab_cursor = XGrabCursorChoice::Unrecorded;
        state.pointer_passive_detail = None;
        state.freeze.activate_pointer(activation, grab);
        state.pointer_activation = activation.map_or(
            PointerActivationState::Changing,
            PointerActivationState::Applied,
        );
        Ok(())
    }

    /// An explicit grab together with what its request said of the cursor.
    pub fn grab_pointer_showing(
        &mut self,
        namespace: NamespaceId,
        grab: XActiveInputGrab,
        cursor: XGrabCursorChoice,
    ) -> Result<(), XInputGrabError> {
        self.grab_pointer(namespace, grab)?;
        self.set_pointer_grab_cursor(namespace, grab.owner, cursor);
        Ok(())
    }

    pub fn set_pointer_grab_cursor(
        &mut self,
        namespace: NamespaceId,
        owner: u64,
        cursor: XGrabCursorChoice,
    ) {
        self.pointer_grab_changed();
        if let Some(state) = self.namespaces.get_mut(&namespace)
            && state.pointer.is_some_and(|grab| grab.owner == owner)
        {
            state.pointer_grab_cursor = cursor;
        }
    }

    /// The active pointer grab, automatic or not, and its cursor choice.
    pub fn pointer_grab_cursor(
        &self,
        namespace: NamespaceId,
    ) -> Option<(XActiveInputGrab, XGrabCursorChoice)> {
        let state = self.namespaces.get(&namespace)?;
        Some((state.pointer?, state.pointer_grab_cursor))
    }

    /// ChangeActivePointerGrab: the event mask of an active grab the owner
    /// holds. Without such a grab the request has no effect, which is what
    /// the protocol says of it.
    pub fn change_active_pointer_grab(
        &mut self,
        namespace: NamespaceId,
        owner: u64,
        event_mask: u16,
    ) -> bool {
        let Some(state) = self.namespaces.get_mut(&namespace) else {
            return false;
        };
        match state.pointer.as_mut() {
            Some(grab) if grab.owner == owner => {
                grab.event_mask = event_mask;
                true
            }
            _ => false,
        }
    }

    pub fn pointer_mapping(&self, namespace: NamespaceId) -> crate::XPointerButtonMapping {
        self.namespaces
            .get(&namespace)
            .map_or_else(crate::XPointerButtonMapping::identity, |state| {
                state.pointer_mapping
            })
    }

    pub fn set_pointer_mapping(
        &mut self,
        namespace: NamespaceId,
        mapping: crate::XPointerButtonMapping,
    ) {
        self.namespaces
            .entry(namespace)
            .or_default()
            .pointer_mapping = mapping;
    }

    pub fn observe_physical_button(&mut self, namespace: NamespaceId, physical: u8, pressed: bool) {
        let state = self.namespaces.entry(namespace).or_default();
        let bit = 1u16 << (physical.saturating_sub(1));
        if pressed {
            state.held_physical_buttons |= bit;
        } else {
            state.held_physical_buttons &= !bit;
        }
    }

    /// A routed button: always held state, and a gesture only when the
    /// press is physical, for the surface owner that took it.
    pub(crate) fn observe_routed_button(
        &mut self,
        namespace: NamespaceId,
        physical: u8,
        pressed: bool,
        gesture_client: Option<u64>,
    ) {
        self.observe_physical_button(namespace, physical, pressed);
        if let Some(client) = gesture_client {
            self.observe_gesture_button(namespace, client, physical, pressed);
        }
    }

    fn observe_gesture_button(
        &mut self,
        namespace: NamespaceId,
        client: u64,
        physical: u8,
        pressed: bool,
    ) {
        // Only buttons 1..=16 are represented; any other press arms nothing.
        let Some(bit) = physical
            .checked_sub(1)
            .and_then(|shift| 1u16.checked_shl(u32::from(shift)))
        else {
            return;
        };
        let state = self.namespaces.entry(namespace).or_default();
        if pressed {
            if state.gesture_buttons == 0 {
                state.gesture_client = Some(client);
            }
            state.gesture_buttons |= bit;
        } else {
            state.gesture_buttons &= !bit;
        }
    }

    /// The client whose surface took the held physical press, if any.
    pub(crate) fn gesture_client(&self, namespace: NamespaceId) -> Option<u64> {
        // Unused admission ends with the grab its press began: a later grab
        // without a new physical press finds nothing to rearm.
        self.namespaces
            .get(&namespace)
            .filter(|state| state.gesture_buttons != 0)
            .and_then(|state| state.gesture_client)
            .filter(|client| {
                self.namespaces[&namespace]
                    .pointer
                    .is_some_and(|grab| grab.owner == *client)
            })
    }

    pub fn held_physical_buttons(&self, namespace: NamespaceId) -> u16 {
        self.namespaces
            .get(&namespace)
            .map_or(0, |state| state.held_physical_buttons)
    }

    /// A key transition the keyboard routing observed: the bitmap QueryKeymap
    /// reports, kept where dispatch can read it.
    pub fn observe_pressed_key(&mut self, namespace: NamespaceId, keycode: u8, pressed: bool) {
        let state = self.namespaces.entry(namespace).or_default();
        let (byte, bit) = (usize::from(keycode / 8), keycode % 8);
        if pressed {
            state.pressed_keys[byte] |= 1 << bit;
        } else {
            state.pressed_keys[byte] &= !(1 << bit);
        }
    }

    pub fn pressed_keys(&self, namespace: NamespaceId) -> [u8; 32] {
        self.namespaces
            .get(&namespace)
            .map_or([0; 32], |state| state.pressed_keys)
    }

    pub fn ungrab_pointer(&mut self, namespace: NamespaceId, owner: u64) {
        self.pointer_grab_changed();
        if let Some(state) = self.namespaces.get_mut(&namespace)
            && state.pointer.is_some_and(|grab| grab.owner == owner)
        {
            state.pointer_activation = PointerActivationState::Changing;
            state.pointer = None;
            state.pointer_implicit = false;
            state.pointer_passive_detail = None;
            state.freeze.pointer = None;
            state.pointer_activation = PointerActivationState::Absent;
            state.end_gesture();
        }
    }

    pub fn grab_keyboard(
        &mut self,
        namespace: NamespaceId,
        grab: XActiveInputGrab,
    ) -> Result<(), XInputGrabError> {
        validate_modes(grab.pointer_mode, grab.keyboard_mode)?;
        let state = self.namespaces.entry(namespace).or_default();
        if state
            .keyboard
            .is_some_and(|active| active.owner != grab.owner)
        {
            return Err(XInputGrabError::AlreadyGrabbed);
        }
        let activation =
            KeyboardActivationStamp::reserve(&mut self.keyboard_activation_high_water, namespace);
        state.keyboard_activation = KeyboardActivationState::Changing;
        state.keyboard = Some(grab);
        state.keyboard_passive_detail = None;
        state.freeze.activate_keyboard(activation, grab);
        state.keyboard_activation = activation.map_or(
            KeyboardActivationState::Changing,
            KeyboardActivationState::Applied,
        );
        Ok(())
    }

    pub fn ungrab_keyboard(&mut self, namespace: NamespaceId, owner: u64) {
        if let Some(state) = self.namespaces.get_mut(&namespace)
            && state.keyboard.is_some_and(|grab| grab.owner == owner)
        {
            state.keyboard_activation = KeyboardActivationState::Changing;
            state.keyboard = None;
            state.keyboard_passive_detail = None;
            state.freeze.keyboard = None;
            state.keyboard_activation = KeyboardActivationState::Absent;
        }
    }

    pub fn grab_button(
        &mut self,
        namespace: NamespaceId,
        grab: XPassiveInputGrab,
    ) -> Result<(), XInputGrabError> {
        validate_modes(grab.pointer_mode, grab.keyboard_mode)?;
        insert_passive(
            &mut self.namespaces.entry(namespace).or_default().buttons,
            grab,
        )
    }

    pub fn grab_key(
        &mut self,
        namespace: NamespaceId,
        grab: XPassiveInputGrab,
    ) -> Result<(), XInputGrabError> {
        validate_modes(grab.pointer_mode, grab.keyboard_mode)?;
        insert_passive(
            &mut self.namespaces.entry(namespace).or_default().keys,
            grab,
        )
    }

    pub fn ungrab_button(
        &mut self,
        namespace: NamespaceId,
        owner: u64,
        window: XResourceId,
        detail: u8,
        modifiers: u16,
    ) {
        if let Some(state) = self.namespaces.get_mut(&namespace) {
            remove_passive(&mut state.buttons, owner, window, detail, modifiers);
        }
    }

    pub fn ungrab_key(
        &mut self,
        namespace: NamespaceId,
        owner: u64,
        window: XResourceId,
        detail: u8,
        modifiers: u16,
    ) {
        if let Some(state) = self.namespaces.get_mut(&namespace) {
            remove_passive(&mut state.keys, owner, window, detail, modifiers);
        }
    }

    pub fn grab_server(
        &mut self,
        namespace: NamespaceId,
        owner: u64,
    ) -> Result<(), XInputGrabError> {
        let state = self.namespaces.entry(namespace).or_default();
        if state.server_owner.is_some_and(|active| active != owner) {
            return Err(XInputGrabError::AlreadyGrabbed);
        }
        state.server_owner = Some(owner);
        Ok(())
    }

    pub fn ungrab_server(&mut self, namespace: NamespaceId, owner: u64) {
        if let Some(state) = self.namespaces.get_mut(&namespace)
            && state.server_owner == Some(owner)
        {
            state.server_owner = None;
            state.server_grab_waiters.notify_all();
        }
    }

    /// Park a connection until this namespace's server grab is released.
    ///
    /// Registration happens under the same guard that reads the owner, so a
    /// release between the two cannot be missed.
    pub fn await_server_grab(
        &mut self,
        namespace: NamespaceId,
        notifier: &crate::connection_wait::ConnectionNotifier,
    ) {
        self.namespaces
            .entry(namespace)
            .or_default()
            .server_grab_waiters
            .register(notifier);
    }

    pub fn allow_events(
        &mut self,
        namespace: NamespaceId,
        owner: u64,
        mode: u8,
    ) -> Result<(), XInputGrabError> {
        if mode > 7 {
            return Err(XInputGrabError::InvalidMode);
        }
        let Some(state) = self.namespaces.get_mut(&namespace) else {
            return Ok(());
        };
        state.freeze.allow_events(owner, mode);
        Ok(())
    }

    pub fn pointer_grab(&self, namespace: NamespaceId) -> Option<XActiveInputGrab> {
        self.namespaces
            .get(&namespace)
            .and_then(|state| state.pointer)
    }

    /// The active pointer grab when a client asked for it (GrabPointer or a
    /// passive grab activating), as opposed to the implicit grab a press
    /// starts. An explicit grab confines pointer events to its client;
    /// under an implicit one every client that selected the event on the
    /// event window is still told, as the reference server tells them.
    pub fn explicit_pointer_grab(&self, namespace: NamespaceId) -> Option<XActiveInputGrab> {
        self.namespaces
            .get(&namespace)
            .filter(|state| !state.pointer_implicit)
            .and_then(|state| state.pointer)
    }

    pub fn set_pointer_route_lease(
        &mut self,
        namespace: NamespaceId,
        owner: u64,
        identity: sophia_protocol::ApplicationRouteLeaseIdentity,
    ) -> Result<(), XInputGrabError> {
        let Some(grab) = self
            .namespaces
            .get_mut(&namespace)
            .and_then(|state| state.pointer.as_mut())
            .filter(|grab| grab.owner == owner)
        else {
            return Err(XInputGrabError::AccessConflict);
        };
        grab.route_lease = Some(identity);
        Ok(())
    }

    pub(crate) fn has_passive_grab(&self, namespace: NamespaceId) -> bool {
        self.namespaces
            .get(&namespace)
            .is_some_and(|state| !state.keys.is_empty() || !state.buttons.is_empty())
    }

    pub fn keyboard_grab(&self, namespace: NamespaceId) -> Option<XActiveInputGrab> {
        self.namespaces
            .get(&namespace)
            .and_then(|state| state.keyboard)
    }

    pub fn pointer_frozen(&self, namespace: NamespaceId) -> bool {
        self.namespaces
            .get(&namespace)
            .is_some_and(|state| state.freeze.frozen(FREEZE_POINTER))
    }

    pub fn keyboard_frozen(&self, namespace: NamespaceId) -> bool {
        self.namespaces
            .get(&namespace)
            .is_some_and(|state| state.freeze.frozen(FREEZE_KEYBOARD))
    }

    /// Clears protocol-local active ownership at an Engine security epoch.
    /// Passive registrations remain namespace-local policy, but no active grab
    /// or frozen delivery is allowed to cross the transition.
    pub fn advance_security_epoch(&mut self) {
        self.pointer_grab_changed();
        self.security_epoch = self.security_epoch.wrapping_add(1);
        for state in self.namespaces.values_mut() {
            state.end_gesture();
            state.pointer_activation = PointerActivationState::Changing;
            state.keyboard_activation = KeyboardActivationState::Changing;
            state.query = XPointerQueryState::default();
            state.pointer = None;
            state.keyboard = None;
            state.freeze = OrderedFreezeState::default();
            state.server_owner = None;
            state.server_grab_waiters.notify_all();
            state.pointer_activation = PointerActivationState::Absent;
            state.keyboard_activation = KeyboardActivationState::Absent;
        }
    }

    pub(crate) fn security_epoch(&self) -> u64 {
        self.security_epoch
    }

    pub fn server_owner(&self, namespace: NamespaceId) -> Option<u64> {
        self.namespaces
            .get(&namespace)
            .and_then(|state| state.server_owner)
    }

    pub fn select_xi_events(
        &mut self,
        namespace: NamespaceId,
        owner: u64,
        window: XResourceId,
        masks: &[(u16, Vec<u32>)],
    ) {
        for (device, mask) in masks {
            let key = (namespace, owner, window, *device);
            if mask.iter().all(|word| *word == 0) {
                self.xi_selections.remove(&key);
            } else {
                self.xi_selections.insert(key, mask.clone());
            }
        }
    }

    pub fn xi_event_selected(
        &self,
        namespace: NamespaceId,
        owner: u64,
        window: XResourceId,
        device: u16,
        event_type: u16,
    ) -> bool {
        [device, 0, 1].into_iter().any(|selected_device| {
            if selected_device == 1 && !matches!(device, 2 | 3) {
                return false;
            }
            self.xi_selections
                .get(&(namespace, owner, window, selected_device))
                .is_some_and(|mask| {
                    let bit = usize::from(event_type);
                    mask.get(bit / 32)
                        .is_some_and(|word| word & (1 << (bit % 32)) != 0)
                })
        })
    }

    pub fn activate_key(
        &mut self,
        namespace: NamespaceId,
        key: u8,
        modifiers: u16,
    ) -> Option<XActiveInputGrab> {
        let state = self.namespaces.get_mut(&namespace)?;
        let passive = state.keys.iter().copied().find(|grab| {
            (grab.detail == 0 || grab.detail == key)
                && (grab.modifiers == X_ANY_MODIFIER || grab.modifiers == modifiers)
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

    pub fn observe_pointer_window(&mut self, namespace: NamespaceId, window: XResourceId) {
        self.namespaces.entry(namespace).or_default().pointer_window = Some(window);
    }

    /// Whether the active pointer grab confines pointer events to its
    /// client: an explicit grab, or an implicit one whose press was
    /// delivered (t230). One held for lease custody alone does not.
    pub fn pointer_grab_confines(&self, namespace: NamespaceId) -> bool {
        self.namespaces.get(&namespace).is_some_and(|state| {
            state.pointer.is_some() && (!state.pointer_implicit || state.pointer_implicit_delivered)
        })
    }

    /// Whether the active pointer grab is the implicit one a press opened.
    pub fn pointer_grab_is_implicit(&self, namespace: NamespaceId) -> bool {
        self.namespaces
            .get(&namespace)
            .is_some_and(|state| state.pointer.is_some() && state.pointer_implicit)
    }

    pub fn pointer_window(&self, namespace: NamespaceId) -> Option<XResourceId> {
        self.namespaces
            .get(&namespace)
            .and_then(|state| state.pointer_window)
    }

    /// A press with no ancestry to search: any passive grab on the button
    /// may activate, whatever its window.
    pub fn activate_button(
        &mut self,
        namespace: NamespaceId,
        button: u8,
        modifiers: u16,
        implicit: XActiveInputGrab,
    ) -> XActiveInputGrab {
        self.activate_button_within(namespace, button, modifiers, implicit, true, &[])
    }

    /// A press in the source window whose ancestry is given root down: "the
    /// X server activates a passive grab for the first ancestor of the
    /// source window, searching from the root window down" (XTS Xlib11
    /// ButtonPress 2); without one the implicit grab activates.
    pub fn activate_button_within(
        &mut self,
        namespace: NamespaceId,
        button: u8,
        modifiers: u16,
        implicit: XActiveInputGrab,
        delivered: bool,
        ancestry: &[XResourceId],
    ) -> XActiveInputGrab {
        self.pointer_grab_changed();
        let state = self.namespaces.entry(namespace).or_default();
        // A further press belongs to the active grab; it cannot activate a
        // passive grab or change an explicit grab into an automatic one.
        if let Some(active) = state.pointer {
            return active;
        }
        let matches = |grab: &XPassiveInputGrab| {
            (grab.detail == 0 || grab.detail == button)
                && (grab.modifiers == X_ANY_MODIFIER || grab.modifiers == modifiers)
        };
        let passive = if ancestry.is_empty() {
            state.buttons.iter().copied().find(matches)
        } else {
            ancestry.iter().find_map(|window| {
                state
                    .buttons
                    .iter()
                    .copied()
                    .find(|grab| grab.window == *window && matches(grab))
            })
        };
        let (active, is_implicit) = match passive {
            Some(grab) => (active_from_passive(grab), false),
            None => (implicit, true),
        };
        state.pointer_implicit_delivered = is_implicit && delivered;
        let activation =
            PointerActivationStamp::reserve(&mut self.pointer_activation_high_water, namespace);
        state.pointer_activation = PointerActivationState::Changing;
        state.pointer = Some(active);
        state.pointer_implicit = is_implicit;
        // A passive grab's cursor field is not kept.
        state.pointer_grab_cursor = if is_implicit {
            XGrabCursorChoice::None
        } else {
            XGrabCursorChoice::Unrecorded
        };
        state.pointer_passive_detail = (!is_implicit).then_some(button);
        state.freeze.activate_pointer(activation, active);
        state.pointer_activation = activation.map_or(
            PointerActivationState::Changing,
            PointerActivationState::Applied,
        );
        active
    }

    /// The grab the release ended, if any, and whether it was implicit.
    pub fn release_button(
        &mut self,
        namespace: NamespaceId,
        button: u8,
        all_core_buttons_released: bool,
    ) -> Option<(XActiveInputGrab, bool)> {
        self.pointer_grab_changed();
        if let Some(state) = self.namespaces.get_mut(&namespace)
            && ((state.pointer_implicit && all_core_buttons_released)
                || state.pointer_passive_detail == Some(button))
        {
            let ended = state.pointer.map(|grab| (grab, state.pointer_implicit));
            state.pointer_activation = PointerActivationState::Changing;
            state.pointer = None;
            state.pointer_implicit = false;
            state.pointer_implicit_delivered = false;
            state.pointer_passive_detail = None;
            state.freeze.pointer = None;
            state.pointer_activation = PointerActivationState::Absent;
            state.end_gesture();
            return ended;
        }
        None
    }

    /// Drops every client's event selections and passive grabs on windows
    /// named by this range, before a new client gets it.
    pub(crate) fn forget_client_range(&mut self, range: crate::XWireClientResourceRange) {
        self.xi_selections
            .retain(|(_, _, window, _), _| !range.names(*window));
        for state in self.namespaces.values_mut() {
            state.buttons.retain(|grab| !range.names(grab.window));
            state.keys.retain(|grab| !range.names(grab.window));
        }
    }

    pub fn cleanup_owner(&mut self, owner: u64) {
        self.pointer_grab_changed();
        self.xi_selections
            .retain(|(_, selection_owner, _, _), _| *selection_owner != owner);
        self.namespaces.retain(|_, state| {
            state.freeze.remove_owner(owner);
            let query_removed = state.query_clients.remove(&owner);
            if state.query_clients.is_empty() {
                // Losing the last client does not move the instance's pointer.
                // Drop its client window anchor and masks, retaining only the
                // root coordinates established by the native observation.
                let position = state.query_root.and_then(|root| {
                    state.query.position.map(|position| XPointerObservation {
                        surface_window: root,
                        surface: crate::ROOT_POINTER_SURFACE,
                        local_x: i32::from(position.root_x),
                        local_y: i32::from(position.root_y),
                        ..position
                    })
                });
                state.query = XPointerQueryState {
                    position,
                    last_time_msec: if position.is_some() {
                        state.query.last_time_msec
                    } else {
                        0
                    },
                    ..XPointerQueryState::default()
                };
                if query_removed {
                    state
                        .query_scope
                        .0
                        .store(true, std::sync::atomic::Ordering::Release);
                }
            }
            if state.gesture_client == Some(owner) {
                state.end_gesture();
            }
            if state.pointer.is_some_and(|grab| grab.owner == owner) {
                state.end_gesture();
                state.pointer_activation = PointerActivationState::Changing;
                state.pointer = None;
                state.pointer_implicit = false;
                state.pointer_passive_detail = None;
                state.pointer_activation = PointerActivationState::Absent;
            }
            if state.keyboard.is_some_and(|grab| grab.owner == owner) {
                state.keyboard_activation = KeyboardActivationState::Changing;
                state.keyboard = None;
                state.keyboard_passive_detail = None;
                state.keyboard_activation = KeyboardActivationState::Absent;
            }
            state.buttons.retain(|grab| grab.owner != owner);
            state.keys.retain(|grab| grab.owner != owner);
            if state.server_owner == Some(owner) {
                state.server_owner = None;
                state.server_grab_waiters.notify_all();
            }
            state.pointer.is_some()
                || state.query_root.is_some()
                || !state.query_clients.is_empty()
                || state.keyboard.is_some()
                || !state.buttons.is_empty()
                || !state.keys.is_empty()
                || state.server_owner.is_some()
        });
    }
}

fn active_from_passive(grab: XPassiveInputGrab) -> XActiveInputGrab {
    XActiveInputGrab {
        owner: grab.owner,
        window: grab.window,
        owner_events: grab.owner_events,
        pointer_mode: grab.pointer_mode,
        keyboard_mode: grab.keyboard_mode,
        event_mask: grab.event_mask,
        xi_event_mask: grab.xi_event_mask,
        xi_event_mask_words: grab.xi_event_mask_words,
        route_lease: None,
    }
}

fn validate_modes(pointer: u8, keyboard: u8) -> Result<(), XInputGrabError> {
    if pointer > 1 || keyboard > 1 {
        Err(XInputGrabError::InvalidMode)
    } else {
        Ok(())
    }
}

fn patterns_overlap(a: XPassiveInputGrab, b: XPassiveInputGrab) -> bool {
    (a.detail == 0 || b.detail == 0 || a.detail == b.detail)
        && (a.modifiers == X_ANY_MODIFIER
            || b.modifiers == X_ANY_MODIFIER
            || a.modifiers == b.modifiers)
        && a.window == b.window
}

fn insert_passive(
    grabs: &mut Vec<XPassiveInputGrab>,
    grab: XPassiveInputGrab,
) -> Result<(), XInputGrabError> {
    if grabs
        .iter()
        .copied()
        .any(|existing| existing.owner != grab.owner && patterns_overlap(existing, grab))
    {
        return Err(XInputGrabError::AccessConflict);
    }
    grabs.retain(|existing| {
        !(existing.owner == grab.owner
            && existing.window == grab.window
            && existing.detail == grab.detail
            && existing.modifiers == grab.modifiers)
    });
    grabs.push(grab);
    Ok(())
}

fn remove_passive(
    grabs: &mut Vec<XPassiveInputGrab>,
    owner: u64,
    window: XResourceId,
    detail: u8,
    modifiers: u16,
) {
    grabs.retain(|grab| {
        grab.owner != owner
            || grab.window != window
            || !(detail == 0 || grab.detail == detail)
            || !(modifiers == X_ANY_MODIFIER || grab.modifiers == modifiers)
    });
}

#[path = "input_authority/tests.rs"]
mod ordered_pointer_tests;

#[path = "input_authority/tests/ordered_keyboard.rs"]
mod ordered_keyboard_tests;

#[path = "input_authority/tests/keyboard_retirement.rs"]
mod keyboard_retirement_tests;
