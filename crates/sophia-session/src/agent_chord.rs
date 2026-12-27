//! The one key chord that switches an agent's access, and Pause, which ends it.
//! Only events that Session polled from its own input devices come here.
use sophia_engine::is_modifier_keycode;
use sophia_protocol::{DeviceId, DeviceOrigin, InputEventKind, InputEventPacket};
use std::collections::BTreeSet;

const PAUSE: u32 = 119;
const SHIFT: u8 = 1 << 0;
const CONTROL: u8 = 1 << 1;
const ALT: u8 = 1 << 2;
const SUPER: u8 = 1 << 3;

fn modifier(keycode: u32) -> u8 {
    match keycode {
        42 | 54 => SHIFT,
        29 | 97 => CONTROL,
        56 | 100 => ALT,
        125 | 126 => SUPER,
        _ => 0,
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Pressed {
    Chord,
    Pause,
}

pub struct AgentChord {
    /// As `DesktopShortcutModifiers`, exactly these.
    modifiers: u8,
    keycode: u32,
    /// The announced keyboards that the host shows to be hardware.
    keyboards: BTreeSet<DeviceId>,
    held: BTreeSet<(DeviceId, u32)>,
    /// Presses that were taken here. Their repeats and releases follow.
    taken: BTreeSet<(DeviceId, u32)>,
}

impl AgentChord {
    pub fn new(modifiers: u8, keycode: u32) -> Self {
        Self {
            modifiers,
            keycode,
            keyboards: BTreeSet::new(),
            held: BTreeSet::new(),
            taken: BTreeSet::new(),
        }
    }

    /// The input was opened anew. The old devices are gone without a word, and
    /// the new ones are announced under other identities.
    pub fn forget_devices(&mut self) {
        *self = Self::new(self.modifiers, self.keycode);
    }

    fn pressed(&self, device: DeviceId, keycode: u32, on: bool, locked: bool) -> Option<Pressed> {
        // Any device may stop an agent. Only a real keyboard lets one in.
        if keycode == PAUSE && on {
            return Some(Pressed::Pause);
        }
        let modifiers = self
            .held
            .iter()
            .fold(0, |all, (_, key)| all | modifier(*key));
        (keycode == self.keycode
            && modifiers == self.modifiers
            && (on || !locked)
            && self.keyboards.contains(&device))
        .then_some(Pressed::Chord)
    }

    /// Follow the batch in order and take out what is meant for this. `press`
    /// says whether access is on after each. Modifiers always go on.
    pub fn take(
        &mut self,
        events: &mut Vec<InputEventPacket>,
        mut on: bool,
        locked: bool,
        mut press: impl FnMut(Pressed) -> bool,
    ) {
        events.retain(|event| {
            let device = event.device;
            match event.kind {
                InputEventKind::DeviceAdded {
                    keyboard: true,
                    origin: DeviceOrigin::Hardware,
                    ..
                } => {
                    self.keyboards.insert(device);
                    true
                }
                InputEventKind::DeviceRemoved => {
                    self.keyboards.remove(&device);
                    self.held.retain(|(held, _)| *held != device);
                    self.taken.retain(|(taken, _)| *taken != device);
                    true
                }
                InputEventKind::Key { keycode, pressed } if is_modifier_keycode(keycode) => {
                    if !pressed {
                        self.held.remove(&(device, keycode));
                    } else if self.keyboards.contains(&device) {
                        self.held.insert((device, keycode));
                    }
                    true
                }
                InputEventKind::Key { keycode, pressed } => {
                    let key = (device, keycode);
                    if self.taken.contains(&key) {
                        if !pressed {
                            self.taken.remove(&key);
                        }
                        return false;
                    }
                    let Some(what) = pressed
                        .then(|| self.pressed(device, keycode, on, locked))
                        .flatten()
                    else {
                        return true;
                    };
                    self.taken.insert(key);
                    on = press(what);
                    false
                }
                _ => true,
            }
        });
    }
}
