use xkbcommon::xkb;

mod keymap;

pub use keymap::{
    XCoreKeyboardMap, XKeyboardMapRefusal, XkbKeyGroup, XkbKeyGroups, XkbKeyType,
    XkbKeymapSnapshot, XkbTypeEntry,
};

pub const XKB_RMLVO_FIELD_MAX_BYTES: usize = 128;
pub const XKB_DEFAULT_REPEAT_DELAY_MSEC: u16 = 660;
pub const XKB_DEFAULT_REPEAT_INTERVAL_MSEC: u16 = 40;

/// The keyboard's part of an X event state: eight modifiers and the group.
pub(crate) const X_KEYBOARD_STATE_MASK: u16 = 0x60ff;

/// The layout group in an X event state.
pub(crate) const fn x_state_group(state: u16) -> u8 {
    (state >> 13 & 3) as u8
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct XkbRmlvoConfig {
    pub rules: String,
    pub model: String,
    pub layout: String,
    pub variant: String,
    pub options: String,
}

impl Default for XkbRmlvoConfig {
    fn default() -> Self {
        Self {
            rules: "evdev".to_owned(),
            model: "pc105".to_owned(),
            layout: "us".to_owned(),
            variant: String::new(),
            options: String::new(),
        }
    }
}

impl XkbRmlvoConfig {
    pub fn validate(&self) -> Result<(), XkbKeyboardError> {
        for value in [
            &self.rules,
            &self.model,
            &self.layout,
            &self.variant,
            &self.options,
        ] {
            if value.len() > XKB_RMLVO_FIELD_MAX_BYTES || value.as_bytes().contains(&0) {
                return Err(XkbKeyboardError::InvalidConfiguration);
            }
        }
        if self.rules.is_empty() || self.model.is_empty() || self.layout.is_empty() {
            return Err(XkbKeyboardError::InvalidConfiguration);
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum XkbKeyboardError {
    InvalidConfiguration,
    KeymapCompilationFailed,
}

impl core::fmt::Display for XkbKeyboardError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str(match self {
            Self::InvalidConfiguration => "invalid XKB RMLVO configuration",
            Self::KeymapCompilationFailed => "XKB keymap compilation failed",
        })
    }
}

impl std::error::Error for XkbKeyboardError {}

fn compile_keymap(config: &XkbRmlvoConfig) -> Result<xkb::Keymap, XkbKeyboardError> {
    config.validate()?;
    let context = xkb::Context::new(xkb::CONTEXT_NO_FLAGS | xkb::CONTEXT_NO_ENVIRONMENT_NAMES);
    xkb::Keymap::new_from_names(
        &context,
        &config.rules,
        &config.model,
        &config.layout,
        &config.variant,
        Some(config.options.clone()),
        xkb::KEYMAP_COMPILE_NO_FLAGS,
    )
    .ok_or(XkbKeyboardError::KeymapCompilationFailed)
}

pub struct XkbKeyboardState {
    state: xkb::State,
    // Keys submitted to this state, not effective modifiers or hardware
    // observations: an ordinary key has no modifier bit, and a released lock
    // key may leave one set. Native integration must send first/final edges only.
    down: [u64; 4],
    // Written before the C state changes. An interrupted update permanently
    // leaves private cleanup without evidence; a later key cannot repair it.
    physical_known: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum XkbPhysicalKeyState {
    Released,
    Held,
    Unavailable,
    InvalidKey,
}

/// Components read from one actual XKB state, before or after an ordered edge.
/// Kept separate from the effective modifier mask: a lock is not a held key.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct XkbOrderedState {
    components: [u32; 13],
}

impl XkbOrderedState {
    pub(crate) fn components(self) -> [u32; 13] {
        self.components
    }

    pub(crate) fn changed_from(self, before: Self) -> u16 {
        self.components
            .iter()
            .zip(before.components)
            .enumerate()
            .fold(0, |mask, (index, (after, before))| {
                mask | (u16::from(*after != before) << index)
            })
    }
}

impl core::fmt::Debug for XkbKeyboardState {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter
            .debug_struct("XkbKeyboardState")
            .finish_non_exhaustive()
    }
}

impl XkbKeyboardState {
    pub fn new(config: &XkbRmlvoConfig) -> Result<Self, XkbKeyboardError> {
        let keymap = compile_keymap(config)?;
        Ok(Self {
            state: xkb::State::new(&keymap),
            down: [0; 4],
            physical_known: true,
        })
    }

    /// Selects the layout the seat had selected; held keys stay as they are.
    pub(crate) fn select_layout(&mut self, layout: u32) {
        if self.state.serialize_layout(xkb::STATE_LAYOUT_LOCKED) != layout {
            self.state.update_mask(
                self.state.serialize_mods(xkb::STATE_MODS_DEPRESSED),
                self.state.serialize_mods(xkb::STATE_MODS_LATCHED),
                self.state.serialize_mods(xkb::STATE_MODS_LOCKED),
                self.state.serialize_layout(xkb::STATE_LAYOUT_DEPRESSED),
                self.state.serialize_layout(xkb::STATE_LAYOUT_LATCHED),
                layout,
            );
        }
    }

    pub fn map_evdev_key(&mut self, evdev_keycode: u32, pressed: bool) -> Option<(u8, u16)> {
        let x_keycode = evdev_keycode
            .checked_add(8)
            .and_then(|keycode| u8::try_from(keycode).ok().filter(|keycode| *keycode >= 8))?;
        let state = self.event_state();
        let index = usize::from(x_keycode) / 64;
        let bit = 1u64 << (x_keycode % 64);
        let was_down = self.down[index] & bit != 0;
        // xkb_state_update_key requires balanced down/up calls. Preserve
        // ordinary behavior on duplicates, but never certify cleanup from
        // a bitmap after violating that requirement (modifiers may stick).
        let was_known = self.physical_known && was_down != pressed;
        self.physical_known = false;
        self.state.update_key(
            xkb::Keycode::new(u32::from(x_keycode)),
            if pressed {
                xkb::KeyDirection::Down
            } else {
                xkb::KeyDirection::Up
            },
        );
        let slot = &mut self.down[index];
        if pressed {
            *slot |= bit;
        } else {
            *slot &= !bit;
        }
        self.physical_known = was_known;
        Some((x_keycode, state))
    }

    /// Source state for cleanup under the native owner's retained runner.
    /// This does not identify that owner or prove common/recipient settlement.
    #[allow(dead_code)] // The native keyboard integration will consume this.
    pub(crate) fn physical_key_state(&self, key: u8) -> XkbPhysicalKeyState {
        if key < 8 {
            XkbPhysicalKeyState::InvalidKey
        } else if !self.physical_known {
            XkbPhysicalKeyState::Unavailable
        } else if self.down[usize::from(key) / 64] & (1u64 << (key % 64)) != 0 {
            XkbPhysicalKeyState::Held
        } else {
            XkbPhysicalKeyState::Released
        }
    }

    pub fn modifier_mask(&self) -> u16 {
        u16::try_from(self.state.serialize_mods(xkb::STATE_MODS_EFFECTIVE) & 0xff).unwrap_or(0)
    }

    /// The state field of an X event: the modifiers, and the layout group in
    /// bits 13 and 14. A grab matches on `modifier_mask` alone.
    pub fn event_state(&self) -> u16 {
        let group = self.state.serialize_layout(xkb::STATE_LAYOUT_EFFECTIVE) & 3;
        self.modifier_mask() | (group as u16) << 13
    }

    /// No mutation or allocation. An interrupted physical history does not
    /// acquire a fresh claim of currentness merely by serializing modifiers.
    pub(crate) fn ordered_state(&self) -> Option<XkbOrderedState> {
        self.physical_known.then(|| {
            // The X11 modifier domain is the eight real modifier bits.
            // Sophia's wire contract has an empty group compatibility map
            // and zero InternalMods/IgnoreLockMods (and no setters for them).
            // Under that contract all five derived modifier states equal
            // effective modifiers. They still have distinct change bits.
            let effective = self.state.serialize_mods(xkb::STATE_MODS_EFFECTIVE) & 0xff;
            XkbOrderedState {
                components: [
                    effective,
                    self.state.serialize_mods(xkb::STATE_MODS_DEPRESSED) & 0xff,
                    self.state.serialize_mods(xkb::STATE_MODS_LATCHED) & 0xff,
                    self.state.serialize_mods(xkb::STATE_MODS_LOCKED) & 0xff,
                    self.state.serialize_layout(xkb::STATE_LAYOUT_EFFECTIVE),
                    self.state.serialize_layout(xkb::STATE_LAYOUT_DEPRESSED),
                    self.state.serialize_layout(xkb::STATE_LAYOUT_LATCHED),
                    self.state.serialize_layout(xkb::STATE_LAYOUT_LOCKED),
                    effective,
                    effective,
                    effective,
                    effective,
                    effective,
                ],
            }
        })
    }
}

impl Default for XkbKeyboardState {
    fn default() -> Self {
        Self::new(&XkbRmlvoConfig::default())
            .expect("the deterministic evdev/pc105/us XKB keymap must compile")
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct XCoreKeyboardMapper {
    shift: u8,
    control: u8,
    alt: u8,
    caps_lock: bool,
    num_lock: bool,
}

impl XCoreKeyboardMapper {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_locks(caps_lock: bool, num_lock: bool) -> Self {
        Self {
            caps_lock,
            num_lock,
            ..Self::default()
        }
    }

    pub fn map_evdev_key(&mut self, evdev_keycode: u32, pressed: bool) -> Option<(u8, u16)> {
        if evdev_keycode == 0 {
            return None;
        }
        let state = self.modifier_mask();
        match evdev_keycode {
            42 => update_modifier_bit(&mut self.shift, 1, pressed),
            54 => update_modifier_bit(&mut self.shift, 2, pressed),
            29 => update_modifier_bit(&mut self.control, 1, pressed),
            97 => update_modifier_bit(&mut self.control, 2, pressed),
            56 => update_modifier_bit(&mut self.alt, 1, pressed),
            100 => update_modifier_bit(&mut self.alt, 2, pressed),
            58 if pressed => self.caps_lock = !self.caps_lock,
            69 if pressed => self.num_lock = !self.num_lock,
            _ => {}
        }
        let x_keycode = evdev_keycode
            .checked_add(8)
            .and_then(|keycode| u8::try_from(keycode).ok().filter(|keycode| *keycode >= 8))?;
        Some((x_keycode, state))
    }

    pub fn modifier_mask(self) -> u16 {
        u16::from(self.shift > 0)
            | (u16::from(self.caps_lock) << 1)
            | (u16::from(self.control > 0) << 2)
            | (u16::from(self.alt > 0) << 3)
            | (u16::from(self.num_lock) << 4)
    }
}

fn update_modifier_bit(bits: &mut u8, bit: u8, pressed: bool) {
    if pressed {
        *bits |= bit;
    } else {
        *bits &= !bit;
    }
}

#[path = "keyboard/tests/physical_state.rs"]
mod physical_state_tests;
