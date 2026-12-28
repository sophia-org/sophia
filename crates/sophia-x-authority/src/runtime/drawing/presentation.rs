// Carrying a finished draw to the screen: composing it into the toplevel's
// presentation with what is stacked over it, journaling it for density
// replay, and answering density demand from that journal. Included by
// runtime.rs beside the other drawing paths, so it shares their imports.

#[derive(Clone, Copy, Debug)]
struct CpuPublication {
    window_generation: u64,
    handle: u64,
    buffer_generation: u64,
    from_present: bool,
}

/// What an Engine resize did to the frame last presented, until the client
/// presents another (t369).
#[derive(Clone, Copy, Debug)]
struct PendingEngineResize {
    /// The part of the window that frame still covers.
    kept: Rect,
    /// How far bit-gravity moved its pixels.
    offset: (i32, i32),
    /// ForgetGravity discarded the window's own pixels, not its children's.
    forgotten: bool,
}

impl XAuthorityRuntime {
    fn current_cpu_publication(&self, window: crate::XResourceId) -> Option<CpuPublication> {
        let frame = *self.cpu_publications.get(&window)?;
        let snapshot = self.software_buffers.presentation_snapshot(window)?;
        (frame.window_generation == self.windows.get(window)?.generation
            && frame.handle == snapshot.handle
            && frame.buffer_generation == snapshot.generation)
            .then_some(frame)
    }

    /// A border change moves existing pixels without changing their drawable
    /// coordinates. Recompose the whole top-level so the old position is erased.
    pub(crate) fn republish_border_geometry(
        &mut self,
        transaction: TransactionId,
        namespace: NamespaceId,
        window: crate::XResourceId,
    ) -> Option<XAuthorityResponsePacket> {
        let surface = self.windows.get(window)?.authority_surface();
        let (top, _, _) = self.windows.presentation_root_and_offset(window).ok()?;
        let mut response = self.publish_whole_window(transaction, namespace, top)?;
        response.surfaces.push(surface);
        Some(response)
    }

    pub(crate) fn publish_whole_window(
        &mut self,
        transaction: TransactionId,
        namespace: NamespaceId,
        top: crate::XResourceId,
    ) -> Option<XAuthorityResponsePacket> {
        let record = self.windows.get(top)?;
        let generation = record.generation;
        let whole = Rect { x: 0, y: 0, width: record.geometry.width, height: record.geometry.height };
        let handle = self
            .software_buffers
            .buffer_handle(top)
            .filter(|_| !self.client_buffer_frames.contains(&top));
        let Some(handle) = handle else {
            return Some(XAuthorityResponsePacket::accepted(transaction));
        };
        self.pending_raster_command = Some(XAuthorityRasterCommand::Unsupported(
            XRasterUnsupportedKind::RenderOperation,
        ));
        Some(self.finish_drawing_update(XDrawingUpdate::core_draw(
            transaction, namespace, top, handle, Region::single(whole), generation, 250,
        )))
    }

    /// What covers `source` inside the toplevel `presentation`.
    ///
    /// Every mapped window painted after the source is either its inferior
    /// or stacked over it, so those are the layers -- except the source's
    /// own inferiors while a draw goes through them, since the source's
    /// buffer then already holds them. A source the walk never reaches is
    /// unmapped or clipped away and contributes no pixels to the presentation.
    fn present_stacking(
        &self,
        presentation: crate::XResourceId,
        source: crate::XResourceId,
    ) -> crate::XPresentStacking {
        let Some(root) = self.windows.get(presentation) else {
            return crate::XPresentStacking::default();
        };
        let whole = Rect {
            x: 0,
            y: 0,
            width: root.geometry.width,
            height: root.geometry.height,
        };
        let mut painted = self.painted_subtree(root.namespace, presentation, whole);
        // IncludeInferiors has already folded these layers into the drawing window.
        if let Some(through) = self.drawing_through
            && let Some(index) = painted.iter().position(|window| window.layer.window == through)
        {
            let depth = painted[index].depth;
            let start = index + 1;
            let count = painted[start..].iter().take_while(|window| window.depth > depth).count();
            painted.drain(start..start + count);
        }
        if source == presentation {
            let above = if self.drawing_through == Some(source) {
                Vec::new()
            } else {
                painted.into_iter().map(|window| window.layer).collect()
            };
            return crate::XPresentStacking {
                above,
                ..Default::default()
            };
        }
        let Some(index) = painted.iter().position(|window| window.layer.window == source) else {
            return crate::XPresentStacking {
                source_clip: Some(Rect::default()),
                ..Default::default()
            };
        };
        crate::XPresentStacking {
            source_clip: Some(painted[index].layer.clip),
            above: painted[index + 1..].iter().map(|window| window.layer).collect(),
            ..Default::default()
        }
    }

