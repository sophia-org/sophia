//! Paint directly into the private diagnostic's 640 × 360 BGRA slot.
const PAPER: u32 = 0xffe8f0ed;
const INK: u32 = 0xff152432;
const TEAL: u32 = 0xff94e0c6;
const AMBER: u32 = 0xffffbb68;

fn rect(dst: &mut [u8], x: usize, y: usize, w: usize, h: usize, color: u32) {
    let bgra = color.to_le_bytes();
    for row in dst.chunks_exact_mut(640 * 4).skip(y).take(h) {
        for pixel in row[4 * x..4 * (x + w)].chunks_exact_mut(4) {
            pixel.copy_from_slice(&bgra);
        }
    }
}

fn glyph(dst: &mut [u8], ch: u8, x: usize, y: usize, size: usize, color: u32) {
    let rows = match ch {
        b'0' => [7, 5, 5, 5, 7],
        b'1' => [2, 6, 2, 2, 7],
        b'2' => [7, 1, 7, 4, 7],
        b'3' => [7, 1, 7, 1, 7],
        b'4' => [5, 5, 7, 1, 1],
        b'5' => [7, 4, 7, 1, 7],
        b'6' => [7, 4, 7, 5, 7],
        b'7' => [7, 1, 1, 1, 1],
        b'8' => [7, 5, 7, 5, 7],
        b'9' => [7, 5, 7, 1, 7],
        b'C' => [7, 4, 4, 4, 7],
        b'E' => [7, 4, 7, 4, 7],
        b'+' => [0, 2, 7, 2, 0],
        b'-' => [0, 0, 7, 0, 0],
        b'*' => [0, 5, 2, 5, 0],
        b'/' => [1, 1, 2, 4, 4],
        b'=' => [0, 7, 0, 7, 0],
        _ => unreachable!("unrecognized calculator symbol"),
    };
    for (r, row) in rows.into_iter().enumerate() {
        for c in 0..3 {
            if row & (4 >> c) != 0 {
                rect(dst, x + c * size, y + r * size, size, size, color);
            }
        }
    }
}

pub fn draw(dst: &mut [u8], value: &[u8], pressed: u8) {
    rect(dst, 0, 0, 640, 360, INK);
    rect(dst, 20, 16, 600, 90, 0xff0b1720);
    for (place, &digit) in value.iter().rev().enumerate() {
        glyph(dst, digit, 564 - 52 * place, 31, 12, TEAL);
    }
    for (index, &button) in b"789/456*123-C0=+".iter().enumerate() {
        let x = 20 + 152 * (index % 4);
        let y = 120 + 56 * (index / 4);
        let (key, text) = match button {
            b if b == pressed => (AMBER, INK),
            b'=' => (TEAL, INK),
            b'0'..=b'9' => (0xff2b4052, PAPER),
            _ => (0xff38556a, PAPER),
        };
        rect(dst, x, y, 144, 48, key);
        glyph(dst, button, x + 63, y + 9, 6, text);
    }
}
