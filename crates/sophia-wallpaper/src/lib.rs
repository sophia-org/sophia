//! Prepare one opaque wallpaper at the target pixel size, without a display.
mod ppm;
mod raster;
mod svg;

use std::io::Read;

/// Input and output limits are independent. The desktop separately accounts
/// for the output until the last reader lets go.
pub const MAX_INPUT: usize = 36 * 1024 * 1024;
const MAX_SVG: usize = 2 * 1024 * 1024;
const MAX_SIDE: u32 = 16_384;
const MAX_OUTPUT_PIXELS: u32 = 44 * 1024 * 1024 / 4;
const MAX_SOURCE_PIXELS: u32 = 16 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Exact,
    Fit,
    Fill,
    Stretch,
}

#[derive(Clone, Copy, Debug)]
pub struct Target {
    pub width: u32,
    pub height: u32,
    pub mode: Mode,
    /// Opaque RGB behind transparency and in the margins.
    pub color: [u8; 3],
}

struct Placement {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

impl Target {
    fn check(self) -> Result<(), &'static str> {
        if self.width == 0
            || self.height == 0
            || self.width > MAX_SIDE
            || self.height > MAX_SIDE
            || self.width * self.height > MAX_OUTPUT_PIXELS
        {
            Err("target-size")
        } else {
            Ok(())
        }
    }

    fn placement(self, width: f64, height: f64) -> Result<Placement, &'static str> {
        if !(width > 0.0 && height > 0.0 && width.is_finite() && height.is_finite()) {
            return Err("image-size");
        }
        let w = f64::from(self.width);
        let h = f64::from(self.height);
        let (width, height) = match self.mode {
            Mode::Exact if (width, height) != (w, h) => return Err("image-size"),
            Mode::Exact | Mode::Stretch => (w, h),
            Mode::Fit | Mode::Fill => {
                let scale = if self.mode == Mode::Fit {
                    (w / width).min(h / height)
                } else {
                    (w / width).max(h / height)
                };
                ((width * scale).max(1.0), (height * scale).max(1.0))
            }
        };
        Ok(Placement {
            x: (w - width) / 2.0,
            y: (h - height) / 2.0,
            width,
            height,
        })
    }
}

/// Decode a static image to tightly packed opaque BGRA.
pub fn render(data: &[u8], target: Target) -> Result<Vec<u8>, &'static str> {
    target.check()?;
    if data.len() > MAX_INPUT {
        return Err("image-too-large");
    }
    if data.starts_with(b"P6") {
        return ppm::read(data, data.len(), target);
    }
    if is_xml(data) {
        if data.len() > MAX_SVG {
            return Err("svg-too-large");
        }
        svg::render(data, target)
    } else {
        raster::decode(data, target)
    }
}

fn is_xml(bytes: &[u8]) -> bool {
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    bytes.trim_ascii_start().starts_with(b"<")
}

/// Read a regular file of the stated length, without trusting a file suffix.
/// Native-size P6 files can stream directly into the destination.
pub fn render_from(
    mut source: impl Read,
    length: u64,
    target: Target,
) -> Result<Vec<u8>, &'static str> {
    target.check()?;
    let len = usize::try_from(length)
        .ok()
        .filter(|&n| n <= MAX_INPUT)
        .ok_or("image-too-large")?;
    let mut prefix = [0; 4096];
    let head = &mut prefix[..len.min(4096)];
    source.read_exact(head).map_err(|_| "image-read")?;
    if head.starts_with(b"P6") {
        return ppm::read((&*head).chain(source), len, target);
    }
    if is_xml(head) && len > MAX_SVG {
        return Err("svg-too-large");
    }
    let mut data = Vec::new();
    data.try_reserve_exact(len).map_err(|_| "image-memory")?;
    data.extend_from_slice(head);
    data.resize(len, 0);
    source
        .read_exact(&mut data[head.len()..])
        .map_err(|_| "image-read")?;
    if source.read(&mut [0]).map_err(|_| "image-read")? != 0 {
        return Err("image-length");
    }
    render(&data, target)
}