    /// What a Present to `window` may change in its toplevel, in the toplevel's
    /// coordinates. The windows over it and its own mapped children stay, as in
    /// X.Org: `present_copy_region` (Xext/present/present.c) copies with a fresh
    /// graphics context, whose ClipByChildren selects the window's clip list
    /// (mi/migc.c).
    fn present_visibility(
        &self,
        top: crate::XResourceId,
        window: crate::XResourceId,
    ) -> crate::XPresentStacking {
        let stacking = self.present_stacking(top, window);
        let covers = stacking
            .above
            .iter()
            .filter(|layer| !self.window_is_input_only(layer.window))
            .flat_map(|layer| {
                // Through a hole in a shaped window the one below is seen.
                let shape = match self.effective_shape(layer.window, crate::X_SHAPE_KIND_BOUNDING) {
                    (true, rects) => rects
                        .into_iter()
                        .map(|rect| crate::software::translate_rect(rect, layer.x, layer.y))
                        .collect(),
                    (false, _) => vec![layer.clip],
                };
                shape
                    .into_iter()
                    .filter_map(|rect| crate::software::intersect_rects(rect, layer.clip))
            })
            .collect();
        crate::XPresentStacking {
            covers,
            above: Vec::new(),
            ..stacking
        }
    }

    /// What the first draw after an Engine resize presents besides itself, in
    /// the toplevel's coordinates: the area the last frame does not cover.
    /// The rest stays as that frame had it, since a window's own buffer can
    /// be older than a Present. An area that takes too much work to tell is
    /// all of the window.
    fn engine_resize_damage(
        &self,
        top: crate::XResourceId,
        whole: Rect,
        resize: PendingEngineResize,
        source: crate::XResourceId,
        drawn: &[Rect],
    ) -> Vec<Rect> {
        self.engine_resize_area(top, whole, resize, source, drawn).unwrap_or_else(|_| vec![whole])
    }

    fn engine_resize_area(
        &self,
        top: crate::XResourceId,
        whole: Rect,
        resize: PendingEngineResize,
        source: crate::XResourceId,
        drawn: &[Rect],
    ) -> Result<Vec<Rect>, sophia_protocol::region_algebra::RegionTooComplex> {
        let mut work = sophia_protocol::region_algebra::RegionWork::default();
        let moved = |rects: &[Rect], x, y| {
            rects.iter().map(|rect| crate::software::translate_rect(*rect, x, y)).collect::<Vec<_>>()
        };
        let namespace = self.windows.get(top).map_or(NamespaceId::from_raw(0), |record| record.namespace);
        let layers = self
            .painted_subtree(namespace, top, whole)
            .into_iter()
            .map(|window| window.layer)
            .filter(|layer| !self.window_is_input_only(layer.window))
            .collect::<Vec<_>>();
        let children = layers.iter().map(|layer| layer.clip).collect::<Vec<_>>();
        let uncovered = work.subtract(&[whole], &[resize.kept])?;
        let mut damage = match layers.iter().find(|layer| layer.window == source) {
            Some(layer) => work.intersect(&moved(drawn, layer.x, layer.y), &[layer.clip])?,
            None => drawn.to_vec(),
        };
        let uncovered_children = work.intersect(&children, &uncovered)?;
        damage = work.union(&damage, &uncovered_children)?;
        if matches!(
            self.resolved_background(top).0,
            crate::XWindowBackground::Pixel(_) | crate::XWindowBackground::Pixmap(_)
        ) {
            damage = work.union(&damage, &uncovered)?;
            if resize.forgotten {
                let forgotten = work.subtract(&[resize.kept], &children)?;
                damage = work.union(&damage, &forgotten)?;
            }
        }
        if resize.offset != (0, 0) {
            // The frame holds the children too, and they did not move.
            let (x, y) = resize.offset;
            damage = work.union(&damage, &children)?;
            damage = work.union(&damage, &moved(&children, x, y))?;
        }
        work.intersect(&damage, &[whole])
    }

