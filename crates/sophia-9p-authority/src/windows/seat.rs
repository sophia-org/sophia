//! What one seat sends to which application window. Session decides the focus
//! and the window under the pointer; this keeps the order between windows, and
//! no window hears the end of something that it never saw begin.
use std::collections::{BTreeSet, VecDeque};

use sophia_protocol::application_files::{WindowInput, WindowModifiers};
use sophia_protocol::{AuthorityRoutedInputMode, InputEventKind, Point, RoutedInputRequest};

use super::MAX_WAITING_INPUT;

/// Caps Lock and Num Lock, which stay on while no key is down.
const LOCKS: u8 = 1 << 4 | 1 << 5;

/// The calls of `WindowExport` for one window, in the order they are due.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WindowCommand {
    Focus {
        modifiers: WindowModifiers,
        group: u32,
    },
    Unfocus,
    Layout {
        group: u32,
    },
    Input(WindowInput),
    CancelPointer,
}

/// `T` names a window across all applications.
pub struct WindowSeat<T> {
    modifiers: WindowModifiers,
    group: u32,
    keyboard: Option<T>,
    /// Its Focus was given out or is held back.
    focused: bool,
    /// Keys whose press the focused window was given.
    keys: BTreeSet<u32>,
    /// The window that lost the focus and has not finished with it.
    settling: Option<T>,
    /// From the focused window's Focus on, until `settling` is done. A press in
    /// that window waits here too, and then every later step of the pointer.
    held_back: VecDeque<(T, WindowCommand)>,
    pointer: Option<T>,
    buttons: BTreeSet<u32>,
    /// Windows that did not keep up. They get nothing until they are ready.
    stalled: BTreeSet<T>,
    out: Vec<(T, WindowCommand)>,
}

impl<T: Copy + Ord> Default for WindowSeat<T> {
    fn default() -> Self {
        Self {
            modifiers: WindowModifiers::NONE,
            group: 0,
            keyboard: None,
            focused: false,
            keys: BTreeSet::new(),
            settling: None,
            held_back: VecDeque::new(),
            pointer: None,
            buttons: BTreeSet::new(),
            stalled: BTreeSet::new(),
            out: Vec::new(),
        }
    }
}

impl<T: Copy + Ord> WindowSeat<T> {
    /// What is due since the last call.
    pub fn take(&mut self) -> Vec<(T, WindowCommand)> {
        std::mem::take(&mut self.out)
    }

    /// The seat's modifiers and layout after its latest key, whoever heard it.
    pub fn keyboard(&mut self, modifiers: WindowModifiers, group: u32) {
        self.modifiers = modifiers;
        if self.group != group {
            self.group = group;
            if self.focused {
                self.tell_focused(WindowCommand::Layout { group });
            }
        }
    }

    /// Moves the focus. The new window hears nothing before the old one has
    /// `settled`, `stalled` or is `gone`.
    pub fn focus(&mut self, window: Option<T>) {
        if self.keyboard == window {
            return;
        }
        // A Focus that was still held back was never given out.
        let unheard = !self.held_back.is_empty();
        self.drop_held_back();
        if let Some(old) = self.keyboard.filter(|_| self.focused && !unheard) {
            self.out.push((old, WindowCommand::Unfocus));
            self.settling = Some(old);
        }
        self.keyboard = window;
        self.start();
    }

    /// The window has acknowledged the end of its focus.
    pub fn settled(&mut self, window: T) {
        if self.settling == Some(window) {
            self.settling = None;
            self.out.extend(self.held_back.drain(..));
        }
    }

    /// The window refused input because it did not keep up. Its leases ended.
    pub fn stalled(&mut self, window: T) {
        self.stalled.insert(window);
        self.forget(window);
    }

    /// A stalled window takes input again. Nothing it missed is repeated.
    pub fn ready(&mut self, window: T) {
        if self.stalled.remove(&window) && self.keyboard == Some(window) {
            self.start();
        }
    }

    pub fn gone(&mut self, window: T) {
        self.stalled.remove(&window);
        self.forget(window);
        if self.keyboard == Some(window) {
            self.keyboard = None;
        }
    }

    /// Whether an event that nobody at the seat made reaches the window at once
    /// as meant: it has the focus and keeps up, and no key, button or modifier
    /// is down that the event would mix with. Caps Lock and Num Lock may be on.
    pub fn accepts(&self, window: T) -> bool {
        self.keyboard == Some(window)
            && self.focused
            && self.settling.is_none()
            && self.modifiers.bits() & !LOCKS == 0
            && self.keys.is_empty()
            && self.buttons.is_empty()
    }

