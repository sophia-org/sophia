/// The X authority's evdev key mapper, as the owner loop holds it.
///
/// It decides whether a key can be delivered at all and reports the X
/// keycode and the core modifier state from before the transition. Those
/// values are the X frontend's and reach only X-shaped consumers; the routed
/// record still carries the original evdev event.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(in crate::live_session) struct FrontendKeyMapper(sophia_x_authority::XCoreKeyboardMapper);

impl FrontendKeyMapper {
    #[cfg(test)]
    pub(in crate::live_session) fn new() -> Self {
        Self::default()
    }

    pub(in crate::live_session) fn with_locks(caps_lock: bool, num_lock: bool) -> Self {
        Self(sophia_x_authority::XCoreKeyboardMapper::with_locks(
            caps_lock, num_lock,
        ))
    }

    pub(in crate::live_session) fn map_evdev_key(
        &mut self,
        evdev_keycode: u32,
        pressed: bool,
    ) -> Option<(u8, u16)> {
        self.0.map_evdev_key(evdev_keycode, pressed)
    }

    #[cfg(test)]
    pub(in crate::live_session) fn modifier_mask(self) -> u16 {
        self.0.modifier_mask()
    }
}

/// Which keys repeat, read from the one keymap this owner compiles.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(in crate::live_session) struct FrontendKeyRepeat(sophia_x_authority::XkbKeymapSnapshot);

impl FrontendKeyRepeat {
    pub(in crate::live_session) fn new(
        config: &sophia_x_authority::XkbRmlvoConfig,
    ) -> Result<Self, sophia_x_authority::XkbKeyboardError> {
        sophia_x_authority::XkbKeymapSnapshot::new(config).map(Self)
    }

    pub(in crate::live_session) fn evdev_key_repeats(&self, evdev_keycode: u32) -> bool {
        self.0.evdev_key_repeats(evdev_keycode)
    }
}
