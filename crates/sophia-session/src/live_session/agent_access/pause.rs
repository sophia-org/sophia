//! While the person uses the desktop, an agent has to wait, and look anew after it.
use super::*;

/// How far the pointer has to come from where it was last counted, in logical
/// pixels. A mouse on an unsteady table is nobody's input.
const MOVED: f64 = 3.0;

/// The person's input, also while access is off.
#[derive(Default)]
pub(super) struct Person {
    last: Option<Instant>,
    /// Keys and buttons that are down, by their evdev codes.
    held: std::collections::BTreeSet<(DeviceId, u32)>,
    at: Option<Point>,
}

impl Person {
    /// Whether any of these counts as the person's.
    pub(super) fn follow(&mut self, events: &[InputEventPacket]) -> bool {
        let mut counts = false;
        for event in events {
            counts |= match event.kind {
                InputEventKind::Key {
                    keycode: code,
                    pressed,
                }
                | InputEventKind::PointerButton {
                    button: code,
                    pressed,
                } => {
                    if pressed {
                        self.held.insert((event.device, code));
                    } else {
                        self.held.remove(&(event.device, code));
                    }
                    true
                }
                InputEventKind::PointerAxis { .. } => true,
                InputEventKind::PointerMotion => self.moved(event.global_position),
                InputEventKind::DeviceAdded { .. } => false,
                // Its releases never come.
                InputEventKind::DeviceRemoved => {
                    let before = self.held.len();
                    self.held.retain(|(device, _)| *device != event.device);
                    self.held.len() != before
                }
            };
        }
        if counts {
            self.touch();
        }
        counts
    }

    /// The distance and not the length of the way, which trembling adds up.
    fn moved(&mut self, to: Option<Point>) -> bool {
        let Some(to) = to else { return true };
        let from = *self.at.get_or_insert(to);
        let moved = (to.x - from.x).hypot(to.y - from.y) >= MOVED;
        if moved {
            self.at = Some(to);
        }
        moved
    }

    fn touch(&mut self) {
        self.last = Some(Instant::now());
    }

    pub(super) fn forget_devices(&mut self) {
        if !std::mem::take(&mut self.held).is_empty() {
            self.touch();
        }
    }

    fn uses(&self, quiet: Duration) -> bool {
        !self.held.is_empty() || self.last.is_some_and(|at| at.elapsed() < quiet)
    }
}

impl AgentAccess {
    /// Begins or ends the agent's pause, by what the person did last.
    pub(super) fn rest(&mut self) {
        let Some(on) = &mut self.on else { return };
        // To the agent a window that is kept from it looks like a person who types.
        let paused = on.kept || self.person.uses(self.settings.quiet);
        if paused == on.paused {
            return;
        }
        on.paused = paused;
        on.service.pause(paused);
        self.log(if paused { "paused" } else { "resumed" });
        self.tell();
    }

    /// Whether a window that is kept from agents has the focus. Its leaving counts
    /// as input, so that the pause after it is as long as any other.
    pub(super) fn keep(&mut self, kept: bool) {
        let Some(on) = &mut self.on else { return };
        if std::mem::replace(&mut on.kept, kept) && !kept {
            self.person.touch();
        }
        self.rest();
    }

    /// When the pause ends if nothing else happens.
    pub(super) fn rested(&self) -> Option<Instant> {
        let on = self.on.as_ref().filter(|on| on.paused && !on.kept)?;
        // What it held comes up in the next turn.
        if on.holding.is_some() {
            return Some(Instant::now());
        }
        let last = self.person.last.filter(|_| self.person.held.is_empty())?;
        last.checked_add(self.settings.quiet)
    }
}
