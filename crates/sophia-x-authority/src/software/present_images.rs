//! The images of one large Present, made in a store of their own while the
//! runtime goes on, and put in place afterwards (t437).

use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::Arc;

use sophia_protocol::{Rect, Size};

use super::areas::{copy_areas, for_each_band};
use super::presentation::intersect_rects;
use super::{
    AUTHORITY_CPU_PATCH_BATCH_MAX_RECTS, AuthorityCpuBufferPatchRegion, AuthorityCpuBufferSnapshot,
    AuthorityCpuBufferUpdate, XResourceId, XSoftwareBufferStore, coalesce_damage,
    packed_patch_region,
};

/// What others drew in the window's image since its copy was begun.
#[derive(Debug)]
pub(super) struct XPresentationChanges {
    window: XResourceId,
    areas: Vec<Rect>,
}

impl XPresentationChanges {
    pub(super) fn note(changes: &mut Option<Self>, window: XResourceId, damage: &[Rect]) {
        if let Some(changes) = changes.as_mut().filter(|changes| changes.window == window) {
            changes.areas.extend_from_slice(damage);
            let areas = std::mem::take(&mut changes.areas);
            changes.areas = coalesce_damage(areas, AUTHORITY_CPU_PATCH_BATCH_MAX_RECTS);
        }
    }
}

/// About what copying an area takes. A row of it costs as much as a few more
/// pixels do.
fn copy_bytes(width: i32, height: i32) -> u64 {
    height.max(0) as u64 * (width.max(0) as u64 * 4 + 32)
}

fn is_shared(image: &AuthorityCpuBufferSnapshot) -> bool {
    Arc::strong_count(&image.bytes) > 1
}

impl XSoftwareBufferStore {
    /// Handle and generation of a drawable's image, if it has one.
    pub fn image_version(&self, drawable: XResourceId) -> Option<(u64, u64)> {
        self.buffers
            .get(&drawable)
            .map(|image| (image.handle, image.generation))
    }

    /// About how many bytes a Present takes to copy: those it changes, and all
    /// of an image it has to make anew or to part from another reader.
    /// `written` is the pixmap if its own image is brought up to date too.
    pub fn present_copy_bytes(
        &self,
        window: XResourceId,
        window_size: Size,
        written: Option<XResourceId>,
        pixmap_size: Size,
        offset: (i32, i32),
        areas: &[Rect],
    ) -> u64 {
        let mut bytes = areas
            .iter()
            .map(|area| copy_bytes(area.width, area.height))
            .fold(0, u64::saturating_add);
        let size = self.presented_size(window, window_size, pixmap_size, offset);
        if self
            .presentations
            .get(&window)
            .is_none_or(|image| image.size != size || is_shared(image))
        {
            bytes = bytes.max(copy_bytes(size.width, size.height));
        }
        if written
            .and_then(|pixmap| self.buffers.get(&pixmap))
            .is_some_and(is_shared)
        {
            bytes = bytes.max(copy_bytes(pixmap_size.width, pixmap_size.height));
        }
        bytes
    }