    fn finish_drawing_update(&mut self, mut update: XDrawingUpdate) -> XAuthorityResponsePacket {
        let transaction_id = update.transaction;
        let source_window = update.target_window;
        let semantic_command = self
            .pending_raster_command
            .take()
            .map(XAuthorityRasterCommand::unless_clip_masked);
        let mut cpu_buffer_updates = Vec::new();
        if matches!(
            update.buffer,
            sophia_protocol::BufferSource::CpuBuffer { .. }
        ) && update.kind != crate::XDrawingUpdateKind::PresentPixmap
        {
            let (presentation_window, offset_x, offset_y) =
                match self.windows.presentation_root_and_offset(source_window) {
                    Ok(presentation) => presentation,
                    Err(error) => {
                        return XAuthorityResponsePacket::rejected(transaction_id, error.into());
                    }
                };
            let Some(presentation_record) = self.windows.get(presentation_window) else {
                return XAuthorityResponsePacket::rejected(
                    transaction_id,
                    XAuthorityRuntimeError::UnknownResource,
                );
            };
            // An early raster would pin admission to the client's provisional size.
            if presentation_record.policy_map_pending
                && self.map_admission == crate::XMapAdmission::Placement
            {
                if let Err(error) = surface_transaction_from_drawing_update(&self.windows, update) {
                    return XAuthorityResponsePacket::rejected(transaction_id, error.into());
                }
                if source_window == presentation_window {
                    self.early_map_draws.insert(presentation_window);
                }
                return XAuthorityResponsePacket::accepted(transaction_id);
            }
            let presentation_size = Size {
                width: presentation_record.geometry.width,
                height: presentation_record.geometry.height,
            };
            update.previous_committed_generation = presentation_record.generation;
            // A bounding shape on the toplevel is what clips the composed
            // result; an unset one leaves the buffer opaque as before.
            let shape =
                match self.effective_shape(presentation_window, crate::X_SHAPE_KIND_BOUNDING) {
                    (true, rects) => Some(rects),
                    (false, _) => None,
                };
            // Publish map paint with the first client draw, even when a child draws first.
            let background = self.pending_map_paint.get(&presentation_window).copied();
            let whole = Rect {
                x: 0,
                y: 0,
                width: presentation_size.width,
                height: presentation_size.height,
            };
            let resize = self
                .pending_engine_resizes
                .get(&presentation_window)
                .copied()
                .filter(|_| background.is_none() && self.software_buffers.has_backing(presentation_window));
            let (paint_source, offset_x, offset_y) = if background.is_some() {
                update.damage = Region::single(whole);
                (presentation_window, 0, 0)
            } else if let Some(resize) = resize {
                update.damage.rects = self.engine_resize_damage(
                    presentation_window,
                    whole,
                    resize,
                    source_window,
                    &update.damage.rects,
                );
                // The journal describes the window before the resize; no
                // extent matches this one, so the next command starts over.
                self.raster_store.invalidate_unjournaled_presentation(
                    presentation_window,
                    Size { width: 0, height: 0 },
                );
                (presentation_window, 0, 0)
            } else {
                (source_window, offset_x, offset_y)
            };
            let mut stacking = self.present_stacking(presentation_window, paint_source);
            stacking.previous_offset = resize.map_or((0, 0), |resize| resize.offset);
            if source_window != paint_source
                && !stacking.above.iter().any(|layer| layer.window == source_window)
            {
                return XAuthorityResponsePacket::accepted(transaction_id);
            }
            let Some(presentation_update) = self.software_buffers.present_window_damage(
                presentation_window,
                presentation_size,
                paint_source,
                offset_x,
                offset_y,
                &update.damage.rects,
                shape.as_deref(),
                &stacking,
            ) else {
                return XAuthorityResponsePacket::rejected(
                    transaction_id,
                    XAuthorityRuntimeError::InvalidResource,
                );
            };
            update.target_window = presentation_window;
            update.buffer = sophia_protocol::BufferSource::CpuBuffer {
                handle: presentation_update.handle(),
            };
            // The authority composed this raster itself, at the presentation
            // buffer's size, so it spans exactly what it fills.
            update.presentation_extent = Some(presentation_update.size());
            update.raster_extent = Some(presentation_update.size());
            update.damage = Region {
                rects: update
                    .damage
                    .rects
                    .iter()
                    .map(|rect| Rect {
                        x: rect.x.saturating_add(offset_x),
                        y: rect.y.saturating_add(offset_y),
                        width: rect.width,
                        height: rect.height,
                    })
                    .collect(),
            };
            cpu_buffer_updates.push(presentation_update.clone());
            if let Some(background) = background {
                if let crate::XWindowBackground::Pixel(pixel) = background
                    && stacking.above.is_empty()
                    && source_window == presentation_window
                {
                    cpu_buffer_updates.extend(self.raster_store.record(
                        presentation_window,
                        presentation_size,
                        XAuthorityRasterCommand::Clear { rect: whole, pixel },
                    ));
                } else {
                    self.raster_store.invalidate_unjournaled_presentation(
                        presentation_window,
                        presentation_size,
                    );
                }
            }
            if let Some(command) = semantic_command.filter(|_| source_window == paint_source) {
                let mut command = command.translated(offset_x, offset_y);
                // Replay draws over the whole toplevel, so a command is held
                // to what its window shows there (t200).
                if stacking.source_clip.is_some() || !stacking.above.is_empty() {
                    let size = presentation_update.size();
                    let shown = stacking.source_clip.unwrap_or(Rect {
                        x: 0,
                        y: 0,
                        width: size.width,
                        height: size.height,
                    });
                    let above = stacking
                        .above
                        .iter()
                        .map(|layer| layer.clip)
                        .collect::<Vec<_>>();
                    command = sophia_protocol::geometry::region_algebra::subtract(&[shown], &above)
                        .and_then(|visible| command.clipped_to(&visible))
                        .unwrap_or(XAuthorityRasterCommand::Unsupported(XRasterUnsupportedKind::ClipRegion));
                }
                cpu_buffer_updates.extend(self.raster_store.record(
                    presentation_window,
                    presentation_update.size(),
                    command,
                ));
            } else {
                self.raster_store.invalidate_unjournaled_presentation(
                    presentation_window,
                    presentation_update.size(),
                );
            }
        }
        self.publish_drawing(update, cpu_buffer_updates)
    }

