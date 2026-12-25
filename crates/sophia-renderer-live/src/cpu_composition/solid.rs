use super::*;

pub(super) fn compose_solid_rect(
    frame: &mut LiveCpuComposedFrame,
    geometry: Rect,
    color: CompositorRgb8,
    opacity: u8,
) -> bool {
    compose_solid_rect_clipped(frame, geometry, color, opacity, output_rect(frame.size))
}

pub(super) fn compose_solid_rect_clipped(
    frame: &mut LiveCpuComposedFrame,
    geometry: Rect,
    color: CompositorRgb8,
    opacity: u8,
    clip: Rect,
) -> bool {
    let Some(target) =
        clip_rect(geometry, clip).and_then(|rect| clip_rect(rect, output_rect(frame.size)))
    else {
        return false;
    };
    let Ok(start_x) = usize::try_from(target.x) else {
        return false;
    };
    let Ok(start_y) = usize::try_from(target.y) else {
        return false;
    };
    let Ok(width) = usize::try_from(target.width) else {
        return false;
    };
    let Ok(height) = usize::try_from(target.height) else {
        return false;
    };
    let Ok(stride) = usize::try_from(frame.stride) else {
        return false;
    };
    let premul = |c: u8| ((u16::from(c) * u16::from(opacity) + 127) / 255) as u8;
    let pixel = [
        premul(color.blue),
        premul(color.green),
        premul(color.red),
        opacity,
    ];
    // Check the last clipped row before writing. Keep the old fallbacks
    // for shared backing, arithmetic overflow or irregular layouts.
    let rows = start_y.checked_add(height);
    let cols = start_x.checked_add(width);
    let start = start_x.checked_mul(4);
    let end = cols.and_then(|x| x.checked_mul(4));
    let last = rows
        .and_then(|y| (y - 1).checked_mul(stride))
        .and_then(|base| base.checked_add(end?));
    if let (Some(y_end), Some(x_end), Some(left), Some(right), Some(bound)) =
        (rows, cols, start, end, last)
        && x_end <= i32::MAX as usize
        && y_end <= i32::MAX as usize
        && right <= stride
        && bound <= frame.bytes.len()
        && let Some(bytes) = Arc::get_mut(&mut frame.bytes)
    {
        let inverse = u16::from(255 - opacity);
        for y in start_y..y_end {
            let row = &mut bytes[y * stride + left..y * stride + right];
            let (pixels, _) = row.as_chunks_mut::<4>();
            if opacity == 255 {
                pixels.fill(pixel);
                continue;
            }
            for dst in pixels {
                for c in 0..3 {
                    // The source is at most opacity and the rounded
                    // destination contribution is at most 255 - opacity.
                    let contribution = (u16::from(dst[c]) * inverse + 127) / 255;
                    dst[c] = pixel[c] + contribution as u8;
                }
                dst[3] = u8::MAX;
            }
        }
        return true;
    }
    if opacity != 255 {
        for y in start_y..start_y + height {
            for x in start_x..start_x + width {
                blend_premultiplied_pixel(frame, x as i32, y as i32, pixel);
            }
        }
        return true;
    }
    for y in start_y..start_y.saturating_add(height) {
        let row_start = y
            .saturating_mul(stride)
            .saturating_add(start_x.saturating_mul(4));
        let row_end = row_start.saturating_add(width.saturating_mul(4));
        let Some(row) =
            Arc::get_mut(&mut frame.bytes).and_then(|bytes| bytes.get_mut(row_start..row_end))
        else {
            return false;
        };
        for target in row.chunks_exact_mut(4) {
            target.copy_from_slice(&pixel);
        }
    }
    true
}

/// A one-pixel immutable texture; placement supplies coverage and opacity.
#[cfg(not(target_os = "macos"))]
pub fn solid_color_buffer(color: CompositorRgb8) -> LiveSharedCpuBufferSource {
    let packed = u64::from(color.red) << 16 | u64::from(color.green) << 8 | u64::from(color.blue);
    LiveSharedCpuBufferSource {
        pixel_version: sophia_runtime::next_cpu_pixel_version(),
        handle: 0x8300_0000_0000_0000 | packed,
        size: Size {
            width: 1,
            height: 1,
        },
        stride: 4,
        format: LIVE_RENDERER_SCANOUT_FORMAT_ARGB8888,
        generation: 1,
        bytes: Arc::new(vec![color.blue, color.green, color.red, 255]).into(),
    }
}

// Return the original damage for general scenes. A solid repaint starts
// from zero or an opaque base and applies the same colors at every covered
// pixel. Only merge matching rows with no horizontal gap.
pub(super) fn damage_clips<'a>(
    rects: &'a [Rect],
    bounds: Rect,
    elements: &[LiveCpuCompositionElementRef<'_>],
    cursor_position: Option<Point>,
    out: &'a mut [Rect],
) -> (&'a [Rect], bool) {
    if !(2..=out.len()).contains(&rects.len())
        || cursor_position.is_some()
        || !elements
            .iter()
            .all(|e| matches!(e, LiveCpuCompositionElementRef::Solid { .. }))
    {
        return (rects, false);
    }
    // The first paint can replace the clear only if it covers every
    // output pixel and writes every channel, including alpha.
    let opaque_base = matches!(
        elements.first(),
        Some(LiveCpuCompositionElementRef::Solid { geometry, opacity: 255, .. })
            if *geometry == bounds
    );
    let mut used = 0;
    for &rect in rects {
        let Some(r) = clip_rect(rect, bounds) else {
            continue;
        };
        // Clipping to output coordinates bounds every endpoint by i32::MAX.
        let end = r.x + r.width;
        if let Some(prev) = out[..used]
            .iter_mut()
            .find(|p| p.y == r.y && p.height == r.height && p.x <= end && r.x <= p.x + p.width)
        {
            let right = end.max(prev.x + prev.width);
            prev.x = prev.x.min(r.x);
            prev.width = right - prev.x;
        } else {
            out[used] = r;
            used += 1;
        }
    }
    (&out[..used], opaque_base)
}
