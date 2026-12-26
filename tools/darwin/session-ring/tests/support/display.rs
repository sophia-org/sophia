//! Read the two captured displays without linking the calculator or its font.
use std::io;
pub const FRAME: usize = 640 * 360 * 4;

pub fn value(frame: &[u8]) -> io::Result<String> {
    if frame.len() != FRAME || !frame.chunks_exact(4).all(|p| p[3] == 255) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut text = String::new();
    for i in 0..9 {
        let mut bits = 0;
        for y in 0..5 {
            for x in 0..3 {
                let offset = ((37 + y * 12) * 640 + 154 + i * 52 + x * 12) * 4;
                let on = match frame[offset..offset + 4] {
                    [198, 224, 148, 255] => 1,
                    [32, 23, 11, 255] => 0,
                    _ => return Err(io::Error::other("unexpected display color")),
                };
                bits = bits * 2 + on;
            }
        }
        text.push(match bits {
            0 if text.is_empty() => continue,
            0o75557 => '0',
            0o26227 => '1',
            0o71747 => '2',
            0o71717 => '3',
            0o55711 => '4',
            0o74717 => '5',
            0o74757 => '6',
            0o71111 => '7',
            0o75757 => '8',
            0o75717 => '9',
            0o00700 => '-',
            0o74747 => 'E',
            _ => return Err(io::Error::other("unrecognized display symbol")),
        });
    }
    if text != "E" && text.parse::<i32>().is_err() {
        return Err(io::Error::other("invalid display"));
    }
    Ok(text)
}
