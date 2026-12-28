// What a window is painted with, and when. Split from drawing.rs for size;
// the impl block is the same runtime, included at the same scope.

impl XAuthorityRuntime {
    /// Sets what a window is painted with when it becomes viewable.
    pub fn set_window_background(
        &mut self,
        namespace: NamespaceId,
        window: crate::XResourceId,
        background: crate::XWindowBackground,
    ) -> Result<(), XAuthorityRuntimeError> {
        self.validate_window_access(namespace, window)?;
        match background {
            crate::XWindowBackground::Pixmap(pixmap) => {
                let size = self.pixmap_size(namespace, pixmap)?;
                self.software_buffers.capture_window_tile(window, pixmap, size);
            }
            _ => self.software_buffers.forget_window_tile(window),
        }
        self.window_backgrounds.insert(window, background);
        Ok(())
    }

    /// The background actually used for a window, following ParentRelative up
    /// the tree, with the window it was taken from and that window's origin
    /// in this one's coordinates, which is where a tile is aligned. A chain
    /// that never resolves is undefined, which is what an unrooted
    /// ParentRelative means.
    fn resolved_background(
        &self,
        window: crate::XResourceId,
    ) -> (crate::XWindowBackground, crate::XResourceId, (i32, i32)) {
        let mut candidate = window;
        let mut origin = (0, 0);
        for _ in 0..64 {
            match self.window_backgrounds.get(&candidate) {
                None => return (crate::XWindowBackground::Undefined, candidate, origin),
                Some(crate::XWindowBackground::ParentRelative) => {
                    let Some(record) = self.windows.get(candidate) else {
                        return (crate::XWindowBackground::Undefined, candidate, origin);
                    };
                    if record.parent == candidate {
                        return (crate::XWindowBackground::Undefined, candidate, origin);
                    }
                    // A window's inside begins past its border, so the
                    // parent's origin is its position and border width back.
                    let border = i32::from(self.window_border_width(candidate));
                    origin = (
                        origin.0 - record.geometry.x - border,
                        origin.1 - record.geometry.y - border,
                    );
                    candidate = record.parent;
                }
                Some(background) => return (*background, candidate, origin),
            }
        }
        (crate::XWindowBackground::Undefined, candidate, origin)
    }

    /// The window and every descendant of it that is viewable, parents first.
    pub(crate) fn viewable_subtree(&self, window: crate::XResourceId) -> Vec<crate::XResourceId> {
        let mut found = vec![window];
        let mut index = 0;
        // Bounded by the store, and each window is visited once because a
        // child is only ever reached from its own parent.
        while index < found.len() && index < 4096 {
            let parent = found[index];
            index += 1;
            for child in self.windows.direct_children_any_namespace(parent) {
                if self
                    .windows
                    .get(child)
                    .is_some_and(|record| record.map_state == crate::XMapState::Viewable)
                {
                    found.push(child);
                }
            }
        }
        found
    }

    // Mapping a parent can make a whole subtree viewable at once.
    fn paint_mapped_subtree(
        &mut self,
        namespace: NamespaceId,
        window: crate::XResourceId,
    ) -> Option<crate::XWindowBackground> {
        if self.window_map_state(namespace, window) != Ok(crate::XMapState::Viewable) {
            return None;
        }
        let background = self.paint_window_background(window);
        for child in self.viewable_subtree(window).into_iter().skip(1) {
            self.paint_window_background(child);
        }
        background
    }

    /// MapWindow and MapSubwindows each affect at most one existing
    /// presentation. A top-level map still waits for the client's first draw.
    pub(crate) fn publish_mapped_children(
        &mut self,
        namespace: NamespaceId,
        response: &mut XAuthorityResponsePacket,
    ) {
        let Some(first) = response.surfaces.first() else {
            return;
        };
        let window = crate::XResourceId {
            local: first.local_id,
        };
        let Ok((top, _, _)) = self.windows.presentation_root_and_offset(window) else {
            return;
        };
        if window == top
            || self.pending_map_paint.contains_key(&top)
            || self.pending_engine_resizes.contains_key(&top)
            || self.current_cpu_publication(top).is_none()
        {
            return;
        }
        let record = self.windows.get(top).unwrap();
        let generation = record.generation;
        let size = Size {
            width: record.geometry.width,
            height: record.geometry.height,
        };
        if record.namespace != namespace
            || record.map_state != crate::XMapState::Viewable
            || self
                .software_buffers
                .presentation_snapshot(top)
                .map(|s| s.size)
                != Some(size)
        {
            return;
        }
        let mut mapped = BTreeSet::new();
        for surface in &response.surfaces {
            let id = crate::XResourceId {
                local: surface.local_id,
            };
            if self.window_map_state(namespace, id) == Ok(crate::XMapState::Viewable) {
                mapped.extend(self.viewable_subtree(id));
            }
        }
        // Preserve even the pixels of a higher sibling whose drawable is older
        // than the displayed frame. Background None contributes no new paint.
        let whole = Rect {
            x: 0,
            y: 0,
            width: size.width,
            height: size.height,
        };
        let mut covered = Vec::new();
        let mut layers = Vec::new();
        let mut work = sophia_protocol::region_algebra::RegionWork::default();
        for painted in self
            .painted_subtree(namespace, top, whole)
            .into_iter()
            .rev()
        {
            let layer = painted.layer;
            if self.window_is_input_only(layer.window) {
                continue;
            }
            if mapped.contains(&layer.window)
                && self.software_buffers.has_cpu_backing(layer.window)
                && matches!(
                    self.resolved_background(layer.window).0,
                    crate::XWindowBackground::Pixel(_) | crate::XWindowBackground::Pixmap(_)
                )
            {
                // The windows below get their background with their next draw.
                let Ok(clips) = work.subtract(&[layer.clip], &covered) else {
                    break;
                };
                for clip in clips {
                    layers.push(crate::XPresentLayer { clip, ..layer });
                }
            }
            covered.push(layer.clip);
        }
        let Some(damage) = bounding_rect(&layers.iter().map(|l| l.clip).collect::<Vec<_>>()) else {
            return;
        };
        let (shaped, shape) = self.effective_shape(top, crate::X_SHAPE_KIND_BOUNDING);
        let Some(patch) = self.software_buffers.overlay_mapped_children(
            top,
            &layers,
            shaped.then_some(shape.as_slice()),
        ) else {
            return;
        };
        self.raster_store
            .invalidate_unjournaled_presentation(top, size);
        let update = XDrawingUpdate::core_draw(
            response.transaction,
            namespace,
            top,
            patch.handle(),
            Region::single(damage),
            generation,
            250,
        );
        let published = self.publish_drawing(update, vec![patch]);
        response.outcome = published.outcome;
        response.transactions.extend(published.transactions);
    }

