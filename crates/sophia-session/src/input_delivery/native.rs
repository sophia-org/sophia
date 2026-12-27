//! Routed input for native windows, which the owner loop itself delivers: an
//! event that one takes is settled at once, through the same ledger as X's.
use crate::namespace_launch::native_windows::NativeWindows;
use sophia_9p_authority::windows::WindowInputs;
use sophia_engine::{KEYBOARD_FOCUS_HANDOFF_CAPACITY, SeatKeySnapshot};
use sophia_protocol::application_files::WindowModifiers;
use sophia_protocol::{
    AuthorityClientInputDelivery, AuthorityInputDeliveryId, AuthorityInputDeliveryOutcome,
    AuthorityInputDeliveryTicket, AuthorityRoutedInput, AuthorityRoutedInputMode, InputEventKind,
};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, VecDeque};
use std::rc::Rc;
use std::sync::mpsc::Sender;

pub(super) struct NativeInput {
    windows: Rc<RefCell<WindowInputs>>,
    deliveries: Sender<AuthorityClientInputDelivery>,
    wake: sophia_wake::Notifier,
    tickets: RefCell<BTreeMap<AuthorityInputDeliveryId, AuthorityInputDeliveryTicket>>,
    /// The state after each late key: one may wait until a focus change is
    /// through, and then means what it meant when it was typed.
    keys: RefCell<VecDeque<(u64, SeatKeySnapshot)>>,
    state: Cell<SeatKeySnapshot>,
    outside: Cell<bool>,
}

impl NativeInput {
    pub(super) fn new(
        windows: Rc<RefCell<WindowInputs>>,
        deliveries: Sender<AuthorityClientInputDelivery>,
        wake: sophia_wake::Notifier,
    ) -> Self {
        Self {
            windows,
            deliveries,
            wake,
            tickets: RefCell::default(),
            keys: RefCell::default(),
            state: Cell::default(),
            outside: Cell::default(),
        }
    }

    pub(super) fn keyboard(&self, serial: u64, state: SeatKeySnapshot) {
        let mut keys = self.keys.borrow_mut();
        if keys.len() == KEYBOARD_FOCUS_HANDOFF_CAPACITY {
            keys.pop_front();
        }
        keys.push_back((serial, state));
        self.apply(state);
        self.state.set(state);
    }

    pub(super) fn settle(&self, state: SeatKeySnapshot, outside: Option<bool>, held: bool) {
        if self.state.replace(state) != state {
            self.apply(state);
        }
        self.outside.set(outside.unwrap_or(self.outside.get()));
        if self.outside.get() && !held {
            self.leave();
        }
    }

    pub(super) fn accepts(&self, surface: sophia_protocol::SurfaceId) -> bool {
        self.windows.borrow().accepts(surface)
    }

    pub(super) fn leave(&self) {
        self.windows.borrow_mut().leave();
    }

    /// False for an event that is for no native window.
    pub(super) fn take(&self, route: &AuthorityRoutedInput) -> bool {
        let request = &route.request;
        let then = match request.kind {
            InputEventKind::Key { .. } if route.mode == AuthorityRoutedInputMode::Deliver => {
                let keys = self.keys.borrow();
                let mut late = keys.iter().rev();
                late.find(|(serial, _)| *serial == request.serial)
                    .map(|(_, state)| *state)
                    .filter(|state| *state != self.state.get())
            }
            _ => None,
        };
        if let Some(then) = then {
            self.apply(then);
        }
        let taken = self.windows.borrow_mut().route(request, route.mode);
        if then.is_some() {
            self.apply(self.state.get());
        }
        if let Some(delivery) = route.delivery.filter(|_| taken) {
            let ticket = AuthorityInputDeliveryTicket {
                delivery,
                surface: request.target_surface,
                seat: request.seat,
                control_epoch: 0,
                admitted_at: std::time::Instant::now(),
                client: None,
            };
            self.tickets.borrow_mut().insert(delivery, ticket);
            // The owner that holds the other end is also the caller.
            let _ = self.deliveries.send(AuthorityClientInputDelivery {
                client: NativeWindows::ANY_CLIENT,
                delivery,
                outcome: AuthorityInputDeliveryOutcome::Flushed,
            });
            self.wake.notify();
        }
        taken
    }

    pub(super) fn ticket(
        &self,
        id: AuthorityInputDeliveryId,
    ) -> Option<AuthorityInputDeliveryTicket> {
        self.tickets.borrow().get(&id).copied()
    }

    pub(super) fn settled(&self, id: AuthorityInputDeliveryId) -> bool {
        self.tickets.borrow_mut().remove(&id).is_some()
    }

    fn apply(&self, state: SeatKeySnapshot) {
        let modifiers = WindowModifiers::new(state.modifiers);
        self.windows.borrow_mut().keyboard(modifiers, state.group);
    }
}