    fn publish_drawing(
        &mut self,
        update: XDrawingUpdate,
        cpu_buffer_updates: Vec<AuthorityCpuBufferUpdate>,
    ) -> XAuthorityResponsePacket {
        let transaction_id = update.transaction;
        let window = update.target_window;
        let previous_generation = update.previous_committed_generation;
        let cpu_present = update.kind == crate::XDrawingUpdateKind::PresentPixmap
            && matches!(
                update.buffer,
                sophia_protocol::BufferSource::CpuBuffer { .. }
            );
        let precise_cpu_present = cpu_present && update.raster_damage.is_some();
        let mut transaction = match surface_transaction_from_drawing_update(&self.windows, update) {
            Ok(transaction) => transaction,
            Err(error) => {
                return XAuthorityResponsePacket::rejected(transaction_id, error.into());
            }
        };
        // A window that shaped its input answers the pointer only inside
        // that shape; one that has not is interactive everywhere.
        transaction.input_region = match self.effective_shape(window, crate::X_SHAPE_KIND_INPUT) {
            (true, rects) => Some(Region { rects }),
            (false, _) => None,
        };
        let window_generation = match self.windows.advance_generation(window, previous_generation) {
            Ok(generation) => generation,
            Err(error) => return XAuthorityResponsePacket::rejected(transaction_id, error.into()),
        };
        self.retire_window_frame(window);
        if matches!(transaction.target_buffer(), sophia_protocol::BufferSource::DmaBuf { .. }) {
            self.client_buffer_frames.insert(window);
        }
        // A retained CPU background is not the source of a later DRI3 Present.
        // Expand density variants only for the exact backing this draw chose;
        // changing the source here also changes Present's routing and fences.
        if let Some(canonical) = self.software_buffers.presentation_snapshot(window)
            && transaction.target_buffer()
                == (sophia_protocol::BufferSource::CpuBuffer {
                    handle: canonical.handle,
                })
        {
            let damage =
                precise_cpu_present.then(|| transaction.content.canonical_variant().damage.clone());
            transaction.content = self
                .raster_store
                .content_set_with_canonical_damage(window, canonical, damage);
            self.cpu_publications.insert(
                window,
                CpuPublication {
                    window_generation,
                    handle: canonical.handle,
                    buffer_generation: canonical.generation,
                    from_present: cpu_present,
                },
            );
        }
        let mut updates = core::mem::take(&mut self.last_cpu_buffer_updates);
        updates.extend(cpu_buffer_updates);
        self.send_unheld_buffers_whole(window, &transaction, &mut updates);
        self.last_cpu_buffer_updates = updates;
        let mut response = XAuthorityResponsePacket::accepted(transaction_id);
        response.transactions.push(transaction);
        response
    }

