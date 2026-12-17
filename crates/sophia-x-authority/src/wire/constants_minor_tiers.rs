// Where SYNC, XInput, XKB and RANDR draw the line between a minor their
// advertised version defines and one it does not. The core constants file is
// at the layout limit, so these sit beside it.
//
// The doctrine is the one RENDER and XFIXES follow (see the RENDER minors in
// `wire/constants.rs`): a minor the advertised version defines but this server
// does not implement answers BadImplementation, and a minor the version never
// defined -- a reserved hole, or one added by a later version -- answers
// BadRequest, because a genuine server of that version had no entry for it.

/// SYNC 3.1 defines minors 0 through 19, `AwaitFence`, with no holes.
pub const X_SYNC_LAST_MINOR_OPCODE: u8 = 19;
/// SYNC's three errors -- Counter, Alarm, Fence -- placed after RANDR's.
/// Before t357 the extension advertised no error base and answered an
/// unknown counter with core BadWindow.
pub const X_SYNC_FIRST_ERROR: u8 = X_RANDR_FIRST_ERROR + X_RANDR_ERROR_COUNT;
pub const X_SYNC_ERROR_COUNT: u8 = 3;
/// XInput 2.1 adds no requests to 2.0, whose last is `XIGetProperty`. Minor 0
/// was never assigned.
pub const X_INPUT_LAST_MINOR_OPCODE: u8 = 59;
/// XKB 1.0 ends at `SetDeviceInfo`; minor 2 was never assigned, and
/// `SetDebuggingFlags` sits alone at 101.
pub const X_KEYBOARD_LAST_MINOR_OPCODE: u8 = 25;
pub const X_KEYBOARD_SET_DEBUGGING_FLAGS_MINOR_OPCODE: u8 = 101;
/// RANDR 1.5 ends at `DeleteMonitor`. Minors 1 and 3 are the retired 1.0
/// requests that Xorg leaves without a dispatch entry; 45 and 46, the leases,
/// arrived in 1.6.
pub const X_RANDR_LAST_MINOR_OPCODE: u8 = 44;

fn sync_minor_is_defined(minor: u8) -> bool {
    minor <= X_SYNC_LAST_MINOR_OPCODE
}

fn input_minor_is_defined(minor: u8) -> bool {
    (1..=X_INPUT_LAST_MINOR_OPCODE).contains(&minor)
}

fn keyboard_minor_is_defined(minor: u8) -> bool {
    (minor <= X_KEYBOARD_LAST_MINOR_OPCODE && minor != 2)
        || minor == X_KEYBOARD_SET_DEBUGGING_FLAGS_MINOR_OPCODE
}

fn randr_minor_is_defined(minor: u8) -> bool {
    minor <= X_RANDR_LAST_MINOR_OPCODE && minor != 1 && minor != 3
}

/// The refusal for a minor the decoder has no arm for.
fn refuse_minor(defined: bool, minor: u8) -> XWireParseError {
    if defined {
        XWireParseError::UnimplementedMinor(minor)
    } else {
        XWireParseError::UnknownOpcode(minor)
    }
}
