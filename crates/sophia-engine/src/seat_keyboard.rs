//! The one keyboard state of a seat (t386): which keys its devices hold, the
//! modifiers and the active layout group.
//!
//! Every observed key goes in once, before any consumer decides whether it
//! wants it, so a layout change made in a launcher or under a consumed shortcut
//! is the same change for everyone. Consumers read snapshots and never advance
//! it. Compose is not here: it belongs to the destination of the text.
//!
//! The launcher, the lock and the text trial are built on it. The lock keeps its
//! own instance, so no key typed there reaches the desktop's. The X frontend
//! still keeps its own mapper.
use std::collections::{BTreeMap, BTreeSet};

use sophia_protocol::DeviceId;
use xkbcommon::xkb;

/// The highest evdev key code a native key record can carry.
const LAST_KEYCODE: u32 = 767;
/// Where the XKB data puts Level 5. The library has no name for it.
const LEVEL_5: &str = "Mod3";

/// What a key maps with, beside the keymap itself.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct SeatKeySnapshot {
    /// The mask of `docs/native-application-files.md#focus`: bit 0 Shift,
    /// 1 Control, 2 Alt, 3 Logo, 4 Caps Lock, 5 Num Lock, 6 Level 3,
    /// 7 Level 5.
    pub modifiers: u8,
    /// The index of the active layout among the keymap's groups.
    pub group: u32,
}

/// One change of a key for the seat as a whole. An X event states what was in
/// effect before it, and a native record what is in effect after it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SeatKeyTransition {
    pub before: SeatKeySnapshot,
    pub after: SeatKeySnapshot,
}

pub struct SeatKeyboard {
    state: xkb::State,
    /// The devices that hold each key. No entry is empty.
    held: BTreeMap<u32, BTreeSet<DeviceId>>,
}

impl SeatKeyboard {
    pub fn new(
        rules: &str,
        model: &str,
        layout: &str,
        variant: &str,
        options: &str,
    ) -> Result<Self, &'static str> {
        let keymap = xkb::Keymap::new_from_names(
            &xkb::Context::new(xkb::CONTEXT_NO_FLAGS),
            rules,
            model,
            layout,
            variant,
            Some(options.to_owned()),
            xkb::KEYMAP_COMPILE_NO_FLAGS,
        )
        .ok_or("seat keymap unavailable")?;
        Ok(Self {
            state: xkb::State::new(&keymap),
            held: BTreeMap::new(),
        })
    }

    pub(crate) fn state(&self) -> &xkb::State {
        &self.state
    }

    /// The keymap as XKB text, with every configured layout as a group.
    pub fn keymap_text(&self) -> String {
        self.state
            .get_keymap()
            .get_as_string(xkb::KEYMAP_FORMAT_TEXT_V1)
    }

    pub fn snapshot(&self) -> SeatKeySnapshot {
        let modifiers = [
            xkb::MOD_NAME_SHIFT,
            xkb::MOD_NAME_CTRL,
            xkb::MOD_NAME_ALT,
            xkb::MOD_NAME_LOGO,
            xkb::MOD_NAME_CAPS,
            xkb::MOD_NAME_NUM,
            xkb::MOD_NAME_ISO_LEVEL3_SHIFT,
            LEVEL_5,
        ];
        let active = |name| {
            self.state
                .mod_name_is_active(name, xkb::STATE_MODS_EFFECTIVE)
        };
        SeatKeySnapshot {
            modifiers: (0..)
                .zip(modifiers)
                .fold(0, |mask, (bit, name)| mask | u8::from(active(name)) << bit),
            group: self.state.serialize_layout(xkb::STATE_LAYOUT_EFFECTIVE),
        }
    }

    /// The selected layout, without a group that only a held key gives.
    pub fn locked_layout(&self) -> u32 {
        self.state.serialize_layout(xkb::STATE_LAYOUT_LOCKED)
    }

    /// Takes one key of one device. `None` if nothing changed for the seat:
    /// another device holds the key too, the device repeats itself, or the
    /// code is out of range.
    pub fn key(
        &mut self,
        device: DeviceId,
        keycode: u32,
        pressed: bool,
    ) -> Option<SeatKeyTransition> {
        if !(1..=LAST_KEYCODE).contains(&keycode) {
            return None;
        }
        if pressed {
            let holders = self.held.entry(keycode).or_default();
            let first = holders.is_empty();
            holders.insert(device);
            return first.then(|| self.advance(keycode, xkb::KeyDirection::Down));
        }
        let holders = self.held.get_mut(&keycode)?;
        holders.remove(&device);
        if !holders.is_empty() {
            return None;
        }
        self.held.remove(&keycode);
        Some(self.advance(keycode, xkb::KeyDirection::Up))
    }

    /// Releases what a departed device alone held, by rising key code.
    pub fn remove_device(&mut self, device: DeviceId) -> Vec<(u32, SeatKeyTransition)> {
        let held: Vec<_> = self.held.keys().copied().collect();
        held.into_iter()
            .filter_map(|keycode| Some((keycode, self.key(device, keycode, false)?)))
            .collect()
    }

    /// Forgets held keys and latches, for a seat whose releases will never
    /// come. Locks and the selected layout stay.
    pub fn release_all(&mut self) {
        let mods = self.state.serialize_mods(xkb::STATE_MODS_LOCKED);
        let layout = self.state.serialize_layout(xkb::STATE_LAYOUT_LOCKED);
        self.held.clear();
        // A new state also drops XKB's own count of presses.
        self.state = xkb::State::new(&self.state.get_keymap());
        self.state.update_mask(0, 0, mods, 0, 0, layout);
    }

    /// Selects a layout group. It stays selected, as after a layout key.
    pub fn select_group(&mut self, group: u32) {
        let depressed = self.state.serialize_mods(xkb::STATE_MODS_DEPRESSED);
        let latched = self.state.serialize_mods(xkb::STATE_MODS_LATCHED);
        let locked = self.state.serialize_mods(xkb::STATE_MODS_LOCKED);
        self.state
            .update_mask(depressed, latched, locked, 0, 0, group);
    }

    fn advance(&mut self, keycode: u32, direction: xkb::KeyDirection) -> SeatKeyTransition {
        let before = self.snapshot();
        self.state
            .update_key(xkb::Keycode::new(keycode + 8), direction);
        SeatKeyTransition {
            before,
            after: self.snapshot(),
        }
    }
}
