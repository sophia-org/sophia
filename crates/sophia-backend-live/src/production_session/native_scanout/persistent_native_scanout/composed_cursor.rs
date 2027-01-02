// Display-only heads carry their pointer in the picture. The latest desired
// position belongs to the head, never to an input device or a client frame.

#[derive(Default)]
struct ComposedCursor {
    image: Option<(sophia_protocol::Rect, sophia_engine::CursorAsset)>,
    generation: u64,
    pixel_version: Option<sophia_renderer_live::LiveCpuPixelRevision>,
    pending_since: Option<Instant>,
    coalesced: u64,
    admitted: u64,
    max_delay: Duration,
}

impl ComposedCursor {
    fn place(&mut self, at: Option<(i32, i32)>, asset: &sophia_engine::CursorAsset) {
        let next = at.map(|(x, y)| sophia_protocol::Rect {
            x,
            y,
            width: asset.width() as i32,
            height: asset.height() as i32,
        });
        match (&self.image, next) {
            (None, None) => return,
            (Some((old, pixels)), Some(rect)) if pixels.digest() == asset.digest() => {
                if *old == rect {
                    return;
                }
            }
            _ => {
                self.generation = self.generation.wrapping_add(1);
                self.pixel_version =
                    at.and_then(|_| sophia_runtime::next_cpu_pixel_version().map(Into::into));
            }
        }
        if self.pending_since.is_some() {
            self.coalesced = self.coalesced.saturating_add(1);
        }
        self.pending_since.get_or_insert_with(Instant::now);
        self.image = next.map(|rect| (rect, asset.clone()));
    }

    fn damage(&self, size: sophia_protocol::Size) -> Option<sophia_engine::SoftwareCursorDamage> {
        let (target, _) = self.image.as_ref()?;
        let x = target.x.max(0);
        let y = target.y.max(0);
        let clip = sophia_protocol::Rect {
            x,
            y,
            width: target.x.saturating_add(target.width).min(size.width) - x,
            height: target.y.saturating_add(target.height).min(size.height) - y,
        };
        (!clip.is_empty()).then_some(sophia_engine::SoftwareCursorDamage {
            geometry: clip,
            generation: self.generation,
        })
    }

    /// Append after every other layer. Keep the full raster at a screen edge:
    /// clipping the target itself would stretch the visible part.
    fn compose(&self, frame: &mut LiveOwnedMixedCompositionFrame) -> Result<(), &'static str> {
        let Some((target, asset)) = &self.image else {
            return Ok(());
        };
        let snapshot = frame
            .output_damage_snapshot
            .as_mut()
            .ok_or("display cursor needs frame damage")?;
        let output = snapshot.output;
        // The lock may already have queued its cover before Session asks
        // every cursor to hide. A cover never carries any desktop pixels.
        if sophia_engine::presented_session_lock(output.id, &[Some(snapshot)]).is_some() {
            return Ok(());
        }
        let Some(damage) = self.damage(output.size) else {
            return Ok(());
        };
        let clip = damage.geometry;
        snapshot.software_cursor = Some(damage);
        frame.direct_scanout = sophia_engine::DirectScanoutVerdict::ComposedCursor;
        frame.layers.push(LiveOwnedMixedCompositionLayer::Cpu {
            buffer: sophia_renderer_live::LiveSharedCpuBufferSource {
                // One immutable upload identity across every move of this raster.
                pixel_version: self.pixel_version,
                handle: 0,
                size: sophia_protocol::Size {
                    width: target.width,
                    height: target.height,
                },
                stride: asset.width() * 4,
                format: sophia_protocol::DRM_FORMAT_ARGB8888,
                generation: self.generation,
                bytes: sophia_renderer_live::LiveCpuPixelStorage::Bytes(asset.shared_pixels()),
            },
            placement: sophia_renderer_live::LiveCompositionPlacement {
                target: *target,
                clip: Some(clip),
                transform: sophia_protocol::Transform::IDENTITY,
                alpha: 1.0,
                sampling: sophia_engine::HeadSamplingClass::Exact,
            },
        });
        Ok(())
    }

    fn admitted(&mut self) {
        if let Some(start) = self.pending_since.take() {
            self.admitted = self.admitted.saturating_add(1);
            self.max_delay = self.max_delay.max(start.elapsed());
        }
    }
}

