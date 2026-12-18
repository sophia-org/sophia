/// Decoded Xkb requests; payloads retain their protocol representation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum XkbRequest {
    XkbUseExtension {
        wanted_major: u16,
        wanted_minor: u16,
    },
    XkbGetMap {
        full: u16,
        partial: u16,
    },
    XkbGetCompatMap {
        device_spec: u16,
    },
    XkbGetIndicatorState {
        device_spec: u16,
    },
    XkbGetIndicatorMap {
        device_spec: u16,
    },
    XkbGetState,
    /// Asked to latch or lock modifiers and the keyboard group.
    ///
    /// Carried whole rather than reduced, because what this instance can
    /// honour is decided where the keyboard state lives, not here.
    XkbLatchLockState {
        affect_mod_locks: u8,
        mod_locks: u8,
        lock_group: bool,
        group_lock: u8,
        affect_mod_latches: u8,
        mod_latches: u8,
        latch_group: bool,
        group_latch: u16,
    },
    XkbGetControls,
    XkbGetNames {
        which: u32,
    },
    /// `GetKbdByName`. The six component names are kept only as whether
    /// any was given: a keymap name is refused, and any other name asks
    /// for a keymap this server does not compile.
    XkbGetKbdByName {
        device_spec: u16,
        need: u16,
        want: u16,
        load: bool,
        keymap_named: bool,
        component_named: bool,
    },
    /// `Bell`: validated, then nothing sounds, as with core `Bell`.
    XkbBell {
        device_spec: u16,
        bell_class: u16,
        percent: i8,
        force_sound: bool,
        event_only: bool,
        window: XResourceId,
    },
    XkbGetDeviceInfo {
        device_spec: u16,
        wanted: u16,
    },
    XkbSelectEvents {
        affect_which: u16,
        clear: u16,
        select_all: u16,
        state_details: Option<(u16, u16)>,
    },
    XkbPerClientFlags {
        change: u32,
        value: u32,
    },
}
