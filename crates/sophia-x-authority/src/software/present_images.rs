//! The images of one large Present, made in a store of their own while the
//! runtime goes on, and put in place afterwards (t437).

use std::collections::BTreeMap;
use std::sync::Arc;

use sophia_protocol::{Rect, Size};

use super::areas::{Selection, for_each_band_of};
use super::pixel_mask::{ChangedPixels, PixelMask, copy_span};
use super::raster_ops::bytes_mut;
use super::{
    AuthorityCpuBufferSnapshot, AuthorityCpuBufferUpdate, XResourceId, XSoftwareBufferStore,
};

/// Where others drew in the window's image since the service began to copy it.
#[derive(Debug)]
pub(super) struct XPresentationChanges {
    window: XResourceId,
    pixels: ChangedPixels,
}

impl XPresentationChanges {
    pub(super) fn note(changes: &mut Option<Self>, window: XResourceId, damage: &[Rect]) {
        if let Some(changes) = changes.as_mut().filter(|changes| changes.window == window) {
            changes.pixels.note(damage);
        }
    }
}

/// The images a Present is made in while the runtime goes on. Nobody else
/// holds their pixels or, for their sake, those of the images shown, so a draw
/// changes those in place. What they need of them the service copies in, a
/// slice at a time.
#[derive(Debug)]
pub struct XPresentAside {
    pub(crate) images: XSoftwareBufferStore,
    window: XResourceId,
    /// The name the pixmap has in `images`; it may have another one since.
    pixmap: XResourceId,
    /// What the Present leaves of the window's image.
    window_rest: PixelMask,
    /// What is needed of the pixmap's image: all the client's file does not
    /// fill, or without a file what is presented.
    pixmap_part: PixelMask,
    /// Whether the pixmap's image is brought up to date from a file.
    from_file: bool,
}

impl XPresentAside {
    /// Makes room for the images and works out what the service has to copy.
    /// `areas` are the Present's in the pixmap, `in_window` in the window, and
    /// `covers` hide the window. Answers whether there is anything to copy.
    pub fn prepare(
        &mut self,
        from_file: bool,
        areas: &[Rect],
        in_window: &[Rect],
        covers: &[Rect],
    ) -> bool {
        self.from_file = from_file;
        let images = &mut self.images;
        let whole = |size: Size| {
            [Rect {
                x: 0,
                y: 0,
                width: size.width,
                height: size.height,
            }]
        };
        if let Some(image) = images.presentations.get_mut(&self.window) {
            let rest = Selection {
                areas: &whole(image.size),
                except: in_window,
                unless: covers,
            };
            self.window_rest = PixelMask::of(image.size, rest);
            make_room(image, &self.window_rest);
        }
        if let Some(image) = images.buffers.get_mut(&self.pixmap) {
            let whole = whole(image.size);
            let (areas, except) = if from_file {
                (&whole[..], areas)
            } else {
                (areas, &[][..])
            };
            let part = Selection {
                areas,
                except,
                unless: &[],
            };
            self.pixmap_part = PixelMask::of(image.size, part);
            make_room(image, &self.pixmap_part);
        }
        !self.finished()
    }

    fn finished(&self) -> bool {
        self.window_rest.finished() && self.pixmap_part.finished()
    }
}

/// The smallest page of any host.
const PAGE_BYTES: usize = 4096;

