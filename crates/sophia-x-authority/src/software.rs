use std::collections::BTreeMap;
use std::sync::Arc;

use sophia_protocol::{Rect, Size};

use crate::{XFontHandle, XGraphicsContextValues, XPoint, XResourceId};

mod copy_plane;
pub(crate) mod fill_pattern;
pub(crate) mod geometry;
mod pixmap_exports;
mod presentation;
mod raster_ops;
mod raster_replay;
mod raster_variants;
mod render_gradient;
mod render_ops;
mod render_traps;
mod update;
mod window_background;
use pixmap_exports::XPixmapExportDamage;
pub(crate) use presentation::intersect_rects;
pub use presentation::{XPresentLayer, XPresentStacking};

use raster_ops::{
    XClipMask, copy_xrgb8888, draw_glyph, fill_rect, fill_rect_masked, put_image_pixels, set_pixel,
};
pub(crate) use raster_variants::{
    XAuthorityRasterCommand, XAuthorityRasterStore, XOwnedTextDraw, XRasterPoint,
    XRasterSatisfyOutcome, XRasterUnsupportedKind,
};
pub use raster_variants::{XPutImageSemantics, XRasterFallbackCause};
pub use render_gradient::{XRenderGeneratedSource, XRenderGradientGeometry, XRenderGradientStop};
pub use render_ops::XRenderPictFormatKind;
pub use render_ops::{X_RENDER_IDENTITY_TRANSFORM, XRenderPictureFilter, XRenderRepeat};
pub(crate) use render_ops::{
    XRenderSampleMapping, XRenderSamplePlane, render_operator_is_implemented,
};
pub(crate) use render_traps::{
    XRenderTrapezoid, XRenderTriangle, rasterize_trapezoids, rasterize_triangles, trapezoid_bounds,
    triangle_bounds,
};

use render_ops::{render_composite_rect, render_fill_rect};
pub(crate) use sophia_protocol::{
    AUTHORITY_CPU_PATCH_BATCH_MAX_RECTS, AuthorityCpuBufferPatch, AuthorityCpuBufferPatchBatch,
    AuthorityCpuBufferPatchRegion, AuthorityCpuBufferSnapshot, AuthorityCpuBufferUpdate,
};
pub use update::XAuthorityCpuDrawResult;
use update::{packed_patch_region, patch_is_representable};

pub const X_AUTHORITY_CPU_BUFFER_FORMAT_XRGB8888: u32 = u32::from_le_bytes(*b"XR24");
/// The format a shaped presentation buffer takes. The renderer blends a
/// layer in this format over what is beneath it, which is what turns a
/// cleared region into a hole rather than a black patch.
pub const X_AUTHORITY_CPU_BUFFER_FORMAT_ARGB8888: u32 = u32::from_le_bytes(*b"AR24");
pub const X_AUTHORITY_SOFTWARE_BUFFER_MAX_BYTES: usize = 64 * 1024 * 1024;

#[derive(Debug, Default)]
pub(crate) struct XSoftwareBufferStore {
    next_handle: u64,
    buffers: BTreeMap<XResourceId, AuthorityCpuBufferSnapshot>,
    presentations: BTreeMap<XResourceId, AuthorityCpuBufferSnapshot>,
    export_damage: BTreeMap<XResourceId, XPixmapExportDamage>,
    /// Each window's background tile, as the pixmap was when it was set.
    window_tiles: BTreeMap<XResourceId, AuthorityCpuBufferSnapshot>,
}

impl XSoftwareBufferStore {
    /// Whether this drawable already holds pixels written through the CPU path.
    ///
    /// Distinct from a presentation snapshot, which only windows acquire: a
    /// pixmap's pixels live here from its first upload.
    pub(crate) fn has_cpu_backing(&self, drawable: XResourceId) -> bool {
        self.buffers.contains_key(&drawable)
    }

    pub(crate) fn presentation_snapshot(
        &self,
        drawable: XResourceId,
    ) -> Option<&AuthorityCpuBufferSnapshot> {
        self.presentations.get(&drawable)
    }
    pub fn remove(&mut self, drawable: XResourceId) -> Option<AuthorityCpuBufferSnapshot> {
        self.presentations.remove(&drawable);
        self.export_damage.remove(&drawable);
        self.window_tiles.remove(&drawable);
        self.buffers.remove(&drawable)
    }

