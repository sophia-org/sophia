// The XFIXES cursor requests, beside the core constants rather than among
// them: that file is at the layout limit.

/// XFIXES 1: the pixels, hotspot and serial of the cursor showing now.
pub const X_XFIXES_GET_CURSOR_IMAGE_MINOR_OPCODE: u8 = 4;
/// XFIXES 2: name a cursor with an atom made from the given string.
pub const X_XFIXES_SET_CURSOR_NAME_MINOR_OPCODE: u8 = 23;
/// XFIXES 2: the atom and string a cursor was named with.
pub const X_XFIXES_GET_CURSOR_NAME_MINOR_OPCODE: u8 = 24;
