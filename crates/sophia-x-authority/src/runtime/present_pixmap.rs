impl XAuthorityRuntime {
    fn execute_standard_pixmap_request(
        &mut self,
        request: XPreparedPresent,
        copied: &mut Option<Box<XPresentCopied>>,
    ) -> XAuthorityResponsePacket {
        let damage_statistics = XPresentDamageStatistics::from_request(&request);
        let XPreparedPresent {
            transaction,
            namespace,
            window,
            pixmap,
            x_offset,
            y_offset,
            has_valid_region,
            has_update_region: _,
            source_damage,
            pixmap_size,
        } = request;
        let record = match self.windows.get(window) {
            Some(record) if record.namespace == namespace => record.clone(),
            _ => {
                return XAuthorityResponsePacket::rejected(
                    transaction,
                    XAuthorityRuntimeError::UnknownResource,
                );
            }
        };
        let damage = translated_present_damage(&source_damage, x_offset, y_offset);
        // Both storage paths publish the same compositor-facing owner. A child
        // is an X drawing target, not an independently managed desktop surface.
        let (target_window, _, child_x, child_y) =
            match self.window_presentation_root_and_offset(namespace, window) {
                Ok(presentation) => presentation,
                Err(error) => return XAuthorityResponsePacket::rejected(transaction, error),
            };
        let Some(presentation_record) = self.windows.get(target_window) else {
            return XAuthorityResponsePacket::rejected(
                transaction,
                XAuthorityRuntimeError::UnknownResource,
            );
        };
        let target_generation = presentation_record.generation;
        let drawing_extent = Size {
            width: record.geometry.width,
            height: record.geometry.height,
        };
        let basis = match self.present_copy_basis(namespace, window, pixmap, (x_offset, y_offset)) {
            Ok(basis) => basis,
            Err(error) => return XAuthorityResponsePacket::rejected(transaction, error),
        };
        // Nothing to publish: whatever the window shows, this does not change it.
        // An empty update region is not hidden, and its frame completes as shown.
        if !source_damage.is_empty()
            && window != target_window
            && Self::present_is_hidden(&basis, pixmap_size, &source_damage)
        {
            return XAuthorityResponsePacket::accepted(transaction);
        }
        let mut cpu_raster_damage = None;
        let (buffer, damage, presentation_extent, raster_extent) = if let Some(descriptor) = self
            .dri3_pixmaps
            .get(&pixmap)
            .or_else(|| {
                self.retained_pixmap_backings
                    .get(&pixmap)
                    .and_then(|record| record._dri3.as_ref())
            })
            .map(|record| record.descriptor)
        {
            (
                sophia_protocol::BufferSource::DmaBuf {
                    handle: descriptor.handle.raw(),
                },
                Region {
                    rects: damage
                        .rects
                        .into_iter()
                        .map(|rect| Rect {
                            x: rect.x.saturating_add(child_x),
                            y: rect.y.saturating_add(child_y),
                            ..rect
                        })
                        .collect(),
                },
                drawing_extent,
                pixmap_size,
            )
        } else {
            let shape = &basis.shape;
            let consecutive_cpu_present = self.current_cpu_publication(target_window)
                .is_some_and(|frame| frame.from_present);
            let update = match copied.take() {
                Some(copied) => {
 let XPresentCopied { images, mut update, areas, .. } = *copied;
                    let spent = self.software_buffers.swap_present_images(
                        pixmap, target_window, images, &mut update, &areas, &basis.visible.covers,
                    );
                    self.present_copy_spent.get_or_insert_default().extend(spent);
                    Some(update)
                }
                None => {
                    let binding = self.present_shm_binding(pixmap).cloned();
                    copy_present_pixels(
                        &mut self.software_buffers, pixmap, binding.as_ref(), &source_damage, &basis, || true,
                    )
                }
            };
            let Some(update) = update else {
                return XAuthorityResponsePacket::rejected(
                    transaction,
                    XAuthorityRuntimeError::InvalidResource,
                );
            };
            let handle = update.handle();
            let extent = update.size();
            // Use the rectangles actually copied into the retained raster,
            // after clipping/coalescing. Replacement, format and shape changes
            // keep full damage. The common gate below also excludes offsets,
            // children and valid-region requests.
            if consecutive_cpu_present && shape.is_none() && pixmap_size == drawing_extent {
                cpu_raster_damage = match &update {
                    AuthorityCpuBufferUpdate::PatchBatch(batch) => Some(Region {
                        rects: batch.patches.iter().map(|patch| patch.rect).collect(),
                    }),
                    AuthorityCpuBufferUpdate::Patch(patch) => Some(Region::single(patch.rect)),
                    AuthorityCpuBufferUpdate::Replace(_) => None,
                };
            }
            if std::env::var("SOPHIA_X11_PIXEL_TRACE").as_deref() == Ok("1")
                && let Some(snapshot) = self.software_buffers.presentation_snapshot(target_window)
            {
                crate::image::trace_image_pixels(
                    "present",
                    transaction,
                    target_window,
                    Rect {
                        x: 0,
                        y: 0,
                        width: snapshot.size.width,
                        height: snapshot.size.height,
                    },
                    &snapshot.bytes,
                );
            }
            self.last_cpu_buffer_updates.push(update);
            (
                sophia_protocol::BufferSource::CpuBuffer { handle },
                Region {
                    rects: damage
                        .rects
                        .into_iter()
                        .map(|rect| Rect {
                            x: rect.x.saturating_add(child_x),
                            y: rect.y.saturating_add(child_y),
                            ..rect
                        })
                        .collect(),
                },
                extent,
                extent,
            )
        };
        // Two extents, and they are not the same question. The drawing window
        // is what this present was asked to fill; the pixmap is what the client
        // actually handed over. A client that has not answered its last
        // configure presents the buffer it already has, and declaring the
        // window's size for it put a raster nobody had measured into committed
        // content -- which the compositor later compared against the buffer and
        // ended the session over.
        self.raster_store
            .invalidate_unjournaled_presentation(target_window, presentation_extent);
        let mut update = XDrawingUpdate::present_buffer(
            transaction,
            namespace,
            target_window,
            buffer,
            presentation_extent,
            raster_extent,
            damage,
            target_generation,
            250,
        );
        if target_window == window
            && x_offset == 0
            && y_offset == 0
            && child_x == 0
            && child_y == 0
            && !has_valid_region
        {
            update.raster_damage = match buffer {
                sophia_protocol::BufferSource::DmaBuf { .. } => Some(Region {
                    rects: source_damage,
                }),
                sophia_protocol::BufferSource::CpuBuffer { .. } => cpu_raster_damage,
                _ => None,
            };
        }
        let response = self.finish_drawing_update(update);
        if response.outcome == crate::XAuthorityResponseOutcome::Accepted {
            self.present_timing_statistics.damage.add(damage_statistics);
        }
        response
    }
}
