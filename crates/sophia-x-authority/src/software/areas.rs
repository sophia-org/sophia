//! Copies that cost what they change: a list of areas is a set of pixels,
//! and each pixel is copied once however many areas name it (t437).

use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::Arc;

use sophia_protocol::{Rect, Size};

use super::presentation::intersect_rects;
use super::raster_ops::bytes_mut;
use super::{AuthorityCpuBufferSnapshot, XResourceId, XSoftwareBufferStore, union_rects};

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

    /// Handle and generation of a drawable's image, if it has one.
    pub fn image_version(&self, drawable: XResourceId) -> Option<(u64, u64)> {
        self.buffers
            .get(&drawable)
            .map(|image| (image.handle, image.generation))
    }

    /// About how many bytes a Present takes to copy: those it changes, or the
    /// whole window's when its image has to be made anew or is still shared
    /// with a reader.
    pub fn present_copy_bytes(
        &self,
        window: XResourceId,
        window_size: Size,
        pixmap_size: Size,
        offset: (i32, i32),
        areas: &[Rect],
    ) -> u64 {
        // Each row of an area costs about as much as a few more pixels.
        let bytes = |width: i32, height: i32| height.max(0) as u64 * (width.max(0) as u64 * 4 + 32);
        let changed = areas
            .iter()
            .map(|area| bytes(area.width, area.height))
            .fold(0, u64::saturating_add);
        let size = self.presented_size(window, window_size, pixmap_size, offset);
        let kept = self
            .presentations
            .get(&window)
            .is_some_and(|image| image.size == size && Arc::strong_count(&image.bytes) == 1);
        if kept {
            changed
        } else {
            changed.max(bytes(size.width, size.height))
        }
    }

    /// A store of its own for the copies of one Present: the two images it
    /// changes, sharing their pixels until then, and the handles it may need.
    pub fn images_for_present(&mut self, pixmap: XResourceId, window: XResourceId) -> Self {
        let next_handle = self.allocate_handle();
        // One for the pixmap's image and one for the window's.
        self.allocate_handle();
        let image = |images: &BTreeMap<_, AuthorityCpuBufferSnapshot>, key| {
            images
                .get(&key)
                .cloned()
                .map(|image| (key, image))
                .into_iter()
                .collect()
        };
        Self {
            next_handle,
            buffers: image(&self.buffers, pixmap),
            presentations: image(&self.presentations, window),
            // Always noted: somebody may start to follow the pixmap meanwhile.
            export_damage: BTreeMap::from([(pixmap, Default::default())]),
            ..Self::default()
        }
    }

    /// Takes the images a Present's copies made and leaves the old ones in
    /// their place. The pixmap may have a new key since.
    pub fn swap_present_images(
        &mut self,
        pixmap: XResourceId,
        window: XResourceId,
        made: &mut Self,
    ) {
        if let Some((key, mut image)) = made.buffers.pop_first() {
            image.drawable = pixmap.local;
            made.buffers
                .extend(self.buffers.insert(pixmap, image).map(|old| (key, old)));
            if let Some(damage) = made.export_damage.remove(&key) {
                self.restore_export_damage(pixmap, &damage.rects);
            }
        }
        if let Some(image) = made.presentations.remove(&window) {
            made.presentations.extend(
                self.presentations
                    .insert(window, image)
                    .map(|old| (window, old)),
            );
        }
    }
}
