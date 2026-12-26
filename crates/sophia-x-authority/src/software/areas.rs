//! Copies that cost what they change: a list of areas is a set of pixels,
//! and each pixel is copied once however many areas name it (t437).

use std::ops::Range;
use std::sync::Arc;

use sophia_protocol::{Rect, Size};

use super::presentation::{coverage_area, intersect_rects};
use super::raster_ops::bytes_mut;
use super::{
    AUTHORITY_CPU_PATCH_BATCH_MAX_RECTS, AuthorityCpuBufferSnapshot, XResourceId,
    XSoftwareBufferStore, coalesce_damage, union_rects,
};

/// Rows that all have the same columns covered. The spans are in order and
/// do not touch.
pub(super) struct Band<'a> {
    pub rows: Range<usize>,
    pub spans: &'a [Range<usize>],
}

/// Visits the pixels of `size` that `areas` cover, top to bottom, each once.
///
/// This does not go through `region_algebra`: a long list of thin areas has
/// millions of rectangles in its canonical form, and no caller keeps them.
pub(super) fn for_each_band(
    size: Size,
    areas: &[Rect],
    mut visit: impl FnMut(Band<'_>) -> Option<()>,
) -> Option<()> {
    let bounds = Rect {
        x: 0,
        y: 0,
        width: size.width,
        height: size.height,
    };
    // Where areas begin and end: row, column, and how many more cover the
    // columns from there on.
    let mut edges = Vec::with_capacity(areas.len().saturating_mul(4));
    for area in areas
        .iter()
        .filter_map(|area| intersect_rects(*area, bounds))
    {
        let [left, top, right, bottom] =
            [area.x, area.y, area.x + area.width, area.y + area.height].map(|edge| edge as usize);
        edges.extend([
            (top, left, 1),
            (top, right, -1),
            (bottom, left, -1),
            (bottom, right, 1),
        ]);
    }
    edges.sort_unstable();
    let mut columns: Vec<(usize, i32)> = Vec::new();
    let mut spans = Vec::new();
    for (index, &(row, column, change)) in edges.iter().enumerate() {
        match columns.binary_search_by_key(&column, |entry| entry.0) {
            Ok(at) if columns[at].1 + change == 0 => {
                columns.remove(at);
            }
            Ok(at) => columns[at].1 += change,
            Err(at) => columns.insert(at, (column, change)),
        }
        let Some(&(next, ..)) = edges.get(index + 1) else {
            break;
        };
        if next == row {
            continue;
        }
        spans.clear();
        let (mut covering, mut start) = (0, 0);
        for &(column, change) in &columns {
            if covering == 0 {
                start = column;
            }
            covering += change;
            if covering == 0 {
                spans.push(start..column);
            }
        }
        if !spans.is_empty() {
            visit(Band {
                rows: row..next,
                spans: &spans,
            })?;
        }
    }
    Some(())
}

/// Copies `areas`, given in the destination, from a source whose corner is at
/// `origin` there. Answers the parts of them that are inside both.
pub(super) fn copy_areas(
    source: &AuthorityCpuBufferSnapshot,
    destination: &mut AuthorityCpuBufferSnapshot,
    areas: &[Rect],
    origin: (i32, i32),
) -> Option<Vec<Rect>> {
    let extent = |x, y, size: Size| Rect {
        x,
        y,
        width: size.width,
        height: size.height,
    };
    let shared = intersect_rects(
        extent(origin.0, origin.1, source.size),
        extent(0, 0, destination.size),
    );
    let areas = areas
        .iter()
        .filter_map(|area| intersect_rects(*area, shared?))
        .collect::<Vec<_>>();
    // Not even a look: a published image is shared, and touching it copies it.
    if areas.is_empty() {
        return Some(areas);
    }
    let source_stride = usize::try_from(source.stride).ok()?;
    let stride = usize::try_from(destination.stride).ok()?;
    // Every area is inside the source, so neither difference is negative.
    let in_source = |at: usize, origin: i32| (at as i64 - i64::from(origin)) as usize;
    let size = destination.size;
    let whole = (source.size, source.stride, origin) == (size, destination.stride, (0, 0))
        && areas.contains(&extent(0, 0, size));
    if whole && Arc::get_mut(&mut destination.bytes).is_none() {
        // Nothing of the old image to keep, so it is not copied first.
        destination.bytes = Arc::new(source.bytes.to_vec());
        return Some(areas);
    }
    let target = bytes_mut(destination);
    for_each_band(size, &areas, |band| {
        for row in band.rows {
            let from = in_source(row, origin.1) * source_stride;
            for span in band.spans {
                let from = from + in_source(span.start, origin.0) * 4;
                let to = row * stride + span.start * 4;
                let bytes = span.len() * 4;
                target
                    .get_mut(to..to + bytes)?
                    .copy_from_slice(source.bytes.get(from..from + bytes)?);
            }
        }
        Some(())
    })?;
    Some(areas)
}

impl XSoftwareBufferStore {
    /// Brings `areas` of an image up to date from `read`, which answers the
    /// packed pixels of some rows and columns. No row is asked for twice.
    pub fn update_image_backing(
        &mut self,
        drawable: XResourceId,
        size: Size,
        areas: &[Rect],
        mut read: impl FnMut(Range<usize>, Range<usize>) -> Option<Vec<u8>>,
    ) -> Option<()> {
        let handle = self.allocate_handle();
        let (buffer, _) = self.ensure(drawable, size, handle)?;
        if areas.is_empty() {
            return Some(());
        }
        let stride = usize::try_from(buffer.stride).ok()?;
        for_each_band(size, areas, |band| {
            let columns = band.spans.first()?.start..band.spans.last()?.end;
            let packed = read(band.rows.clone(), columns.clone())?;
            if band.spans.len() == 1 && packed.len() == buffer.bytes.len() {
                // All of it: nothing of the old image to keep, or to copy.
                buffer.bytes = Arc::new(packed);
                return Some(());
            }
            let target = bytes_mut(buffer);
            for (row, pixels) in band.rows.zip(packed.chunks_exact(columns.len() * 4)) {
                for span in band.spans {
                    let from = (span.start - columns.start) * 4;
                    let to = row * stride + span.start * 4;
                    let bytes = span.len() * 4;
                    target
                        .get_mut(to..to + bytes)?
                        .copy_from_slice(&pixels[from..from + bytes]);
                }
            }
            Some(())
        })?;
        buffer.generation = buffer.generation.checked_add(1)?;
        self.note_export_damage(drawable, false, union_rects(areas));
        Some(())
    }
}

/// Leaves of `damage` only what is inside `shape`: opaque there, and nothing
/// at all outside. The work follows the pixels, not the number of rectangles.
pub(super) fn mask_to_shape(
    buffer: &mut AuthorityCpuBufferSnapshot,
    damage: &[Rect],
    shape: &[Rect],
) -> Option<()> {
    /// The alpha of a damaged pixel until it is known to be inside.
    const UNDECIDED: u8 = 1;
    let size = buffer.size;
    let stride = usize::try_from(buffer.stride).ok()?;
    let bytes = bytes_mut(buffer);
    let mut each_pixel = |areas: &[Rect], change: fn(&mut [u8])| {
        for_each_band(size, areas, |band| {
            for row in band.rows {
                for span in band.spans {
                    let row = row * stride;
                    bytes
                        .get_mut(row + span.start * 4..row + span.end * 4)?
                        .chunks_exact_mut(4)
                        .for_each(change);
                }
            }
            Some(())
        })
    };
    each_pixel(damage, |pixel| pixel[3] = UNDECIDED)?;
    // Only the shape near the damage, and no part of it more than once.
    let mut near = coalesce_damage(damage.to_vec(), AUTHORITY_CPU_PATCH_BATCH_MAX_RECTS);
    let around = union_rects(&near)?;
    if coverage_area(&near) > coverage_area(&[around]) {
        near = vec![around];
    }
    for near in near {
        let inside = shape
            .iter()
            .filter_map(|area| intersect_rects(*area, near))
            .collect::<Vec<_>>();
        each_pixel(&inside, |pixel| {
            if pixel[3] == UNDECIDED {
                pixel[3] = 0xff;
            }
        })?;
    }
    each_pixel(damage, |pixel| {
        if pixel[3] == UNDECIDED {
            pixel.fill(0);
        }
    })
}
