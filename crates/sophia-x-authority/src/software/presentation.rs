//! Composing a window's pixels into its toplevel's presentation buffer.
//!
//! Each window keeps its own buffer, and the toplevel's presentation is what
//! the screen shows: a window's damage copied in, with whatever is stacked
//! over it copied over that (t188). IncludeInferiors runs the other way,
//! composing the inferiors into a window's buffer for a draw and scattering
//! the result back out (t181).

use std::sync::Arc;

use sophia_protocol::{Rect, Size};

use super::areas::{Selection, copy_areas, copy_selection, mask_to_shape};
use super::present_images::XPresentationChanges;
use super::raster_ops::copy_buffer_region;
use super::{
    AUTHORITY_CPU_PATCH_BATCH_MAX_RECTS, AuthorityCpuBufferPatchBatch, AuthorityCpuBufferSnapshot,
    AuthorityCpuBufferUpdate, X_AUTHORITY_CPU_BUFFER_FORMAT_ARGB8888,
    X_AUTHORITY_CPU_BUFFER_FORMAT_XRGB8888, X_AUTHORITY_SOFTWARE_BUFFER_MAX_BYTES, XResourceId,
    XSoftwareBufferStore, coalesce_damage, packed_patch_region,
};

impl XSoftwareBufferStore {
    /// Compose a window's damage into its toplevel's presentation buffer.
    ///
    /// `shape` is the toplevel's bounding shape when it has one. The pixels
    /// outside it are cleared to transparent and the buffer is published as
    /// ARGB rather than XRGB, which is all it takes to make the shape real:
    /// the renderer already alpha-blends an ARGB layer over whatever is
    /// beneath it, so the cleared area stops being this window and starts
    /// being the desktop behind it.
    ///
    /// `stacking` says what else is on screen where the source is: the part
    /// of the source its ancestors leave visible, and the windows stacked
    /// over it. Each damaged rectangle is recomposed from the source and then
    /// from those windows, so a draw on a parent never covers a mapped child.
    #[allow(clippy::too_many_arguments)]
    pub fn present_window_damage(
        &mut self,
        presentation: XResourceId,
        presentation_size: Size,
        source: XResourceId,
        source_offset_x: i32,
        source_offset_y: i32,
        damage: &[Rect],
        shape: Option<&[Rect]>,
        stacking: &XPresentStacking,
    ) -> Option<AuthorityCpuBufferUpdate> {
        let (source_drawable, source_size) = {
            let source_buffer = self.buffers.get(&source)?;
            (source_buffer.drawable, source_buffer.size)
        };
        if presentation_size.width <= 0 || presentation_size.height <= 0 {
            return None;
        }
        let desired_size = if source_drawable == presentation.local {
            presentation_size
        } else {
            self.presented_size(
                presentation,
                presentation_size,
                source_size,
                (source_offset_x, source_offset_y),
            )
        };
        let replace = self
            .presentations
            .get(&presentation)
            .is_none_or(|buffer| buffer.size != desired_size)
            || stacking.previous_offset != (0, 0);
        if replace {
            let previous = self.presentations.get(&presentation).cloned();
            let width = usize::try_from(desired_size.width).ok()?;
            let height = usize::try_from(desired_size.height).ok()?;
            let stride = width.checked_mul(4)?;
            let byte_len = stride.checked_mul(height)?;
            if width == 0 || height == 0 || byte_len > X_AUTHORITY_SOFTWARE_BUFFER_MAX_BYTES {
                return None;
            }
            let handle = self.allocate_handle();
            let generation = self
                .presentations
                .get(&presentation)
                .map_or(0, |buffer| buffer.generation);
            self.presentations.insert(
                presentation,
                AuthorityCpuBufferSnapshot {
                    handle,
                    drawable: presentation.local,
                    size: desired_size,
                    stride: u32::try_from(stride).ok()?,
                    format: X_AUTHORITY_CPU_BUFFER_FORMAT_XRGB8888,
                    generation,
                    bytes: Arc::new(vec![0; byte_len]),
                },
            );
            if let Some(previous) = previous
                && let Some(buffer) = self.presentations.get_mut(&presentation)
            {
                copy_buffer_region(
                    &previous,
                    buffer,
                    Rect {
                        x: 0,
                        y: 0,
                        width: previous.size.width,
                        height: previous.size.height,
                    },
                    stacking.previous_offset.0,
                    stacking.previous_offset.1,
                );
            }
        }
        let source = self.buffers.get(&source)?;
        let presentation_buffer = self.presentations.get_mut(&presentation)?;
        let areas = damage
            .iter()
            .filter_map(|rect| {
                let placed = translate_rect(*rect, source_offset_x, source_offset_y);
                stacking
                    .source_clip
                    .map_or(Some(placed), |clip| intersect_rects(placed, clip))
            })
            .collect::<Vec<_>>();
        let shown = Selection {
            areas: &areas,
            except: &stacking.covers,
            unless: &[],
        };
        let presentation_damage = copy_selection(
            source,
            presentation_buffer,
            shown,
            (source_offset_x, source_offset_y),
        )?;
        for layer in &stacking.above {
            let Some(buffer) = self.buffers.get(&layer.window) else {
                continue;
            };
            let covered = presentation_damage
                .iter()
                .filter_map(|rect| intersect_rects(*rect, layer.clip))
                .collect::<Vec<_>>();
            copy_areas(buffer, presentation_buffer, &covered, (layer.x, layer.y))?;
        }
        XPresentationChanges::note(
            &mut self.presentation_changes,
            presentation,
            &presentation_damage,
        );
        Self::finish_presentation(presentation_buffer, presentation_damage, replace, shape)
    }

