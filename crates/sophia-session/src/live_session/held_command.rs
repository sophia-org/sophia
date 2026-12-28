//! The media key whose command repeats while it is held (t430).
//!
//! It sees the events of the seat's own devices alone. An agent's keys go to a
//! window and never here, so they neither start a repeat nor stop one.

use super::*;
use sophia_protocol::{InputEventKind, InputEventPacket};

/// Ten steps a second, whatever rate the profile gives.
const SHORTEST_INTERVAL_MSEC: u64 = 100;
/// More keys than a person holds. The oldest is forgotten.
const KEYS: usize = 16;

#[derive(Default)]
pub(super) struct HeldCommand {
    down: Vec<(DeviceId, u32)>,
    repeating: Option<Repeating>,
}

struct Repeating {
    device: DeviceId,
    key: u32,
    command: Arc<SessionApplicationSpec>,
    interval_msec: u64,
    next_msec: u64,
}

impl HeldCommand {
    /// Before any of these events is routed.
    pub(super) fn observe(&mut self, events: &[InputEventPacket]) {
        for event in events {
            match event.kind {
                InputEventKind::Key { keycode, .. }
                    if sophia_engine::is_modifier_keycode(keycode) =>
                {
                    self.stop();
                }
                InputEventKind::Key { keycode, pressed } => {
                    let key = (event.device, keycode);
                    if !pressed {
                        self.let_go(|held| held == key);
                    } else if !self.down.contains(&key) {
                        if self.down.len() == KEYS {
                            self.down.remove(0);
                        }
                        self.down.push(key);
                    }
                }
                InputEventKind::DeviceRemoved => self.let_go(|(device, _)| device == event.device),
                _ => {}
            }
        }
    }

    fn let_go(&mut self, gone: impl Fn((DeviceId, u32)) -> bool) {
        self.down.retain(|key| !gone(*key));
        self.repeating
            .take_if(|repeating| gone((repeating.device, repeating.key)));
    }

    /// A key that is down now repeats nothing until it is pressed again.
    pub(super) fn stop(&mut self) {
        *self = Self::default();
    }

    /// The key's bind fired. It takes over from the one that repeated before.
    pub(super) fn fired(
        &mut self,
        key: u32,
        command: Arc<SessionApplicationSpec>,
        timing: sophia_config::RepeatConfig,
        now_msec: u64,
    ) {
        let held = self.down.iter().rev().find(|(_, down)| *down == key);
        self.repeating = held.map(|(device, _)| Repeating {
            device: *device,
            key,
            command,
            interval_msec: timing.interval_msec.max(SHORTEST_INTERVAL_MSEC),
            next_msec: now_msec.saturating_add(timing.delay_msec),
        });
    }

    /// One step, if it is due. Steps that a late owner missed are dropped.
    pub(super) fn due(&mut self, now_msec: u64) -> Option<(u32, Arc<SessionApplicationSpec>)> {
        let repeating = self
            .repeating
            .as_mut()
            .filter(|repeating| repeating.next_msec <= now_msec)?;
        repeating.next_msec = now_msec.saturating_add(repeating.interval_msec);
        Some((repeating.key, Arc::clone(&repeating.command)))
    }

    /// Nothing to wait for unless a marked key is held.
    pub(super) fn wait(&self, now_msec: u64) -> Option<Duration> {
        self.repeating
            .as_ref()
            .map(|repeating| Duration::from_millis(repeating.next_msec.saturating_sub(now_msec)))
    }
}

/// The key of the marked bind that `action` belongs to. None if an unmarked
/// bind starts the same application: that one needs its launch record.
pub(super) fn repeating_key(
    shortcuts: &sophia_config::DesktopShortcutCandidate,
    is_action: impl Fn(&str) -> bool,
) -> Option<u32> {
    let mut binds = shortcuts.bindings.iter().filter(|binding| {
        matches!(&binding.target,
            sophia_config::DesktopShortcutTarget::LaunchApplication(name) if is_action(name))
    });
    let first = binds.next().filter(|binding| binding.repeat)?;
    if binds.next().is_some() {
        return None;
    }
    sophia_config::desktop_shortcut_evdev_keycode(&first.chord.trigger)
}
