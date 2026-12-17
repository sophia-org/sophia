/// Decoded Xi requests; payloads retain their protocol representation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum XInputRequest {
    XiQueryVersion {
        major_version: u16,
        minor_version: u16,
    },
    XiQueryPointer {
        window: XResourceId,
        device_id: u16,
    },
    XiGetClientPointer,
    XiDeviceBell,
    XiGrabDevice {
        window: XResourceId,
        time: u32,
        cursor: Option<XResourceId>,
        device_id: u16,
        pointer_mode: u8,
        keyboard_mode: u8,
        owner_events: bool,
        event_mask: Vec<u32>,
    },
    XiUngrabDevice {
        device_id: u16,
        time: u32,
    },
    XiChangeCursor {
        window: XResourceId,
        cursor: Option<XResourceId>,
    },
    XiGetExtensionVersion,
    XiListInputDevices,
    XiQueryDevice {
        device_id: u16,
    },
    XiSelectEvents {
        window: XResourceId,
        masks: Vec<(u16, Vec<u32>)>,
    },
    XiGetFocus {
        device_id: u16,
    },
    XiGetProperty,
    /// XI1 `OpenDevice`: every device here is a master, which Xorg refuses.
    XiOpenDevice {
        device_id: u8,
    },
    /// `XIListProperties`: no device here has properties.
    XiListProperties {
        device_id: u16,
    },
    /// `XIPassiveGrabDevice`. Values the server validates (modes, owner
    /// events, modifiers) stay raw so dispatch can answer them as Xorg does.
    XiPassiveGrabDevice {
        window: XResourceId,
        cursor: Option<XResourceId>,
        detail: u32,
        device_id: u16,
        grab_type: u8,
        grab_mode: u8,
        paired_device_mode: u8,
        owner_events: u8,
        /// Little-endian words of the mask's byte array: bit `n` is event `n`.
        event_mask: Vec<u32>,
        modifiers: Vec<u32>,
    },
    /// `XIPassiveUngrabDevice`.
    XiPassiveUngrabDevice {
        window: XResourceId,
        detail: u32,
        device_id: u16,
        grab_type: u8,
        modifiers: Vec<u32>,
    },
}
