pub const WIDTH: u32 = 1920;

/// Opaque pixels that depend on the frame and on the pixel's place, so a
/// stale, shifted or torn frame differs from the expected one.
pub fn paint(frame: u64, bytes: &mut [u8]) {
    let (pixels, rest) = bytes.as_chunks_mut::<4>();
    assert!(rest.is_empty());
    for (index, pixel) in pixels.iter_mut().enumerate() {
        let mixed = (frame << 32 | index as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        *pixel = ((mixed ^ mixed >> 29) as u32 | 0xff00_0000).to_le_bytes();
    }
}

/// Compares every byte of an accepted frame with an independent drawing of it.
pub fn check_pixels(frame: u64, height: u32, bytes: &[u8]) -> Result<(), String> {
    let mut expected = vec![0; WIDTH as usize * height as usize * 4];
    paint(frame, &mut expected);
    if bytes == expected {
        return Ok(());
    }
    let at = bytes.iter().zip(&expected).position(|(a, b)| a != b);
    Err(format!(
        "frame {frame}: {} bytes, expected {}, first difference at {at:?}",
        bytes.len(),
        expected.len()
    ))
}