    /// Every transaction that gives a window content passes through here. A
    /// buffer Session may not hold when it arrives goes out whole, in place
    /// of this dispatch's patches to it.
    pub(crate) fn send_unheld_buffers_whole(
        &mut self,
        window: crate::XResourceId,
        transaction: &sophia_protocol::SurfaceTransaction,
        updates: &mut Vec<AuthorityCpuBufferUpdate>,
    ) {
        let unheld = self.raster_store.publish(
            window, transaction.transaction.raw(), &transaction.content);
        for handle in unheld {
            let Some(snapshot) = self.software_buffers.presentation_snapshot(window)
                .filter(|canonical| canonical.handle == handle)
                .or_else(|| self.raster_store.variant_snapshot(window, handle))
            else {
                continue;
            };
            let whole = AuthorityCpuBufferUpdate::Replace(snapshot.clone());
            let at = updates.iter().position(|update| update.handle() == handle)
                .unwrap_or(updates.len());
            updates.retain(|update| update.handle() != handle);
            updates.insert(at, whole);
        }
    }

    /// Applies one protocol-neutral Engine raster requirement to the
    /// presentation surface currently owning that `SurfaceId`. Late or stale
    /// requirements fail closed before allocating or publishing pixels.
    pub fn apply_surface_raster_requirements(
        &mut self,
        transaction: TransactionId,
        requirements: &sophia_protocol::SurfaceRasterRequirements,
    ) -> Result<crate::XSurfaceRasterOutcome, XAuthorityRuntimeError> {
        use crate::XSurfaceRasterOutcome;
        requirements
            .validate()
            .map_err(|_| XAuthorityRuntimeError::InvalidResource)?;
        if !transaction.is_valid() {
            return Err(XAuthorityRuntimeError::InvalidResource);
        }
        let record = self
            .windows
            .presentation_for_surface(requirements.surface)
            .cloned()
            .ok_or(XAuthorityRuntimeError::UnknownResource)?;
        // A requirement is advisory demand, not a contract pinned to the
        // generation Engine had committed when it asked. Engine builds
        // requirements from its committed scene and commits authority
        // transactions as an ordered chain, so under a drawing client it names
        // a generation this authority already passed. Answering from current
        // state is correct because this call publishes a complete replacement
        // transaction rather than amending committed content, and the response
        // travels the same ordered egress as ordinary draws, so it commits
        // once Engine's chain reaches the generation it is anchored at.
        //
        // The authority running *behind* the request is the genuine error: it
        // names content that was never produced.
        if record.generation < requirements.committed_content_generation {
            return Ok(XSurfaceRasterOutcome::SampledFallback {
                cause: crate::XRasterFallbackCause::StaleContentGeneration,
                observed_content_generation: record.generation,
            });
        }
        // A surface whose pixels arrived through a renderer or pixmap Present
        // has no canonical CPU drawable, so there is nothing to replay from.
        // That is an ordinary content state, not a runtime failure: reporting
        // it as an error here would propagate out of the connection loop and
        // take the whole X server down over one surface's demand.
        let Some(canonical) = self
            .software_buffers
            .presentation_snapshot(record.id)
            .cloned()
        else {
            return Ok(XSurfaceRasterOutcome::SampledFallback {
                cause: crate::XRasterFallbackCause::NoCanonicalRaster,
                observed_content_generation: record.generation,
            });
        };
        if canonical.size != requirements.logical_extent {
            return Ok(XSurfaceRasterOutcome::SampledFallback {
                cause: crate::XRasterFallbackCause::LogicalExtentMismatch,
                observed_content_generation: record.generation,
            });
        }
        // The store's refusals — a changed extent, a projected size or stride
        // overflow, a backing bound — are all states this surface can
        // legitimately be in, so they answer the demand rather than fail the
        // runtime.
        let satisfied =
            match self
                .raster_store
                .satisfy(record.id, requirements, canonical.bytes.len())
            {
                Ok(outcome) => outcome,
                Err(_) => {
                    return Ok(XSurfaceRasterOutcome::SampledFallback {
                        cause: crate::XRasterFallbackCause::LogicalExtentMismatch,
                        observed_content_generation: record.generation,
                    });
                }
            };
        let mut updates = match satisfied {
            crate::XRasterSatisfyOutcome::Satisfied(updates) => updates,
            crate::XRasterSatisfyOutcome::Fallback(cause) => {
                return Ok(XSurfaceRasterOutcome::SampledFallback {
                    cause,
                    observed_content_generation: record.generation,
                });
            }
        };
        let content = self.raster_store.content_set(record.id, &canonical);
        let all_satisfied = requirements.classes.iter().all(|class| {
            content.variants().iter().any(|variant| {
                variant.density_millis == class.density_millis
                    && variant.transform == class.transform
                    && variant.fidelity == sophia_protocol::SurfaceContentFidelity::AuthorityRaster
            })
        });
        if !all_satisfied {
            // Guards content-set variant truncation: the store accepted the
            // requirement, but publication could not carry every class.
            return Ok(XSurfaceRasterOutcome::SampledFallback {
                cause: crate::XRasterFallbackCause::BackingCapacity,
                observed_content_generation: record.generation,
            });
        }
        // A window that shaped its input answers the pointer only inside
        // that shape; one that has not is interactive everywhere.
        let input_region = match self.effective_shape(record.id, crate::X_SHAPE_KIND_INPUT) {
            (true, rects) => Some(Region { rects }),
            (false, _) => None,
        };
        let surface_transaction = sophia_protocol::SurfaceTransaction {
            transaction,
            authority: sophia_protocol::AuthorityKind::SophiaX,
            surface: record.surface,
            namespace: Some(record.namespace),
            input_region,
            target_geometry: record.interior_geometry(),
            content,
            // Engine asked for this raster at this extent and the store
            // produced it, so what it fills is what it spans.
            presentation_extent: requirements.logical_extent,
            damage: Region::single(Rect {
                x: 0,
                y: 0,
                width: requirements.logical_extent.width,
                height: requirements.logical_extent.height,
            }),
            readiness: sophia_protocol::SurfaceTransactionReadiness::Ready,
            timeout_msec: 250,
            previous_committed_generation: record.generation,
        };
        let window_generation = self
            .windows
            .advance_generation(record.id, record.generation)
            .map_err(XAuthorityRuntimeError::from)?;
        self.send_unheld_buffers_whole(record.id, &surface_transaction, &mut updates);
        // A density update keeps the canonical CPU image but breaks consecutive Presents.
        self.cpu_publications.insert(
            record.id,
            CpuPublication {
                window_generation,
                handle: canonical.handle,
                buffer_generation: canonical.generation,
                from_present: false,
            },
        );
        Ok(XSurfaceRasterOutcome::Satisfied(Box::new(
            crate::XAuthorityRasterRequirementResponse {
                identity: sophia_protocol::SurfaceRasterResponseIdentity {
                    transaction,
                    surface: record.surface,
                    // The generation this content was actually produced from,
                    // which may lead the one requested. Reporting the request
                    // back would misdescribe the pixels.
                    source_content_generation: record.generation,
                    requirement_generation: requirements.requirement_generation,
                },
                transaction: surface_transaction,
                cpu_buffer_updates: updates,
            },
        )))
    }
}