    /// A store of its own for the copies of one Present: the two images it
    /// changes, sharing their pixels until then, and the handles it may need.
    /// What others draw in the window from here on is noted.
    pub fn images_for_present(&mut self, pixmap: XResourceId, window: XResourceId) -> Self {
        let next_handle = self.allocate_handle();
        // One for the pixmap's image and one for the window's.
        self.allocate_handle();
        self.presentation_changes = Some(XPresentationChanges {
            window,
            areas: Vec::new(),
        });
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

    /// Lets go of the window's old image, keeping what is outside `areas`, which
    /// the Present will fill. While the image is shared, a draw in the window
    /// has to copy all of it first.
    pub fn part_from_window(&mut self, window: XResourceId, areas: &[Rect]) -> Option<()> {
        let image = self.presentations.get_mut(&window)?;
        let size = image.size;
        let (width, height) = (size.width as usize, size.height as usize);
        let mut kept = vec![0; image.bytes.len()];
        let mut keep = |rows: Range<usize>, columns: Range<usize>| {
            let mut copy = |bytes: Range<usize>| {
                kept.get_mut(bytes.clone())?
                    .copy_from_slice(image.bytes.get(bytes)?);
                Some(())
            };
            if columns.len() == width {
                return copy(rows.start * width * 4..rows.end * width * 4);
            }
            rows.into_iter()
                .filter(|_| !columns.is_empty())
                .try_for_each(|row| {
                    copy((row * width + columns.start) * 4..(row * width + columns.end) * 4)
                })
        };
        let mut below = 0;
        for_each_band(size, areas, |band| {
            keep(below..band.rows.start, 0..width)?;
            below = band.rows.end;
            let mut right = 0;
            for span in band.spans {
                keep(band.rows.clone(), right..span.start)?;
                right = span.end;
            }
            keep(band.rows, right..width)
        })?;
        keep(below..height, 0..width)?;
        image.bytes = Arc::new(kept);
        Some(())
    }

    /// About how many bytes others changed in the window since
    /// [`Self::images_for_present`], to be carried into the new image.
    pub fn changed_meanwhile(&self) -> u64 {
        self.presentation_changes.as_ref().map_or(0, |changes| {
            changes
                .areas
                .iter()
                .map(|area| copy_bytes(area.width, area.height))
                .sum()
        })
    }

    /// Takes the images a Present's copies made and answers the pixels they
    /// replace. The pixmap may have a new key since. `areas` are the Present's,
    /// in the window: there its own pixels stay, elsewhere what others drew
    /// meanwhile does.
    pub fn swap_present_images(
        &mut self,
        pixmap: XResourceId,
        window: XResourceId,
        mut made: Self,
        update: &mut AuthorityCpuBufferUpdate,
        areas: &[Rect],
    ) -> Vec<Arc<Vec<u8>>> {
        let mut spent = Vec::new();
        if let Some((key, mut image)) = made.buffers.pop_first() {
            image.drawable = pixmap.local;
            spent.extend(self.buffers.insert(pixmap, image).map(|old| old.bytes));
            if let Some(damage) = made.export_damage.remove(&key) {
                self.restore_export_damage(pixmap, &damage.rects);
            }
        }
        let changes = self.presentation_changes.take();
        if let Some(mut image) = made.presentations.remove(&window) {
            if let Some(current) = self.presentations.get(&window) {
                let changes = changes.map_or_else(Vec::new, |changes| changes.areas);
                carry_over(current, &changes, &mut image, update, areas);
            }
            spent.extend(
                self.presentations
                    .insert(window, image)
                    .map(|old| old.bytes),
            );
        }
        spent.extend(made.into_pixels());
        spent
    }

    pub fn into_pixels(self) -> impl Iterator<Item = Arc<Vec<u8>>> {
        self.buffers
            .into_values()
            .chain(self.presentations.into_values())
            .map(|image| image.bytes)
    }
}

/// Makes `image` and `update` follow `current`, of which they were made
/// before `changes`.
fn carry_over(
    current: &AuthorityCpuBufferSnapshot,
    changes: &[Rect],
    image: &mut AuthorityCpuBufferSnapshot,
    update: &mut AuthorityCpuBufferUpdate,
    areas: &[Rect],
) {
    // Shared with the image, which would be copied to be changed.
    if !changes.is_empty()
        && let AuthorityCpuBufferUpdate::Replace(update) = update
    {
        update.bytes = Arc::default();
    }
    for change in changes {
        let own = areas
            .iter()
            .any(|area| intersect_rects(*area, *change).is_some())
            .then(|| packed_patch_region(image, *change))
            .flatten();
        let _ = copy_areas(current, image, &[*change], (0, 0));
        if let Some(own) = own {
            let origin = (own.rect.x, own.rect.y);
            let _ = copy_areas(&as_image(own, image), image, areas, origin);
        }
    }
    image.generation = current.generation.saturating_add(1);
    match update {
        AuthorityCpuBufferUpdate::Replace(update) => *update = image.clone(),
        AuthorityCpuBufferUpdate::Patch(update) => update.generation = image.generation,
        AuthorityCpuBufferUpdate::PatchBatch(update) => {
            update.generation = image.generation;
            // A patch may hold more than the Present's areas.
            for patch in &mut update.patches {
                let origin = (-patch.rect.x, -patch.rect.y);
                let changes = changes
                    .iter()
                    .map(|change| Rect {
                        x: change.x - patch.rect.x,
                        y: change.y - patch.rect.y,
                        ..*change
                    })
                    .collect::<Vec<_>>();
                let mut pixels = as_image(
                    AuthorityCpuBufferPatchRegion {
                        rect: patch.rect,
                        bytes: std::mem::take(&mut patch.bytes),
                    },
                    image,
                );
                let _ = copy_areas(image, &mut pixels, &changes, origin);
                patch.bytes = pixels.bytes;
            }
        }
    }
}

/// A packed part of `of` as an image of its own.
fn as_image(
    part: AuthorityCpuBufferPatchRegion,
    of: &AuthorityCpuBufferSnapshot,
) -> AuthorityCpuBufferSnapshot {
    AuthorityCpuBufferSnapshot {
        handle: of.handle,
        drawable: of.drawable,
        size: Size {
            width: part.rect.width,
            height: part.rect.height,
        },
        stride: part.rect.width as u32 * 4,
        format: of.format,
        generation: of.generation,
        bytes: part.bytes,
    }
}

/// The pixels an update holds.
pub(crate) fn update_pixels(update: AuthorityCpuBufferUpdate) -> Vec<Arc<Vec<u8>>> {
    match update {
        AuthorityCpuBufferUpdate::Replace(image) => vec![image.bytes],
        AuthorityCpuBufferUpdate::Patch(patch) => vec![patch.bytes],
        AuthorityCpuBufferUpdate::PatchBatch(batch) => {
            batch.patches.into_iter().map(|patch| patch.bytes).collect()
        }
    }
}