impl LiveProductionNativeScanout {
    /// Cumulative counts within the native owner's lifetime. Admission means
    /// queued for rendering, not a flip or a GPU execution time.
    pub fn display_path_records(&self) -> impl Iterator<Item = String> + '_ {
        let state = &self.preview_images;
        let cold = (state.cold_deferred > 0).then(|| {
            format!(
                "sophia_live_image_migration schema=1 deferred={} ready={} refused={}",
                state.cold_deferred, state.cold_ready, state.cold_refused
            )
        });
        self.heads.iter().enumerate().filter(|(_, head)| head.enabled).map(|(index, head)| {
            let path = if self.exporters[index].borrows_renderer() {
                "composed"
            } else {
                match self.cursor_path {
                    crate::HardwareCursorPath::AtomicPlane => "atomic_plane",
                    crate::HardwareCursorPath::LegacyIoctl => "legacy_ioctl",
                }
            };
            let cursor = &head.composed_cursor;
            format!(
                "sophia_live_display_cursor schema=1 path={path} output={} head={} admitted={} coalesced={} max_wait_usec={}",
                head.output.id.raw(), head.head.raw(), cursor.admitted, cursor.coalesced,
                cursor.max_delay.as_micros()
            )
        }).chain(cold)
    }

    pub(crate) fn output_cursor_damage(
        &self,
        output: OutputId,
        size: sophia_protocol::Size,
    ) -> Option<sophia_engine::SoftwareCursorDamage> {
        let head = &self.heads[self.primary_head_index(output)?];
        head.composed_cursor.damage(size)
    }

    /// A queued cursor is visible only after the matching frame retires.
    /// This is observation only, never a reason to enqueue a second repaint.
    pub fn composed_cursor_pending(&self) -> bool {
        self.heads.iter().enumerate().any(|(index, head)| {
            head.enabled
                && self.exporters[index].borrows_renderer()
                && (head.composed_cursor.pending_since.is_some()
                    || head
                        .output_frames
                        .presented()
                        .and_then(|frame| frame.software_cursor)
                        != head.composed_cursor.damage(head.output.size))
        })
    }

    pub fn has_composed_pointer(&self) -> bool {
        self.heads
            .iter()
            .any(|head| head.enabled && head.composed_cursor.image.is_some())
    }

    pub(crate) fn cursor_repaint_due(&self) -> bool {
        self.heads.iter().any(|head| {
            head.enabled
                && head.composed_cursor.pending_since.is_some()
                && self.frame_queue_ready(head.output.id)
        })
    }

    pub(crate) fn schedule_cursor_repaints(&self, pending: &mut BTreeSet<OutputId>) {
        for head in &self.heads {
            if head.enabled && head.composed_cursor.pending_since.is_some() {
                pending.insert(head.output.id);
            }
        }
    }

    fn compose_display_cursors(
        &self,
        batches: &mut composition_admission::NativeHeadCompositionBatch,
    ) -> Result<(), &'static str> {
        if self
            .heads
            .iter()
            .all(|head| head.composed_cursor.image.is_none())
        {
            return Ok(());
        }
        for (output, frames) in batches {
            for frame in frames {
                let head = self
                    .heads
                    .iter()
                    .find(|head| head.output.id == *output && head.head == frame.head)
                    .ok_or("display cursor targets an unknown head")?;
                head.composed_cursor.compose(&mut frame.frame)?;
            }
        }
        Ok(())
    }

    fn settle_cursor_repaint(&mut self, output: OutputId) {
        for head in &mut self.heads {
            if head.enabled && head.output.id == output {
                head.composed_cursor.admitted();
            }
        }
    }
}
