// Read-only display requests admitted by client traces (t354).

/// RANDR 1.0 `GetScreenInfo`, sent by `xrandr --q1`.
pub const X_RANDR_GET_SCREEN_INFO_MINOR_OPCODE: u8 = 5;
/// XFree86-VidMode `GetGamma`, sent by `xgamma` with no arguments.
pub const X_XF86_VIDMODE_GET_GAMMA_MINOR_OPCODE: u8 = 16;
