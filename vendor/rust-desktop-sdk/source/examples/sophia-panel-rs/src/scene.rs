//! What the panel looks like: flat colours and one square target on each surface.
use sophia_shell_protocol::ContentPixelRect;

/// Premultiplied BGRA.
const BAR: [u8; 4] = [0x60, 0x30, 0x10, 0xff];
const POPOUT: [u8; 4] = [0x30, 0x60, 0x20, 0xff];
const CLOSED: [u8; 4] = [0xff, 0xff, 0xff, 0xff];
const OPEN: [u8; 4] = [0x20, 0xc0, 0xff, 0xff];

/// The square that a click must hit, inside a surface of this size.
pub fn button(width: u32, height: u32) -> ContentPixelRect {
    let side = (height / 2).clamp(1, 48).min(width);
    let inset = (height - side.min(height)) / 2;
    let inset = inset.min(width - side).min(24);
    ContentPixelRect {
        x: inset as i32,
        y: inset as i32,
        width: side,
        height: side,
    }
}

pub fn paint(pixels: &mut [u8], width: u32, height: u32, popout: bool, open: bool) {
    let at = button(width, height);
    let inside =
        |v: usize, from: i32, len: u32| v >= from as usize && v < from as usize + len as usize;
    for (i, pixel) in pixels.chunks_exact_mut(4).enumerate() {
        let (x, y) = (i % width as usize, i / width as usize);
        let button = inside(x, at.x, at.width) && inside(y, at.y, at.height);
        pixel.copy_from_slice(&match (button, open, popout) {
            (true, true, _) => OPEN,
            (true, false, _) => CLOSED,
            (_, _, true) => POPOUT,
            _ => BAR,
        });
    }
}