    /// One routed event, after `keyboard` took the state that it leaves behind.
    /// `window` is where Engine sends it.
    pub fn route(
        &mut self,
        window: T,
        request: &RoutedInputRequest,
        mode: AuthorityRoutedInputMode,
    ) {
        let repeat = match mode {
            AuthorityRoutedInputMode::Deliver => false,
            AuthorityRoutedInputMode::Repeat => true,
            AuthorityRoutedInputMode::StateOnly
            | AuthorityRoutedInputMode::PointerCursorContext { .. } => return,
        };
        let modifiers = self.modifiers;
        if let InputEventKind::Key { keycode, pressed } = request.kind {
            if self.keyboard == Some(window) {
                self.key(keycode, pressed, repeat);
            }
            return;
        }
        let Some((x, y)) = pixel(request.local_position) else {
            return;
        };
        let input = match request.kind {
            InputEventKind::PointerMotion => WindowInput::Motion { x, y },
            InputEventKind::PointerButton { button, pressed } => WindowInput::Button {
                code: button,
                pressed,
                modifiers,
                x,
                y,
            },
            InputEventKind::PointerAxis {
                horizontal_v120,
                vertical_v120,
            } => WindowInput::Scroll {
                x: horizontal_v120,
                y: vertical_v120,
            },
            _ => return,
        };
        if !input.is_valid() {
            return;
        }
        let entered = self.pointer != Some(window);
        if entered {
            self.leave();
            if self.stalled.contains(&window) {
                return;
            }
            self.pointer = Some(window);
            self.give(window, WindowInput::Enter { x, y });
            // There was no room for it, so nothing may follow it.
            if self.pointer != Some(window) {
                return;
            }
        }
        match input {
            // Enter has said where the pointer is.
            WindowInput::Motion { .. } if entered => return,
            WindowInput::Button { code, pressed, .. } => {
                let known = if pressed {
                    self.buttons.insert(code)
                } else {
                    self.buttons.remove(&code)
                };
                if !known {
                    return;
                }
            }
            _ => {}
        }
        self.give(window, input);
    }

    /// The pointer is over no application window.
    pub fn leave(&mut self) {
        if let Some(old) = self.pointer.take() {
            if self.buttons.is_empty() {
                self.give(old, WindowInput::Leave);
            } else {
                self.buttons.clear();
                self.point(old, WindowCommand::CancelPointer);
            }
        }
    }

    fn give(&mut self, window: T, input: WindowInput) {
        self.point(window, WindowCommand::Input(input));
    }

    /// One step of the pointer. A press does not overtake the Focus of its
    /// window, and nothing overtakes a press that waits.
    fn point(&mut self, window: T, command: WindowCommand) {
        let press = matches!(
            command,
            WindowCommand::Input(WindowInput::Button { pressed: true, .. })
        );
        let before_focus = press && self.focused && self.keyboard == Some(window);
        if self.settling.is_some() && (before_focus || self.pointer_waits()) {
            self.hold_back(window, command);
        } else {
            self.out.push((window, command));
        }
    }

    fn pointer_waits(&self) -> bool {
        self.held_back.iter().any(|(_, command)| match command {
            WindowCommand::Input(input) => !matches!(input, WindowInput::Key { .. }),
            WindowCommand::CancelPointer => true,
            _ => false,
        })
    }

    fn key(&mut self, code: u32, pressed: bool, repeat: bool) {
        let input = WindowInput::Key {
            code,
            pressed,
            repeat,
            modifiers: self.modifiers,
        };
        if !self.focused || !input.is_valid() {
            return;
        }
        // Only a key that went down here repeats or comes up here.
        let ours = match (pressed, repeat) {
            (true, false) => self.keys.insert(code),
            (true, true) => self.keys.contains(&code),
            (false, _) => self.keys.remove(&code),
        };
        if ours {
            self.tell_focused(WindowCommand::Input(input));
        }
    }

    fn start(&mut self) {
        self.keys.clear();
        self.focused = self
            .keyboard
            .is_some_and(|window| !self.stalled.contains(&window));
        if self.focused {
            self.tell_focused(WindowCommand::Focus {
                modifiers: self.modifiers,
                group: self.group,
            });
        }
    }

    fn tell_focused(&mut self, command: WindowCommand) {
        let Some(window) = self.keyboard else {
            return;
        };
        if self.settling.is_none() {
            self.out.push((window, command));
        } else {
            self.hold_back(window, command);
        }
    }

    fn hold_back(&mut self, window: T, command: WindowCommand) {
        const fn moves(command: &WindowCommand) -> bool {
            matches!(command, WindowCommand::Input(WindowInput::Motion { .. }))
        }
        // Only the last of several positions counts.
        if let Some((last, waiting)) = self.held_back.back_mut()
            && *last == window
            && moves(waiting)
            && moves(&command)
        {
            *waiting = command;
        } else if self.held_back.len() < MAX_WAITING_INPUT {
            self.held_back.push_back((window, command));
        } else {
            // As a full window does: all of it is dropped, this too, and focus
            // is anew.
            self.held_back.push_back((window, command));
            self.drop_held_back();
            self.start();
        }
    }

    /// The first step of the pointer that waits is a press in the focused
    /// window, which has heard its Enter. So that is the window to tell.
    fn drop_held_back(&mut self) {
        let waited = self.pointer_waits();
        self.held_back.clear();
        if waited {
            self.pointer = None;
            self.buttons.clear();
            if let Some(window) = self.keyboard {
                self.out.push((window, WindowCommand::CancelPointer));
            }
        }
    }

    fn forget(&mut self, window: T) {
        if self.keyboard == Some(window) {
            self.focused = false;
            self.keys.clear();
            if self.pointer_waits() {
                self.pointer = None;
                self.buttons.clear();
            }
            self.held_back.clear();
        }
        self.held_back.retain(|(waiting, _)| *waiting != window);
        if self.pointer == Some(window) {
            self.pointer = None;
            self.buttons.clear();
        }
        self.settled(window);
    }
}

/// Whole window-local pixels, as the X frontend counts them.
fn pixel(at: Point) -> Option<(i32, i32)> {
    let whole = |value: f64| {
        let value = value.floor();
        (f64::from(i32::MIN)..=f64::from(i32::MAX))
            .contains(&value)
            .then_some(value as i32)
    };
    Some((whole(at.x)?, whole(at.y)?))
}