    /// The size of a window's image once a pixmap is presented at `offset`: it
    /// grows with what is shown, up to the window.
    pub(super) fn presented_size(
        &self,
        presentation: XResourceId,
        presentation_size: Size,
        source_size: Size,
        offset: (i32, i32),
    ) -> Size {
        let extent = |offset: i32, source: i32, limit: i32| {
            offset.saturating_add(source).clamp(1, limit.max(1))
        };
        let width = extent(offset.0, source_size.width, presentation_size.width);
        let height = extent(offset.1, source_size.height, presentation_size.height);
        let shown = self
            .presentations
            .get(&presentation)
            .map(|image| image.size);
        Size {
            width: shown.map_or(width, |shown| {
                shown.width.max(width).min(presentation_size.width)
            }),
            height: shown.map_or(height, |shown| {
                shown.height.max(height).min(presentation_size.height)
            }),
        }
    }

    /// A map only changes the newly visible pixels. The parent drawable may
    /// predate the current presentation, especially after PresentPixmap.
    pub(crate) fn overlay_mapped_children(
        &mut self,
        top: XResourceId,
        layers: &[XPresentLayer],
        shape: Option<&[Rect]>,
    ) -> Option<AuthorityCpuBufferUpdate> {
        let presentation = self.presentations.get_mut(&top)?;
        let mut damage = Vec::new();
        for layer in layers {
            let source = self.buffers.get(&layer.window)?;
            if let Some(rect) = copy_buffer_region(
                source,
                presentation,
                translate_rect(layer.clip, -layer.x, -layer.y),
                layer.x,
                layer.y,
            ) {
                damage.push(rect);
            }
        }
        XPresentationChanges::note(&mut self.presentation_changes, top, &damage);
        Self::finish_presentation(presentation, damage, false, shape)
    }

    fn finish_presentation(
        presentation_buffer: &mut AuthorityCpuBufferSnapshot,
        presentation_damage: Vec<Rect>,
        replace: bool,
        shape: Option<&[Rect]>,
    ) -> Option<AuthorityCpuBufferUpdate> {
        // A shaped presentation carries alpha, an unshaped one does not.
        // Crossing between the two changes how every pixel in the buffer is
        // read, so the whole buffer has to ship rather than a patch that the
        // receiver would interpret under the old format.
        let target_format = match shape {
            Some(_) => X_AUTHORITY_CPU_BUFFER_FORMAT_ARGB8888,
            None => X_AUTHORITY_CPU_BUFFER_FORMAT_XRGB8888,
        };
        let format_changed = presentation_buffer.format != target_format;
        presentation_buffer.format = target_format;
        if let Some(shape) = shape {
            // Only the damaged rectangles are masked. Everything outside them
            // was masked when it was drawn, and re-masking the whole buffer
            // every frame would cost the window's area per damage event.
            mask_to_shape(presentation_buffer, &presentation_damage, shape)?;
        }
        let replace = replace || format_changed;
        presentation_buffer.generation = presentation_buffer.generation.checked_add(1)?;
        // A busy client is not a reason to resend the window. The transport
        // carries at most 32 rectangles, and a damage list longer than that
        // used to fall back to replacing the whole presentation buffer -- which
        // is the common case for a browser, the one client whose buffers are
        // largest. Coalescing merges the list down to the bound instead, and
        // the merged cover is a superset of the damage, so the patch carries
        // pixels that are already correct in the buffer it is read from.
        //
        // The bound itself does not move. It is validated identically on both
        // sides of the wire, so raising it would have to move the encoder, both
        // guards, and the renderer's capacity refusal together.
        if replace {
            return Some(AuthorityCpuBufferUpdate::Replace(
                presentation_buffer.clone(),
            ));
        }
        let coalesced = presentation_damage.len() > AUTHORITY_CPU_PATCH_BATCH_MAX_RECTS;
        let presentation_damage =
            coalesce_damage(presentation_damage, AUTHORITY_CPU_PATCH_BATCH_MAX_RECTS);
        // Past a point a merged cover stops being cheaper than the buffer.
        // Half the area is where it has lost the argument: the batch still
        // carries per-rectangle headers and the receiver still walks them,
        // for a saving that is no longer most of the frame.
        //
        // A short damage list is sent as it stands, unless it overlaps itself
        // so much that its patches hold more than the buffer does.
        let buffer_area = usize::try_from(presentation_buffer.size.width)
            .ok()?
            .saturating_mul(usize::try_from(presentation_buffer.size.height).ok()?);
        let covered = coverage_area(&presentation_damage);
        if covered > buffer_area || (coalesced && covered.saturating_mul(2) >= buffer_area) {
            return Some(AuthorityCpuBufferUpdate::Replace(
                presentation_buffer.clone(),
            ));
        }
        let patches = presentation_damage
            .into_iter()
            .map(|rect| packed_patch_region(presentation_buffer, rect))
            .collect::<Option<Vec<_>>>()?;
        Some(AuthorityCpuBufferUpdate::PatchBatch(
            AuthorityCpuBufferPatchBatch {
                handle: presentation_buffer.handle,
                drawable: presentation_buffer.drawable,
                size: presentation_buffer.size,
                stride: presentation_buffer.stride,
                format: presentation_buffer.format,
                generation: presentation_buffer.generation,
                patches,
            },
        ))
    }

