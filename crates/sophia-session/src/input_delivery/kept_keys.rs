//! Keys that no focus or grab of a client may take out of the window that
//! Session chose. A key keeps from its press to its release what it was then.
use crate::session_keyboard::SESSION_CLIENT_PRESSED_KEY_CAPACITY;
use sophia_protocol::{
    AuthorityRoutedInput, AuthorityRoutedInputMode, AuthorityRoutedInputOrigin, DeviceId,
    InputEventKind, SurfaceId,
};
use std::cell::{Cell, RefCell};

#[derive(Default)]
pub(super) struct KeptKeys {
    on: Cell<bool>,
    /// The keys pressed so. The session's own record of pressed keys has the
    /// same bound, and what exceeds that ends the control epoch.
    pressed: RefCell<Vec<(SurfaceId, DeviceId, u32)>>,
}

impl KeptKeys {
    pub(super) fn keep(&self, on: bool) {
        self.on.set(on);
    }

    pub(super) fn forget(&self, surface: SurfaceId) {
        self.pressed.borrow_mut().retain(|key| key.0 != surface);
    }

    pub(super) fn clear(&self) {
        self.pressed.borrow_mut().clear();
    }

    pub(super) fn mark(&self, route: &mut AuthorityRoutedInput) {
        let request = &route.request;
        let InputEventKind::Key { keycode, pressed } = request.kind else {
            return;
        };
        if route.origin != AuthorityRoutedInputOrigin::Physical {
            return;
        }
        let key = (request.target_surface, request.device, keycode);
        let mut keys = self.pressed.borrow_mut();
        let mut kept = keys.contains(&key);
        if !pressed || route.mode != AuthorityRoutedInputMode::Repeat {
            keys.retain(|held| *held != key);
            if pressed {
                kept = self.on.get();
                if kept && keys.len() < SESSION_CLIENT_PRESSED_KEY_CAPACITY {
                    keys.push(key);
                }
            }
        }
        if kept {
            route.origin = AuthorityRoutedInputOrigin::PhysicalKept;
        }
    }
}

#[path = "../../tests/support/kept_keys.rs"]
mod tests;