    /// Move retained pixmap pixels to a private key before its XID is reused.
    /// Existing exported snapshots keep their immutable storage and identity.
    pub(crate) fn rekey_pixmap(&mut self, from: XResourceId, to: XResourceId) {
        if let Some(damage) = self.export_damage.remove(&from) {
            self.export_damage.insert(to, damage);
        }
        if let Some(mut buffer) = self.buffers.remove(&from) {
            buffer.drawable = to.local;
            self.buffers.insert(to, buffer);
        }
    }

    /// A copy of the tile or stipple a graphics context names, if any.
    ///
    /// Copied rather than borrowed because the destination is borrowed
    /// mutably for the fill, and a pattern may legally be the destination
    /// itself.
    fn pattern_pixels(&self, gc: &XGraphicsContextValues) -> Option<AuthorityCpuBufferSnapshot> {
        let source = match gc.fill_style {
            crate::X_FILL_TILED => gc.tile,
            crate::X_FILL_STIPPLED | crate::X_FILL_OPAQUE_STIPPLED => gc.stipple,
            _ => None,
        }?;
        self.buffers.get(&source).cloned()
    }

    /// A copy of the clip pixmap a graphics context names, if any.
    ///
    /// Copied for the same reason as a pattern: the mask may legally be the
    /// destination, which is about to be borrowed mutably.
    fn clip_mask_pixels(&self, gc: &XGraphicsContextValues) -> Option<AuthorityCpuBufferSnapshot> {
        gc.clip_mask
            .and_then(|mask| self.buffers.get(&mask).cloned())
    }

    pub fn paint_damage(
        &mut self,
        drawable: XResourceId,
        size: Size,
        damage: &[Rect],
        gc: &XGraphicsContextValues,
    ) -> Option<XAuthorityCpuDrawResult> {
        // A tile or stipple reads another drawable's pixels, so it is taken
        // out of the store before the destination is borrowed mutably.
        let pattern_pixels = self.pattern_pixels(gc);
        let mask_pixels = self.clip_mask_pixels(gc);
        let handle = self.allocate_handle();
        let (buffer, replaced) = self.ensure(drawable, size, handle)?;
        let pattern = fill_pattern::fill_pattern(gc, pattern_pixels.as_ref());
        let clip_mask = XClipMask {
            pixels: mask_pixels.as_ref(),
            origin: (i32::from(gc.clip_x_origin), i32::from(gc.clip_y_origin)),
        };
        for rect in damage {
            fill_rect_masked(buffer, *rect, pattern, clip_mask, gc);
        }
        let published_damage = union_rects(damage);
        let result = finish_immutable_update(buffer, handle, replaced, published_damage);
        self.note_export_damage(drawable, replaced, published_damage);
        result
    }

    /// Lift a drawable's pixels into an owned sample plane, so compositing
    /// can read them while the destination is being written -- including
    /// when source and destination are the same drawable.
    ///
    /// A drawable with no backing yet samples as transparent black, which is
    /// what an untouched picture contains.
    pub(crate) fn render_sample_plane(
        &self,
        drawable: XResourceId,
        format: XRenderPictFormatKind,
        repeat: XRenderRepeat,
        transform: Option<[i32; 9]>,
        filter: XRenderPictureFilter,
    ) -> XRenderSamplePlane {
        let mapping = XRenderSampleMapping::new(transform, filter);
        match self.buffers.get(&drawable) {
            Some(buffer) => XRenderSamplePlane::from_buffer(buffer, format, repeat, mapping),
            None => XRenderSamplePlane::empty(repeat),
        }
    }

