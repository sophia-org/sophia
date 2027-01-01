//! Decode bounded rasters. Only materialize the visible destination, even
//! when filling a tall display with a very wide panorama.
use crate::{MAX_SIDE, MAX_SOURCE_PIXELS, Target};
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, RgbaImage, imageops};
use std::io::Cursor;

pub(super) fn check_source(width: u32, height: u32) -> Result<(), &'static str> {
    if width == 0
        || height == 0
        || width > MAX_SIDE
        || height > MAX_SIDE
        || width * height > MAX_SOURCE_PIXELS
    {
        return Err("image-size");
    }
    Ok(())
}

pub(super) fn decode(data: &[u8], target: Target) -> Result<Vec<u8>, &'static str> {
    let format = image::guess_format(data).map_err(|_| "image-format")?;
    if !matches!(
        format,
        ImageFormat::Jpeg | ImageFormat::Png | ImageFormat::WebP
    ) {
        return Err("image-format");
    }
    let mut reader = ImageReader::with_format(Cursor::new(data), format);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(96 * 1024 * 1024);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(|_| "image-decode")?;
    let (width, height) = decoder.dimensions();
    check_source(width, height)?;
    if decoder.total_bytes() > 64 * 1024 * 1024 {
        return Err("image-size");
    }
    let orientation = decoder.orientation().map_err(|_| "image-orientation")?;
    let mut decoded = DynamicImage::from_decoder(decoder).map_err(|_| "image-decode")?;
    decoded.apply_orientation(orientation);

    // Composite before sampling. A fully transparent texel's hidden RGB
    // must never tint its neighbour. The result is already in BGRA order.
    let mut pixels = decoded.into_rgba8();
    for pixel in pixels.pixels_mut() {
        let alpha = u32::from(pixel[3]);
        if alpha != 255 {
            for (c, back) in pixel.0[..3].iter_mut().zip(target.color) {
                *c = ((u32::from(*c) * alpha + u32::from(back) * (255 - alpha) + 127) / 255) as u8;
            }
            pixel[3] = 255;
        }
        pixel.0.swap(0, 2);
    }
    place(pixels, target)
}

pub(super) fn place(pixels: RgbaImage, target: Target) -> Result<Vec<u8>, &'static str> {
    let (width, height) = pixels.dimensions();
    if (width, height) == (target.width, target.height) {
        return Ok(pixels.into_raw());
    }
    let rect = target.placement(f64::from(width), f64::from(height))?;
    let [r, g, b] = target.color;
    let mut output = Vec::new();
    output
        .try_reserve_exact((target.width * target.height) as usize * 4)
        .map_err(|_| "image-memory")?;
    // Map destination pixel centres back to source texels. Clamp along each
    // edge, including a source that is only one pixel wide.
    let xs: Vec<_> = (0..target.width)
        .map(|x| coordinate(x, rect.x, rect.width, width))
        .collect();
    for row in 0..target.height {
        let y = coordinate(row, rect.y, rect.height, height);
        for &x in &xs {
            let pixel = match (x, y) {
                (Some(u), Some(v)) => {
                    imageops::interpolate_bilinear(&pixels, u, v)
                        .ok_or("image-size")?
                        .0
                }
                _ => [b, g, r, 255],
            };
            output.extend_from_slice(&pixel);
        }
    }
    Ok(output)
}

fn coordinate(index: u32, start: f64, extent: f64, source: u32) -> Option<f32> {
    let relative = f64::from(index) + 0.5 - start;
    if relative < 0.0 || relative >= extent {
        return None;
    }
    let value = relative * f64::from(source) / extent - 0.5;
    Some(value.clamp(0.0, f64::from(source - 1)) as f32)
}