/// New memory for all of an image. If the service will copy into it, each page
/// is written to now: the host gives a page at its first use, which takes
/// longer than to copy into it.
fn make_room(image: &mut AuthorityCpuBufferSnapshot, copied: &PixelMask) {
    let mut pixels = vec![0; image.stride as usize * image.size.height as usize];
    if !copied.finished() {
        // The compiler would leave out zeros written over zeros.
        for page in std::hint::black_box(&mut pixels).chunks_mut(PAGE_BYTES) {
            page[0] = 0;
        }
    }
    image.bytes = Arc::new(pixels);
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

    /// Begins the images of one Present: like the two it changes, without
    /// their pixels, and with the handles they may need.
    pub fn images_for_present(
        &mut self,
        pixmap: XResourceId,
        window: XResourceId,
    ) -> XPresentAside {
        let next_handle = self.allocate_handle();
        // One for the pixmap's image and one for the window's.
        self.allocate_handle();
        self.presentation_changes = None;
        let image = |images: &BTreeMap<_, AuthorityCpuBufferSnapshot>, key| {
            images
                .get(&key)
                .map(|image| AuthorityCpuBufferSnapshot {
                    bytes: Arc::default(),
                    ..*image
                })
                .map(|image| (key, image))
                .into_iter()
                .collect()
        };
        XPresentAside {
            images: Self {
                next_handle,
                buffers: image(&self.buffers, pixmap),
                presentations: image(&self.presentations, window),
                // Always noted: somebody may start to follow the pixmap meanwhile.
                export_damage: BTreeMap::from([(pixmap, Default::default())]),
                ..Self::default()
            },
            window,
            pixmap,
            window_rest: PixelMask::default(),
            pixmap_part: PixelMask::default(),
            from_file: false,
        }
    }

    /// Copies about `limit` bytes of what `aside` needs, and answers whether
    /// that was the last. The images must be the ones it was begun with. What
    /// others draw in the window from the first slice on is noted.
    pub fn copy_present_slice(
        &mut self,
        aside: &mut XPresentAside,
        pixmap: XResourceId,
        limit: usize,
    ) -> bool {
        let mut left = limit;
        if let Some(shown) = self.presentations.get(&aside.window)
            && let Some(image) = aside.images.presentations.get_mut(&aside.window)
        {
            if aside.window_rest.untouched() {
                self.presentation_changes = Some(XPresentationChanges {
                    window: aside.window,
                    pixels: ChangedPixels::new(shown.size),
                });
            }
            let _ = aside.window_rest.copy_rows(shown, image, &mut left);
        }
        if let Some(shown) = self.buffers.get(&pixmap)
            && let Some(image) = aside.images.buffers.get_mut(&aside.pixmap)
        {
            let _ = aside.pixmap_part.copy_rows(shown, image, &mut left);
        }
        aside.finished()
    }

    /// Whether `covers` hide all of `areas`, or none of them is in the window.
    pub fn hides_all(size: Size, areas: &[Rect], covers: &[Rect]) -> bool {
        // Asked at every visit of a Present that waits, whose list may be long:
        // most often its first area answers.
        if areas.len() > 1 && !Self::hides_all(size, &areas[..1], covers) {
            return false;
        }
        let selection = Selection {
            areas,
            except: covers,
            unless: &[],
        };
        // Stops at the first band there is.
        for_each_band_of(size, selection, |_| None).is_some()
    }

    /// About how many bytes others changed in the window since the first slice
    /// was copied, to be carried into the new image.
    pub fn changed_meanwhile(&self) -> u64 {
        self.presentation_changes
            .as_ref()
            .map_or(0, |changes| changes.pixels.copy_bytes())
    }

    /// Takes the images a Present's copies made and answers the pixels they
    /// replace. Where the Present is seen its own pixels stay, elsewhere what
    /// others drew meanwhile does.
    pub fn swap_present_images(
        &mut self,
        pixmap: XResourceId,
        aside: XPresentAside,
        update: &mut AuthorityCpuBufferUpdate,
    ) -> Vec<Arc<Vec<u8>>> {
        let XPresentAside {
            images: mut made,
            window,
            pixmap: key,
            window_rest,
            from_file,
            ..
        } = aside;
        let mut spent = Vec::new();
        // Without a file it is part of a copy, and nothing changed in it.
        if from_file && let Some(mut image) = made.buffers.remove(&key) {
            image.drawable = pixmap.local;
            spent.extend(self.buffers.insert(pixmap, image).map(|old| old.bytes));
            if let Some(damage) = made.export_damage.remove(&key) {
                self.restore_export_damage(pixmap, &damage.rects);
            }
        }
        let changes = self.presentation_changes.take();
        if let Some(mut image) = made.presentations.remove(&window) {
            if let Some(current) = self.presentations.get(&window) {
                if let Some(changes) = changes {
                    carry_over(current, &changes.pixels, &window_rest, &mut image, update);
                }
                follow(current, &mut image, update);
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

/// Copies what `changes` name of `current` into `image`, inside `rest`, and
/// from there into the patches of `update`, which may hold more than the
/// Present's areas.
fn carry_over(
    current: &AuthorityCpuBufferSnapshot,
    changes: &ChangedPixels,
    rest: &PixelMask,
    image: &mut AuthorityCpuBufferSnapshot,
    update: &mut AuthorityCpuBufferUpdate,
) {
    // Shared with the image, which would be copied to be changed.
    if let AuthorityCpuBufferUpdate::Replace(update) = update {
        update.bytes = Arc::default();
    }
    let whole = Rect {
        x: 0,
        y: 0,
        width: image.size.width,
        height: image.size.height,
    };
    let stride = image.stride;
    let target = bytes_mut(image);
    let _ = changes.for_each_span(whole, Some(rest), |row, span| {
        copy_span(current, target, stride, row, span)
    });
    if let AuthorityCpuBufferUpdate::PatchBatch(update) = update {
        for patch in &mut update.patches {
            let (left, top) = (patch.rect.x as usize, patch.rect.y as usize);
            let across = patch.rect.width as usize * 4;
            let pixels = Arc::make_mut(&mut patch.bytes);
            let _ = changes.for_each_span(patch.rect, None, |row, span| {
                let from = row * stride as usize + span.start * 4;
                let to = (row - top) * across + (span.start - left) * 4;
                let bytes = span.len() * 4;
                pixels
                    .get_mut(to..to + bytes)?
                    .copy_from_slice(image.bytes.get(from..from + bytes)?);
                Some(())
            });
        }
    }
}

/// Makes `image` and `update` the ones after `current`.
fn follow(
    current: &AuthorityCpuBufferSnapshot,
    image: &mut AuthorityCpuBufferSnapshot,
    update: &mut AuthorityCpuBufferUpdate,
) {
    image.generation = current.generation.saturating_add(1);
    match update {
        AuthorityCpuBufferUpdate::Replace(update) => *update = image.clone(),
        AuthorityCpuBufferUpdate::Patch(update) => update.generation = image.generation,
        AuthorityCpuBufferUpdate::PatchBatch(update) => update.generation = image.generation,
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
