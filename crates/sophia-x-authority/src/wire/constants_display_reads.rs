// Read-only display requests admitted by client traces (t354).

/// RANDR 1.0 `GetScreenInfo`, sent by `xrandr --q1`.
pub const X_RANDR_GET_SCREEN_INFO_MINOR_OPCODE: u8 = 5;
/// XKB `Bell`, which libX11's `XBell` becomes once XKB is in use (t313).
pub const X_KEYBOARD_BELL_MINOR_OPCODE: u8 = 3;
/// XKB `GetKbdByName`: x0vncserver reads the whole keymap with it (t355).
pub const X_KEYBOARD_GET_KBD_BY_NAME_MINOR_OPCODE: u8 = 23;
/// XI1 `OpenDevice`: Chromium opens each device `ListInputDevices` returns.
pub const X_INPUT_OPEN_DEVICE_MINOR_OPCODE: u8 = 3;
/// XI2 `XIListProperties`, sent by `xinput list-props` (t356).
pub const X_INPUT_LIST_PROPERTIES_MINOR_OPCODE: u8 = 56;
/// XI2 `XIPassiveGrabDevice` / `XIPassiveUngrabDevice`: GTK3 grabs the
/// drag-and-drop keys on the root window with them (t356).
pub const X_INPUT_PASSIVE_GRAB_DEVICE_MINOR_OPCODE: u8 = 54;
pub const X_INPUT_PASSIVE_UNGRAB_DEVICE_MINOR_OPCODE: u8 = 55;
/// XFree86-VidMode `GetGamma`, sent by `xgamma` with no arguments.
pub const X_XF86_VIDMODE_GET_GAMMA_MINOR_OPCODE: u8 = 16;