    /// Copy each inferior's visible pixels into `target`, bottom to top, so
    /// a draw through them starts from what is on screen (IncludeInferiors).
    pub(crate) fn compose_inferiors(
        &mut self,
        target: XResourceId,
        size: Size,
        inferiors: &[XPresentLayer],
    ) -> Option<()> {
        let handle = self.allocate_handle();
        self.ensure(target, size, handle)?;
        for layer in inferiors {
            let Some(source) = self.buffers.get(&layer.window).cloned() else {
                continue;
            };
            let buffer = self.buffers.get_mut(&target)?;
            copy_buffer_region(
                &source,
                buffer,
                translate_rect(layer.clip, -layer.x, -layer.y),
                layer.x,
                layer.y,
            );
        }
        Some(())
    }

    /// Copy what a draw through the inferiors left in `target` back into
    /// each of them, and return the inferiors that changed, each with the
    /// changed part in its own coordinates.
    pub(crate) fn scatter_to_inferiors(
        &mut self,
        target: XResourceId,
        inferiors: &[(XPresentLayer, Size)],
    ) -> Vec<(XResourceId, Rect)> {
        let mut changed = Vec::new();
        let Some(composed) = self.buffers.get(&target).cloned() else {
            return changed;
        };
        for (layer, size) in inferiors {
            let local = translate_rect(layer.clip, -layer.x, -layer.y);
            let Some(drawn) = self.image_region(target, layer.clip) else {
                continue;
            };
            if self.image_region(layer.window, local).as_ref() == Some(&drawn) {
                continue;
            }
            let handle = self.allocate_handle();
            let Some((buffer, replaced)) = self.ensure(layer.window, *size, handle) else {
                continue;
            };
            if copy_buffer_region(&composed, buffer, layer.clip, -layer.x, -layer.y).is_none() {
                continue;
            }
            let Some(generation) = buffer.generation.checked_add(1) else {
                continue;
            };
            buffer.generation = generation;
            self.note_export_damage(layer.window, replaced, Some(local));
            changed.push((layer.window, local));
        }
        changed
    }
}

/// What covers a window inside its toplevel, in presentation coordinates.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct XPresentStacking {
    /// The part of the source its ancestors leave visible; `None` when the
    /// source is the toplevel itself.
    pub source_clip: Option<Rect>,
    /// The viewable windows over the source, bottom to top.
    pub above: Vec<XPresentLayer>,
    /// Where the source is hidden and the frame keeps what it has. A Present
    /// uses these and not `above`: a window's own buffer can be older than
    /// what it presented.
    pub covers: Vec<Rect>,
    /// Where the previous frame's pixels go in this one, after a resize.
    pub previous_offset: (i32, i32),
}

/// One window composed over the source.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct XPresentLayer {
    pub window: XResourceId,
    /// The window's origin.
    pub x: i32,
    pub y: i32,
    /// The part of the window its ancestors leave visible.
    pub clip: Rect,
}

pub(crate) fn translate_rect(rect: Rect, dx: i32, dy: i32) -> Rect {
    Rect {
        x: rect.x.saturating_add(dx),
        y: rect.y.saturating_add(dy),
        ..rect
    }
}

pub(crate) fn intersect_rects(a: Rect, b: Rect) -> Option<Rect> {
    let left = a.x.max(b.x);
    let top = a.y.max(b.y);
    let right = a.x.saturating_add(a.width).min(b.x.saturating_add(b.width));
    let bottom =
        a.y.saturating_add(a.height)
            .min(b.y.saturating_add(b.height));
    (right > left && bottom > top).then(|| Rect {
        x: left,
        y: top,
        width: right - left,
        height: bottom - top,
    })
}

/// The area a damage list covers, counting overlap twice.
///
/// An over-count is the safe direction here: it can only push the decision
/// toward replacing the buffer, which is always correct and merely less clever.
pub(super) fn coverage_area(rects: &[Rect]) -> usize {
    rects
        .iter()
        .map(|rect| {
            usize::try_from(rect.width.max(0))
                .unwrap_or(0)
                .saturating_mul(usize::try_from(rect.height.max(0)).unwrap_or(0))
        })
        .fold(0usize, usize::saturating_add)
}
