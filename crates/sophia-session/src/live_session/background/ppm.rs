//! Reads one binary PPM (P6) file as the still background of one output.
use rustix::fs::OFlags;
use sophia_backend_live::{LiveBackgroundImage, LiveBackgroundReservation};
use sophia_protocol::Size;
use sophia_runtime::CpuPixelValidation;
use std::{
    fs::OpenOptions,
    io::{ErrorKind, Read},
    os::unix::fs::OpenOptionsExt,
    path::Path,
    sync::Arc,
};

const HEADER_MAX: usize = 4096;
/// Whole RGB pixels. With the header this is at most 64 KiB of scratch.
const CHUNK: usize = 60 * 1024;

/// Runs on the bounded worker. `size` must be the size that was reserved.
/// An error drops the reservation, which refunds it.
pub(super) fn load(
    path: &Path,
    size: Size,
    reservation: LiveBackgroundReservation,
) -> Result<Arc<LiveBackgroundImage>, &'static str> {
    // NONBLOCK keeps a FIFO from holding the worker before the type check.
    let mut file = OpenOptions::new()
        .read(true)
        .custom_flags((OFlags::NOFOLLOW | OFlags::NONBLOCK).bits() as i32)
        .open(path)
        .map_err(|_| "ppm-open")?;
    let metadata = file.metadata().map_err(|_| "ppm-read")?;
    if !metadata.is_file() {
        return Err("ppm-not-regular");
    }
    let mut start = Vec::with_capacity(HEADER_MAX);
    (&mut file)
        .take(HEADER_MAX as u64)
        .read_to_end(&mut start)
        .map_err(|_| "ppm-read")?;
    let (width, height, header) = header(&start)?;
    if (Ok(width), Ok(height)) != (size.width.try_into(), size.height.try_into()) {
        return Err("ppm-size");
    }
    let count = usize::try_from(width)
        .ok()
        .and_then(|width| width.checked_mul(height as usize))
        .filter(|count| count.checked_mul(4).is_some())
        .ok_or("ppm-size")?;
    let expected = (count as u64 * 3) + header as u64;
    if metadata.len() < expected {
        return Err("ppm-truncated");
    }
    if metadata.len() > expected {
        return Err("ppm-trailing-data");
    }

    let mut pixels = Vec::new();
    pixels
        .try_reserve_exact(count * 4)
        .map_err(|_| "ppm-memory")?;
    let mut source = start[header..].chain(file);
    let mut chunk = vec![0; CHUNK.min(count * 3)];
    let mut left = count * 3;
    while left > 0 {
        let part = &mut chunk[..left.min(CHUNK)];
        source
            .read_exact(part)
            .map_err(|error| match error.kind() {
                ErrorKind::UnexpectedEof => "ppm-truncated",
                _ => "ppm-read",
            })?;
        for &[r, g, b] in part.as_chunks::<3>().0 {
            pixels.extend_from_slice(&[b, g, r, 255]);
        }
        left -= part.len();
    }
    // The file may have grown since its length was checked.
    match source.read_exact(&mut [0]) {
        Err(error) if error.kind() == ErrorKind::UnexpectedEof => {}
        Ok(()) => return Err("ppm-trailing-data"),
        Err(_) => return Err("ppm-read"),
    }

    let mut check =
        CpuPixelValidation::from_owned(pixels.into_boxed_slice()).map_err(|_| "ppm-pixels")?;
    while !check.step().map_err(|_| "ppm-pixels")? {}
    reservation
        .finish(check.finish().map_err(|_| "ppm-pixels")?)
        .map_err(|_| "ppm-reservation")
}

/// Width, height and the offset of the first sample.
fn header(bytes: &[u8]) -> Result<(u32, u32, usize), &'static str> {
    if !bytes.starts_with(b"P6") {
        return Err("ppm-format");
    }
    let mut at = 2;
    if !matches!(byte(bytes, at)?, b' ' | b'\t' | b'\r' | b'\n' | b'#') {
        return Err("ppm-format");
    }
    let width = number(bytes, &mut at)?;
    let height = number(bytes, &mut at)?;
    if number(bytes, &mut at)? != 255 {
        return Err("ppm-format");
    }
    // Exactly one whitespace byte, or a comment and its line end, comes before
    // the samples. Anything after that is a sample, also a space or a '#'.
    if byte(bytes, at)? == b'#' {
        skip_comment(bytes, &mut at)?;
    }
    Ok((width, height, at + 1))
}

/// Skips whitespace and comments, then reads digits up to a separator.
fn number(bytes: &[u8], at: &mut usize) -> Result<u32, &'static str> {
    loop {
        match byte(bytes, *at)? {
            b' ' | b'\t' | b'\r' | b'\n' => *at += 1,
            b'#' => skip_comment(bytes, at)?,
            b'0'..=b'9' => break,
            _ => return Err("ppm-format"),
        }
    }
    let mut value = 0u32;
    loop {
        match byte(bytes, *at)? {
            digit @ b'0'..=b'9' => {
                value = value
                    .checked_mul(10)
                    .and_then(|value| value.checked_add(u32::from(digit - b'0')))
                    .ok_or("ppm-format")?;
                *at += 1;
            }
            b' ' | b'\t' | b'\r' | b'\n' | b'#' => return Ok(value),
            _ => return Err("ppm-format"),
        }
    }
}

/// Stops on the line end, which is ordinary whitespace.
fn skip_comment(bytes: &[u8], at: &mut usize) -> Result<(), &'static str> {
    while !matches!(byte(bytes, *at)?, b'\r' | b'\n') {
        *at += 1;
    }
    Ok(())
}

fn byte(bytes: &[u8], at: usize) -> Result<u8, &'static str> {
    bytes.get(at).copied().ok_or(if bytes.len() == HEADER_MAX {
        "ppm-header-too-long"
    } else {
        "ppm-truncated"
    })
}

#[cfg(test)]
#[path = "../../../tests/support/background_ppm.rs"]
mod tests;