    /// Composite a sampled source, and optionally a mask, onto a rectangle
    /// of a picture.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn render_composite(
        &mut self,
        drawable: XResourceId,
        size: Size,
        op: u8,
        source: &XRenderSamplePlane,
        mask: Option<&XRenderSamplePlane>,
        component_alpha: bool,
        source_origin: (i32, i32),
        mask_origin: (i32, i32),
        rect: Rect,
        clip: Option<&[Rect]>,
        format: XRenderPictFormatKind,
    ) -> Option<XAuthorityCpuDrawResult> {
        let handle = self.allocate_handle();
        let (buffer, replaced) = self.ensure(drawable, size, handle)?;
        render_composite_rect(
            buffer,
            op,
            source,
            mask,
            component_alpha,
            source_origin,
            mask_origin,
            rect,
            clip,
            format,
        );
        let published_damage = Some(rect);
        let result = finish_immutable_update(buffer, handle, replaced, published_damage);
        self.note_export_damage(drawable, replaced, published_damage);
        result
    }

    /// Fill rectangles of a picture with one premultiplied color through a
    /// RENDER operator, clipped to the picture's translated clip list.
    pub(crate) fn render_fill(
        &mut self,
        drawable: XResourceId,
        size: Size,
        op: u8,
        color: [u8; 4],
        rects: &[Rect],
        clip: Option<&[Rect]>,
        format: XRenderPictFormatKind,
    ) -> Option<XAuthorityCpuDrawResult> {
        let handle = self.allocate_handle();
        let (buffer, replaced) = self.ensure(drawable, size, handle)?;
        for rect in rects {
            render_fill_rect(buffer, *rect, op, color, clip, format);
        }
        let published_damage = union_rects(rects);
        let result = finish_immutable_update(buffer, handle, replaced, published_damage);
        self.note_export_damage(drawable, replaced, published_damage);
        result
    }

    pub fn clear(
        &mut self,
        drawable: XResourceId,
        size: Size,
        rect: Rect,
        pixel: u32,
    ) -> Option<XAuthorityCpuDrawResult> {
        let handle = self.allocate_handle();
        let (buffer, replaced) = self.ensure(drawable, size, handle)?;
        fill_rect(buffer, rect, pixel, &XGraphicsContextValues::default());
        let published_damage = Some(rect);
        let result = finish_immutable_update(buffer, handle, replaced, published_damage);
        self.note_export_damage(drawable, replaced, published_damage);
        result
    }

    /// Paint one or more text runs.
    ///
    /// Placement is the server's: a glyph sits at its left side bearing from
    /// the pen and its own ascent above the baseline, and the pen advances by
    /// the character width whatever the glyph's ink measures
    /// (`mi/miglblt.c:139-172`). A character the face does not define takes
    /// the default character, and if the face has no usable default it is
    /// dropped entirely -- no ink and no advance.
    ///
    /// `ImageText` differs from `PolyText` in two ways, both taken from
    /// `miImageGlyphBlt`: it first fills a background box spanning the run's
    /// total advance and the *font's* ascent and descent, and it forces a copy
    /// function and a solid fill for both the box and the glyphs, so the
    /// graphics context's function and fill style are deliberately ignored.
    pub fn draw_text(
        &mut self,
        drawable: XResourceId,
        size: Size,
        draws: &[XTextDraw<'_>],
        gc: &XGraphicsContextValues,
    ) -> Option<XAuthorityCpuDrawResult> {
        let mask_pixels = self.clip_mask_pixels(gc);
        // PolyText paints through the fill style like any other request, so
        // under a tile or stipple its glyph ink is gathered as spans for the
        // pattern path; ImageText is always solid.
        let patterned = gc.fill_style != 0;
        let pattern_pixels = patterned.then(|| self.pattern_pixels(gc)).flatten();
        let handle = self.allocate_handle();
        let (buffer, replaced) = self.ensure(drawable, size, handle)?;
        let before = mask_pixels.as_ref().map(|_| Arc::clone(&buffer.bytes));
        let mut damage = Vec::with_capacity(draws.len());
        let mut ink = Vec::new();
        for draw in draws {
            if draw.text.is_empty() {
                continue;
            }
            let metrics = &draw.font.metrics;
            let top = draw.baseline.saturating_sub(i32::from(metrics.font_ascent));
            let height = i32::from(metrics.font_ascent.saturating_add(metrics.font_descent));
            let width = metrics.text_extents(draw.text).overall_width;
            let draw_gc;
            let raster_gc = if draw.image {
                draw_gc = XGraphicsContextValues {
                    function: crate::X_GX_COPY,
                    fill_style: 0,
                    ..gc.clone()
                };
                &draw_gc
            } else {
                gc
            };
            if draw.image {
                fill_rect(
                    buffer,
                    Rect {
                        x: draw.x,
                        y: top,
                        width,
                        height,
                    },
                    gc.background,
                    raster_gc,
                );
            }
            let mut pen = draw.x;
            for code in draw.text.iter().copied() {
                let Some((info, glyph)) = draw.font.glyph(code) else {
                    continue;
                };
                let left = pen.saturating_add(i32::from(info.left_side_bearing));
                let top = draw.baseline.saturating_sub(i32::from(info.ascent));
                if patterned && !draw.image {
                    glyph_spans(glyph, left, top, &mut ink);
                } else {
                    draw_glyph(buffer, left, top, glyph, gc.foreground, raster_gc);
                }
                pen = pen.saturating_add(i32::from(info.character_width));
            }
            damage.push(Rect {
                x: draw.x,
                y: top,
                width,
                height,
            });
        }
        if !ink.is_empty() {
            paint_spans(
                buffer,
                &vec![(gc.foreground, ink)],
                gc,
                pattern_pixels.as_ref(),
            );
        }
        let published_damage = union_rects(&damage);
        withhold(
            buffer,
            gc,
            mask_pixels.as_ref(),
            before.as_deref(),
            published_damage,
        );
        let result = finish_immutable_update(buffer, handle, replaced, published_damage);
        self.note_export_damage(drawable, replaced, published_damage);
        result
    }

    pub fn put_image(
        &mut self,
        drawable: XResourceId,
        size: Size,
        destination: Rect,
        data: &[u8],
        semantics: Option<&XPutImageSemantics>,
    ) -> Option<XAuthorityCpuDrawResult> {
        let len = usize::try_from(destination.width)
            .ok()?
            .checked_mul(usize::try_from(destination.height).ok()?)?
            .checked_mul(4)?;
        if data.len() < len
            || semantics.is_some_and(|s| crate::x11_pixmap_format(s.depth).is_none())
        {
            return None;
        }
        let gc = semantics.map(|semantics| &semantics.gc);
        let mask_pixels = gc.and_then(|gc| self.clip_mask_pixels(gc));
        let handle = self.allocate_handle();
        let (buffer, replaced) = self.ensure(drawable, size, handle)?;
        let before = mask_pixels.as_ref().map(|_| Arc::clone(&buffer.bytes));
        put_image_pixels(buffer, destination, data, semantics);
        let published_damage = Some(destination);
        if let Some(gc) = gc {
            withhold(
                buffer,
                gc,
                mask_pixels.as_ref(),
                before.as_deref(),
                published_damage,
            );
        }
        let result = finish_immutable_update(buffer, handle, replaced, published_damage);
        self.note_export_damage(drawable, replaced, published_damage);
        result
    }

    /// The size of a drawable's CPU buffer, when it has one.
    pub(crate) fn buffer_size(&self, drawable: XResourceId) -> Option<Size> {
        self.buffers.get(&drawable).map(|buffer| buffer.size)
    }

    /// The handle of a drawable's CPU buffer, when it has one.
    pub(crate) fn buffer_handle(&self, drawable: XResourceId) -> Option<u64> {
        self.buffers.get(&drawable).map(|buffer| buffer.handle)
    }

    pub fn ensure_image_backing(&mut self, drawable: XResourceId, size: Size) -> Option<()> {
        let handle = self.allocate_handle();
        self.ensure(drawable, size, handle).map(|_| ())
    }

    pub fn put_image_backing(
        &mut self,
        drawable: XResourceId,
        size: Size,
        destination: Rect,
        data: &[u8],
    ) -> Option<()> {
        let handle = self.allocate_handle();
        let (buffer, _) = self.ensure(drawable, size, handle)?;
        copy_xrgb8888(buffer, destination, data);
        buffer.generation = buffer.generation.checked_add(1)?;
        self.note_export_damage(drawable, false, Some(destination));
        Some(())
    }

    pub fn image_region(&self, drawable: XResourceId, region: Rect) -> Option<Vec<u8>> {
        let width = usize::try_from(region.width).ok()?;
        let height = usize::try_from(region.height).ok()?;
        let byte_len = width.checked_mul(height)?.checked_mul(4)?;
        if byte_len > X_AUTHORITY_SOFTWARE_BUFFER_MAX_BYTES {
            return None;
        }
        if width == 0 || height == 0 {
            return Some(Vec::new());
        }
        let mut image = Vec::new();
        image.try_reserve_exact(byte_len).ok()?;
        image.resize(byte_len, 0);
        let Some(buffer) = self.buffers.get(&drawable) else {
            return Some(image);
        };
        let source_width = usize::try_from(buffer.size.width).ok()?;
        let source_height = usize::try_from(buffer.size.height).ok()?;
        let source_stride = usize::try_from(buffer.stride).ok()?;
        let destination_stride = width.checked_mul(4)?;
        for row in 0..height {
            let source_y = region
                .y
                .checked_add(i32::try_from(row).ok()?)
                .and_then(|y| usize::try_from(y).ok());
            let Some(source_y) = source_y.filter(|y| *y < source_height) else {
                continue;
            };
            for column in 0..width {
                let source_x = region
                    .x
                    .checked_add(i32::try_from(column).ok()?)
                    .and_then(|x| usize::try_from(x).ok());
                let Some(source_x) = source_x.filter(|x| *x < source_width) else {
                    continue;
                };
                let source_offset = source_y
                    .checked_mul(source_stride)?
                    .checked_add(source_x.checked_mul(4)?)?;
                let destination_offset = row
                    .checked_mul(destination_stride)?
                    .checked_add(column.checked_mul(4)?)?;
                image
                    .get_mut(destination_offset..destination_offset.checked_add(4)?)?
                    .copy_from_slice(
                        buffer
                            .bytes
                            .get(source_offset..source_offset.checked_add(4)?)?,
                    );
            }
        }
        Some(image)
    }

    /// Draw disjoint segments and report the rectangle they dirtied: each
    /// segment its own polyline, as `miPolySegment` draws it, with caps at
    /// both ends and, at zero width, its own end pixel.
    pub fn draw_segments(
        &mut self,
        drawable: XResourceId,
        size: Size,
        segments: &[(XPoint, XPoint)],
        gc: &XGraphicsContextValues,
    ) -> Option<(XAuthorityCpuDrawResult, Rect)> {
        let spans = geometry::wide_line::segments(segments, gc);
        self.paint_stroke(drawable, size, &spans, gc)
    }

    /// Stroke arcs, as `miPolyArc` draws them at any width and line style.
    pub fn draw_arcs(
        &mut self,
        drawable: XResourceId,
        size: Size,
        arcs: &[geometry::arc::XArc],
        gc: &XGraphicsContextValues,
    ) -> Option<(XAuthorityCpuDrawResult, Rect)> {
        let spans = geometry::wide_arc::poly_arc(arcs, gc);
        self.paint_stroke(drawable, size, &spans, gc)
    }

    /// Draw one connected polyline, as `miPolylines` draws it at any width:
    /// the GC's joins between its segments and caps at its ends, or at zero
    /// width `mi`'s thin line.
    pub fn draw_lines(
        &mut self,
        drawable: XResourceId,
        size: Size,
        points: &[XPoint],
        gc: &XGraphicsContextValues,
    ) -> Option<XAuthorityCpuDrawResult> {
        let spans = geometry::wide_line::polylines(points, gc);
        self.paint_stroke(drawable, size, &spans, gc)
            .map(|(update, _)| update)
    }

    /// Outline rectangles, as `miPolyRectangle` does: four bands for a solid
    /// mitred wide outline, a closed polyline otherwise.
    pub fn draw_rectangles(
        &mut self,
        drawable: XResourceId,
        size: Size,
        rectangles: &[Rect],
        gc: &XGraphicsContextValues,
    ) -> Option<(XAuthorityCpuDrawResult, Rect)> {
        let spans = geometry::wide_line::rectangles(rectangles, gc);
        self.paint_stroke(drawable, size, &spans, gc)
    }

    /// Paint a stroke's spans and publish the rectangle they cover. Nothing
    /// is drawn, and nothing published, when the stroke has no pixels.
    fn paint_stroke(
        &mut self,
        drawable: XResourceId,
        size: Size,
        spans: &geometry::wide_line::XInkedSpans,
        gc: &XGraphicsContextValues,
    ) -> Option<(XAuthorityCpuDrawResult, Rect)> {
        let damage = geometry::wide_line::bounds(spans)?;
        let pattern_pixels = self.pattern_pixels(gc);
        let mask_pixels = self.clip_mask_pixels(gc);
        let handle = self.allocate_handle();
        let (buffer, replaced) = self.ensure(drawable, size, handle)?;
        let before = mask_pixels.as_ref().map(|_| Arc::clone(&buffer.bytes));
        paint_spans(buffer, spans, gc, pattern_pixels.as_ref());
        let published_damage = Some(damage);
        withhold(
            buffer,
            gc,
            mask_pixels.as_ref(),
            before.as_deref(),
            published_damage,
        );
        let result = finish_immutable_update(buffer, handle, replaced, published_damage);
        self.note_export_damage(drawable, replaced, published_damage);
        result.map(|update| (update, damage))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn copy_area(
        &mut self,
        source: XResourceId,
        destination: XResourceId,
        destination_size: Size,
        source_rect: Rect,
        dst_x: i16,
        dst_y: i16,
        gc: &XGraphicsContextValues,
    ) -> Option<(XAuthorityCpuDrawResult, Rect)> {
        let source = self.buffers.get(&source)?.clone();
        let mask_pixels = self.clip_mask_pixels(gc);
        let handle = self.allocate_handle();
        let (buffer, replaced) = self.ensure(destination, destination_size, handle)?;
        let before = mask_pixels.as_ref().map(|_| Arc::clone(&buffer.bytes));
        let source_width = source.size.width;
        let source_height = source.size.height;
        let destination_width = destination_size.width;
        let destination_height = destination_size.height;
        let requested_width = source_rect.width.max(0);
        let requested_height = source_rect.height.max(0);
        let offset_left = 0
            .max(source_rect.x.saturating_neg())
            .max(i32::from(dst_x).saturating_neg());
        let offset_top = 0
            .max(source_rect.y.saturating_neg())
            .max(i32::from(dst_y).saturating_neg());
        let offset_right = requested_width
            .min(source_width.saturating_sub(source_rect.x))
            .min(destination_width.saturating_sub(i32::from(dst_x)));
        let offset_bottom = requested_height
            .min(source_height.saturating_sub(source_rect.y))
            .min(destination_height.saturating_sub(i32::from(dst_y)));
        if offset_right <= offset_left || offset_bottom <= offset_top {
            return None;
        }
        let source_stride = usize::try_from(source.stride).ok()?;
        for y_offset in offset_top..offset_bottom {
            let source_y = usize::try_from(source_rect.y.saturating_add(y_offset)).ok()?;
            for x_offset in offset_left..offset_right {
                let source_x = usize::try_from(source_rect.x.saturating_add(x_offset)).ok()?;
                let offset = source_y
                    .saturating_mul(source_stride)
                    .saturating_add(source_x.saturating_mul(4));
                let pixel = u32::from_le_bytes(
                    source
                        .bytes
                        .get(offset..offset.saturating_add(4))?
                        .try_into()
                        .ok()?,
                );
                let target_x = i32::from(dst_x).saturating_add(x_offset);
                let target_y = i32::from(dst_y).saturating_add(y_offset);
                set_pixel(buffer, target_x, target_y, pixel, gc);
            }
        }
        let damage = Rect {
            x: i32::from(dst_x).saturating_add(offset_left),
            y: i32::from(dst_y).saturating_add(offset_top),
            width: offset_right.saturating_sub(offset_left),
            height: offset_bottom.saturating_sub(offset_top),
        };
        let published_damage = Some(damage);
        withhold(
            buffer,
            gc,
            mask_pixels.as_ref(),
            before.as_deref(),
            published_damage,
        );
        let result = finish_immutable_update(buffer, handle, replaced, published_damage);
        self.note_export_damage(destination, replaced, published_damage);
        result.map(|update| (update, damage))
    }

    fn ensure(
        &mut self,
        drawable: XResourceId,
        size: Size,
        handle: u64,
    ) -> Option<(&mut AuthorityCpuBufferSnapshot, bool)> {
        let width = usize::try_from(size.width).ok()?;
        let height = usize::try_from(size.height).ok()?;
        if width == 0 || height == 0 {
            return None;
        }
        let stride = width.checked_mul(4)?;
        let byte_len = stride.checked_mul(height)?;
        if byte_len > X_AUTHORITY_SOFTWARE_BUFFER_MAX_BYTES {
            return None;
        }

        let replace = self
            .buffers
            .get(&drawable)
            .is_none_or(|buffer| buffer.size != size);
        if replace {
            let previous = self.buffers.get(&drawable);
            let generation = previous.map_or(0, |buffer| buffer.generation);
            self.buffers.insert(
                drawable,
                AuthorityCpuBufferSnapshot {
                    handle,
                    drawable: drawable.local,
                    size,
                    stride: u32::try_from(stride).ok()?,
                    format: X_AUTHORITY_CPU_BUFFER_FORMAT_XRGB8888,
                    generation,
                    bytes: Arc::new(vec![0; byte_len]),
                },
            );
        }
        self.buffers
            .get_mut(&drawable)
            .map(|buffer| (buffer, replace))
    }

    fn allocate_handle(&mut self) -> u64 {
        let handle = self.next_handle.max(1);
        self.next_handle = handle.saturating_add(1).max(1);
        handle
    }
}

/// Rebrand a drawable's snapshot after a core drawing operation.
///
/// The damage is still validated exactly as before. `patch_is_representable`
/// makes every refusal `packed_patch` makes about a rectangle -- an empty or
/// fully clipped rect, an unrepresentable offset, a snapshot too short for the
/// rows it claims -- and returning `None` here is what turns those into
/// `InvalidResource`. What is gone is the copy: the patch was built and dropped
/// without being read, and the snapshot was cloned whole for a caller that
/// wanted its handle.
///
/// The pixels reach Engine through `present_window_damage`, which composes this
/// drawable into its toplevel's presentation buffer and publishes that.
/// Merge a damage list down to at most `limit` rectangles.
///
/// Deterministic, because the wire tests replay a recorded sequence and compare
/// what came out: rectangles are ordered by row then column, split into `limit`
/// contiguous groups, and each group becomes its bounding box. Sorting by
/// position first is what makes the groups spatially close, so the boxes stay
/// near the damage rather than spanning it.
///
/// Over-approximating is safe and under-approximating is not. The patches are
/// read from the presentation buffer *after* the client's pixels were composed
/// into it, so a larger rectangle carries more already-correct pixels; a
/// smaller one would leave a region stale in a frame that is otherwise
/// presentable and self-consistent. `StableBackingLease`'s `RegistryMatchesStore`
/// is that property, and its second negative control is this function shrinking
/// a cover below the damage it owes.
fn coalesce_damage(mut rects: Vec<Rect>, limit: usize) -> Vec<Rect> {
    if rects.len() <= limit || limit == 0 {
        return rects;
    }
    rects.sort_by_key(|rect| (rect.y, rect.x, rect.width, rect.height));
    let mut coalesced = Vec::with_capacity(limit);
    let total = rects.len();
    for group in 0..limit {
        // Contiguous groups over the sorted list, sized so every rectangle
        // lands in exactly one and no group is empty.
        let start = group.saturating_mul(total) / limit;
        let end = group.saturating_add(1).saturating_mul(total) / limit;
        if start >= end {
            continue;
        }
        let mut bounds = rects[start];
        for rect in &rects[start.saturating_add(1)..end] {
            bounds = union_rect(bounds, *rect);
        }
        coalesced.push(bounds);
    }
    coalesced
}

fn union_rect(left: Rect, right: Rect) -> Rect {
    let x = left.x.min(right.x);
    let y = left.y.min(right.y);
    let right_edge = left
        .x
        .saturating_add(left.width)
        .max(right.x.saturating_add(right.width));
    let bottom_edge = left
        .y
        .saturating_add(left.height)
        .max(right.y.saturating_add(right.height));
    Rect {
        x,
        y,
        width: right_edge.saturating_sub(x),
        height: bottom_edge.saturating_sub(y),
    }
}

/// Paint a stroke's spans in order through the same per-pixel rules as
/// every fill: fill style, clip list, raster function, plane mask. Each batch
/// is painted as `mi` paints it, with the batch's pixel standing in for the
/// foreground -- which is how a double dash's off dashes take the
/// background, tiled or stippled as the GC says.
fn paint_spans(
    buffer: &mut AuthorityCpuBufferSnapshot,
    spans: &geometry::wide_line::XInkedSpans,
    gc: &XGraphicsContextValues,
    pattern_pixels: Option<&AuthorityCpuBufferSnapshot>,
) {
    let no_mask = XClipMask {
        pixels: None,
        origin: (0, 0),
    };
    for (pixel, spans) in spans {
        let ink = XGraphicsContextValues {
            foreground: *pixel,
            ..gc.clone()
        };
        let pattern = fill_pattern::fill_pattern(&ink, pattern_pixels);
        for span in spans {
            fill_rect_masked(
                buffer,
                Rect {
                    x: span.x,
                    y: span.y,
                    width: span.width,
                    height: 1,
                },
                pattern,
                no_mask,
                gc,
            );
        }
    }
}

/// Undo what a request wrote outside its graphics context's clip pixmap.
///
/// `before` is the destination's bytes as the request found them, held only
/// when there is a mask; `damage` bounds everything the request wrote.
fn withhold(
    buffer: &mut AuthorityCpuBufferSnapshot,
    gc: &XGraphicsContextValues,
    mask_pixels: Option<&AuthorityCpuBufferSnapshot>,
    before: Option<&Vec<u8>>,
    damage: Option<Rect>,
) {
    let (Some(before), Some(damage)) = (before, damage) else {
        return;
    };
    XClipMask {
        pixels: mask_pixels,
        origin: (i32::from(gc.clip_x_origin), i32::from(gc.clip_y_origin)),
    }
    .restore_withheld(buffer, before, damage);
}

fn finish_immutable_update(
    buffer: &mut AuthorityCpuBufferSnapshot,
    handle: u64,
    replaced: bool,
    damage: Option<Rect>,
) -> Option<XAuthorityCpuDrawResult> {
    if !replaced {
        patch_is_representable(buffer, damage?)?;
    }
    buffer.generation = buffer.generation.checked_add(1)?;
    buffer.handle = handle;
    Some(XAuthorityCpuDrawResult {
        handle,
        size: buffer.size,
        generation: buffer.generation,
    })
}

fn union_rects(rectangles: &[Rect]) -> Option<Rect> {
    let first = *rectangles.first()?;
    let mut left = first.x;
    let mut top = first.y;
    let mut right = first.x.saturating_add(first.width);
    let mut bottom = first.y.saturating_add(first.height);
    for rect in &rectangles[1..] {
        left = left.min(rect.x);
        top = top.min(rect.y);
        right = right.max(rect.x.saturating_add(rect.width));
        bottom = bottom.max(rect.y.saturating_add(rect.height));
    }
    Some(Rect {
        x: left,
        y: top,
        width: right.saturating_sub(left),
        height: bottom.saturating_sub(top),
    })
}

pub(crate) struct XTextDraw<'a> {
    pub x: i32,
    pub baseline: i32,
    /// Characters as CHAR2B values, whichever request width carried them.
    pub text: &'a [u16],
    pub image: bool,
    pub font: XFontHandle,
}

/// A glyph's set pixels as runs, one per row stretch, placed at `(left, top)`.
fn glyph_spans(
    glyph: &crate::font::XGlyph,
    left: i32,
    top: i32,
    out: &mut Vec<geometry::wide_line::XSpan>,
) {
    for row in 0..glyph.height {
        let mut column = 0;
        while column < glyph.width {
            if !glyph.pixel(column, row) {
                column += 1;
                continue;
            }
            let start = column;
            while column < glyph.width && glyph.pixel(column, row) {
                column += 1;
            }
            out.push(geometry::wide_line::XSpan {
                x: left.saturating_add(i32::from(start)),
                y: top.saturating_add(i32::from(row)),
                width: i32::from(column - start),
            });
        }
    }
}
