// Read-only display requests admitted by client traces (t354).

/// RANDR 1.0 `GetScreenInfo`, sent by `xrandr --q1`.
pub const X_RANDR_GET_SCREEN_INFO_MINOR_OPCODE: u8 = 5;
/// XKB `Bell`, which libX11's `XBell` becomes once XKB is in use (t313).
pub const X_KEYBOARD_BELL_MINOR_OPCODE: u8 = 3;
/// XFree86-VidMode `GetGamma`, sent by `xgamma` with no arguments.
pub const X_XF86_VIDMODE_GET_GAMMA_MINOR_OPCODE: u8 = 16;