    /// Paints a window with its background, as becoming viewable requires.
    ///
    /// "When the window or one of its inferiors becomes viewable and no
    /// earlier contents for it are remembered, then the window is tiled with
    /// its background." We keep no earlier contents, so this applies every
    /// time. Silent when the window has no size or no backing yet: a window
    /// nobody can see owes nobody a repaint.
    fn paint_window_background(
        &mut self,
        window: crate::XResourceId,
    ) -> Option<crate::XWindowBackground> {
        if self.window_is_input_only(window) {
            return None;
        }
        let record = self.windows.get(window)?;
        let size = Size {
            width: record.geometry.width,
            height: record.geometry.height,
        };
        let (background, owner, origin) = self.resolved_background(window);
        let (pixel, tile) = match background {
            // Undefined is not black: the window is not painted, and whatever
            // was on the screen underneath it shows through.
            crate::XWindowBackground::Undefined | crate::XWindowBackground::ParentRelative => {
                self.retain_pixels_beneath_window(window);
                return None;
            }
            crate::XWindowBackground::Pixel(pixel) => (pixel, None),
            crate::XWindowBackground::Pixmap(_) => (0, Some((owner, origin))),
        };
        self.software_buffers
            .paint_window_background(window, size, pixel, tile)?;
        Some(background)
    }

    /// Background None preserves the screen at mapping time. Seed a
    /// subwindow from its parent's composed pixels, including siblings, so
    /// GetImage and a later partial draw see the same retained contents.
    /// This is a copy, not ongoing transparency or ParentRelative tiling.
    fn retain_pixels_beneath_window(&mut self, window: crate::XResourceId) {
        // We do not promise backing store for obscured/unmapped contents.
        // Drawing while unmapped must not replace the visible screen when
        // this window subsequently becomes viewable with background None.
        if self.window_is_input_only(window) {
            return;
        }
        let Some(record) = self.windows.get(window) else {
            return;
        };
        let (namespace, parent, region) =
            (record.namespace, record.parent, record.interior_geometry());
        // The shared root is not a source of another namespace's pixels.
        let Some(parent_record) = self.windows.get(parent) else {
            return;
        };
        if parent == window || parent_record.namespace != namespace {
            return;
        }
        let Some(mut image) = self
            .software_buffers
            .image_region(self.draw_key(namespace, parent), region)
        else {
            return;
        };
        // Mapping has already changed viewability, but the new subtree must
        // not contribute its old descendant backing to its own underlay.
        self.composite_inferiors(namespace, parent, region, &mut image, Some(window));
        self.software_buffers.put_image_backing(
            window,
            Size {
                width: region.width,
                height: region.height,
            },
            Rect {
                x: 0,
                y: 0,
                width: region.width,
                height: region.height,
            },
            &image,
        );
    }

    /// ClearArea: the area restored to the background the window has now --
    /// its pixel, or its tile from the origin it is aligned with -- and left
    /// alone where the background is None, as the protocol says.
    pub fn apply_clear_background(
        &mut self,
        transaction: TransactionId,
        namespace: NamespaceId,
        window: crate::XResourceId,
        area: Rect,
    ) -> XAuthorityResponsePacket {
        if let Err(error) = self.validate_window_access(namespace, window) {
            return XAuthorityResponsePacket::rejected(transaction, error);
        }
        let (background, owner, origin) = self.resolved_background(window);
        match background {
            crate::XWindowBackground::Pixel(pixel) => {
                self.apply_clear_with_pixel(transaction, namespace, window, Region::single(area), pixel)
            }
            crate::XWindowBackground::Pixmap(_) => {
                let Some(record) = self.windows.get(window) else {
                    return XAuthorityResponsePacket::rejected(
                        transaction,
                        XAuthorityRuntimeError::UnknownResource,
                    );
                };
                let size = Size {
                    width: record.geometry.width,
                    height: record.geometry.height,
                };
                let generation = record.generation;
                let Some(buffer) =
                    self.software_buffers
                        .clear_tiled(window, size, area, (owner, origin))
                else {
                    return XAuthorityResponsePacket::accepted(transaction);
                };
                let handle = buffer.handle();
                // The journal holds no pattern pixels.
                self.pending_raster_command = Some(XAuthorityRasterCommand::Unsupported(
                    XRasterUnsupportedKind::FillPattern,
                ));
                self.finish_drawing_update(XDrawingUpdate::core_draw(
                    transaction,
                    namespace,
                    window,
                    handle,
                    Region::single(area),
                    generation,
                    250,
                ))
            }
            crate::XWindowBackground::Undefined | crate::XWindowBackground::ParentRelative => {
                XAuthorityResponsePacket::accepted(transaction)
            }
        }
    }
}
