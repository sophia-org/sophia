//! The images of one large Present, made in a store of their own while the
//! runtime goes on, and put in place afterwards (t437).

use std::collections::BTreeMap;
use std::sync::Arc;

use sophia_protocol::{Rect, Size};

use super::areas::{Selection, copy_areas, copy_selection, for_each_band_of};
use super::presentation::intersect_rects;
use super::{
    AuthorityCpuBufferPatchRegion, AuthorityCpuBufferSnapshot, AuthorityCpuBufferUpdate,
    XResourceId, XSoftwareBufferStore,
};

/// Where others drew in the window's image since its copy was begun, in tiles.
/// What is noted never grows, and scattered draws do not add up to much more
/// than they changed.
#[derive(Debug)]
pub(super) struct XPresentationChanges {
    window: XResourceId,
    size: Size,
    /// By row, then column.
    tiles: Vec<bool>,
}

impl XPresentationChanges {
    const TILE: i32 = 32;

    fn new(window: XResourceId, size: Size) -> Self {
        let mut changes = Self {
            window,
            size,
            tiles: Vec::new(),
        };
        let rows = (size.height as usize).div_ceil(Self::TILE as usize);
        changes.tiles = vec![false; changes.across() * rows];
        changes
    }

    fn across(&self) -> usize {
        (self.size.width as usize).div_ceil(Self::TILE as usize)
    }

    pub(super) fn note(changes: &mut Option<Self>, window: XResourceId, damage: &[Rect]) {
        let Some(changes) = changes.as_mut().filter(|changes| changes.window == window) else {
            return;
        };
        let across = changes.across();
        let whole = Rect {
            x: 0,
            y: 0,
            width: changes.size.width,
            height: changes.size.height,
        };
        for area in damage
            .iter()
            .filter_map(|area| intersect_rects(*area, whole))
        {
            let tiles = |from: i32, length: i32| {
                (from / Self::TILE) as usize..((from + length - 1) / Self::TILE) as usize + 1
            };
            let columns = tiles(area.x, area.width);
            for row in tiles(area.y, area.height) {
                changes.tiles[row * across..][columns.clone()].fill(true);
            }
        }
    }

    /// The tiles, those side by side as one.
    fn areas(&self) -> Vec<Rect> {
        let across = self.across().max(1);
        let mut areas = Vec::new();
        for (row, tiles) in self.tiles.chunks_exact(across).enumerate() {
            let mut column = 0;
            for run in tiles.chunk_by(|a, b| a == b) {
                if run[0] {
                    let (x, y) = (column * Self::TILE, row as i32 * Self::TILE);
                    areas.push(Rect {
                        x,
                        y,
                        width: (run.len() as i32 * Self::TILE).min(self.size.width - x),
                        height: Self::TILE.min(self.size.height - y),
                    });
                }
                column += run.len() as i32;
            }
        }
        areas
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
        // With no image yet there is nothing to carry over.
        self.presentation_changes = self
            .presentations
            .get(&window)
            .map(|image| XPresentationChanges::new(window, image.size));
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

    /// Lets go of the window's old image, keeping what the Present will not fill:
    /// all but its `areas`, and those too where `covers` hide the window. While the image is shared, a draw in the window
    /// has to copy all of it first.
    pub fn part_from_window(
        &mut self,
        window: XResourceId,
        areas: &[Rect],
        covers: &[Rect],
    ) -> Option<()> {
        let image = self.presentations.get_mut(&window)?;
        let mut kept = AuthorityCpuBufferSnapshot {
            bytes: Arc::new(vec![0; image.bytes.len()]),
            ..image.clone()
        };
        let whole = Rect {
            x: 0,
            y: 0,
            width: image.size.width,
            height: image.size.height,
        };
        let rest = Selection {
            areas: &[whole],
            except: areas,
            unless: covers,
        };
        copy_selection(image, &mut kept, rest, (0, 0))?;
        *image = kept;
        Some(())
    }

    /// Whether `covers` hide all of `areas`, or none of them is in the window.
    pub fn hides_all(size: Size, areas: &[Rect], covers: &[Rect]) -> bool {
        let selection = Selection {
            areas,
            except: covers,
            unless: &[],
        };
        // Stops at the first band there is.
        for_each_band_of(size, selection, |_| None).is_some()
    }

    /// About how many bytes others changed in the window since
    /// [`Self::images_for_present`], to be carried into the new image.
    pub fn changed_meanwhile(&self) -> u64 {
        self.presentation_changes.as_ref().map_or(0, |changes| {
            changes
                .areas()
                .iter()
                .map(|area| copy_bytes(area.width, area.height))
                .sum()
        })
    }

    /// Takes the images a Present's copies made and answers the pixels they
    /// replace. The pixmap may have a new key since. `areas` are the Present's,
    /// in the window: there its own pixels stay, elsewhere, and where `covers`
    /// hide the window, what others drew meanwhile does.
    pub fn swap_present_images(
        &mut self,
        pixmap: XResourceId,
        window: XResourceId,
        mut made: Self,
        update: &mut AuthorityCpuBufferUpdate,
        areas: &[Rect],
        covers: &[Rect],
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
                let changes = changes.map_or_else(Vec::new, |changes| changes.areas());
                let theirs = Selection {
                    areas: &changes,
                    except: areas,
                    unless: covers,
                };
                carry_over(current, theirs, &mut image, update);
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
    changes: Selection<'_>,
    image: &mut AuthorityCpuBufferSnapshot,
    update: &mut AuthorityCpuBufferUpdate,
) {
    // Shared with the image, which would be copied to be changed.
    if !changes.areas.is_empty()
        && let AuthorityCpuBufferUpdate::Replace(update) = update
    {
        update.bytes = Arc::default();
    }
    let _ = copy_selection(current, image, changes, (0, 0));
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
                    .areas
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
