//! One application picture for a remote holder while the heads stay covered.
//! Nothing here queues a frame, repaints a head or publishes local input.
use super::*;

/// Bound to one uninterrupted lock-activity installation. Losing it is final:
/// reinstalling the same notice cannot revive this owner.
#[must_use]
pub struct LiveLockedOffscreen {
    receipt: SessionNoticeCoverage,
    owner: u64,
    cover: LiveSessionLockCoverage,
    output: OutputId,
    viewport: Rect,
    epoch: u64,
    layers: Option<Vec<LayerSnapshot>>,
}

/// Pixels and the only routes that match them. The projection is never the
/// runtime's own, which still describes the cover.
pub struct LiveLockedOffscreenFrame {
    pub image: LiveCpuComposedFrame,
    pub projection: LivePresentedInputProjection,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LiveLockedOffscreenRefusal {
    /// The lock, its receipt or the topology changed. End the holder.
    Ended,
    /// No complete picture this turn. Publish nothing and commit no input.
    Unavailable(&'static str),
}

impl LiveProductionVisualRuntime {
    /// `notice` is the owner's authorized request; `owner` and `cover` are the
    /// Session admission's own observations. All must match what is on screen.
    pub fn begin_locked_offscreen(
        &mut self,
        native: &LiveProductionNativeScanout,
        notice: &LiveSessionNotice,
        owner: u64,
        cover: LiveSessionLockCoverage,
    ) -> Option<LiveLockedOffscreen> {
        self.begin_locked_offscreen_on(native, notice, owner, cover)
    }

    pub(super) fn begin_locked_offscreen_on<T: NativeCompositionTarget>(
        &mut self,
        native: &T,
        notice: &LiveSessionNotice,
        owner: u64,
        cover: LiveSessionLockCoverage,
    ) -> Option<LiveLockedOffscreen> {
        let (output, viewport) = self.locked_offscreen_output()?;
        // A lock-activity receipt exists only while every head shows this lock.
        let shown = self.presented_session_notice_on(native)?;
        if !shown.confirms(notice) || !shown.locked_on(owner, cover) {
            return None;
        }
        Some(LiveLockedOffscreen {
            receipt: shown.track(),
            owner,
            cover,
            output,
            viewport,
            epoch: 0,
            layers: None,
        })
    }

    pub fn compose_locked_offscreen(
        &mut self,
        native: &LiveProductionNativeScanout,
        scene: &LiveProductionCpuScene,
        offscreen: &mut LiveLockedOffscreen,
    ) -> Result<LiveLockedOffscreenFrame, LiveLockedOffscreenRefusal> {
        self.compose_locked_offscreen_on(native, scene, offscreen)
    }

    /// Repeat the coverage and layer checks even when no application drew.
    /// Only the production owner can say whether the cached picture is current.
    pub fn check_locked_offscreen(
        &mut self,
        native: &LiveProductionNativeScanout,
        offscreen: &mut LiveLockedOffscreen,
    ) -> Result<(), LiveLockedOffscreenRefusal> {
        self.check_locked_offscreen_on(native, offscreen)
    }

    pub(super) fn check_locked_offscreen_on<T: NativeCompositionTarget>(
        &mut self,
        native: &T,
        offscreen: &mut LiveLockedOffscreen,
    ) -> Result<(), LiveLockedOffscreenRefusal> {
        use LiveLockedOffscreenRefusal::{Ended, Unavailable};
        if self.locked_offscreen_output() != Some((offscreen.output, offscreen.viewport))
            || !self.presented_session_notice_on(native).is_some_and(|s| {
                s.continues(&offscreen.receipt) && s.locked_on(offscreen.owner, offscreen.cover)
            })
        {
            return Err(Ended);
        }
        // These replace applications or claim their keys. Bars and docks do
        // neither, so they are only left out of the picture.
        if self.policy_presentation.is_some()
            || self.descriptor_overlay.is_some()
            || self
                .shell_content
                .contains_key(&(offscreen.output, LiveShellContentLayer::Launcher))
        {
            offscreen.layers = None;
            return Err(Unavailable("another layer owns the applications"));
        }
        Ok(())
    }

    pub(super) fn compose_locked_offscreen_on<T: NativeCompositionTarget>(
        &mut self,
        native: &T,
        scene: &LiveProductionCpuScene,
        offscreen: &mut LiveLockedOffscreen,
    ) -> Result<LiveLockedOffscreenFrame, LiveLockedOffscreenRefusal> {
        use LiveLockedOffscreenRefusal::{Ended, Unavailable};
        self.check_locked_offscreen_on(native, offscreen)?;
        // After an incomplete view, a request for the old projection stays stale
        // even if the same windows come back in the same places.
        let previous = offscreen.layers.take();
        let committed = self.production.committed_surfaces();
        let order = &self.presentation_order;
        let sources = scene.presentation_layers(committed, order);
        if sources.len() != order.len() {
            return Err(Unavailable("a window has no resident CPU buffer"));
        }
        let mut surfaces = BTreeSet::new();
        let mut handles = BTreeSet::new();
        let mut visible = 0;
        for (surface, source) in order.iter().zip(&sources) {
            let mut states = committed.iter().filter(|state| state.surface == *surface);
            let (Some(state), None) = (states.next(), states.next()) else {
                return Err(Unavailable("a window has no single committed state"));
            };
            if !surfaces.insert(*surface)
                || !self.surface_metadata.contains_key(surface)
                || !live_surface_routes_to_output(
                    *surface,
                    &self.surface_outputs,
                    &self.geometry_routed_surfaces,
                    offscreen.output,
                )
            {
                return Err(Unavailable("a window has an ambiguous place"));
            }
            // The composer draws one pixel per logical unit and skips what it
            // cannot read, so anything else would differ from the routes.
            let raster = state.content.canonical_variant();
            let buffer = &source.buffer;
            let geometry = state.geometry;
            if !handles.insert(buffer.handle)
                || raster.source
                    != (BufferSource::CpuBuffer {
                        handle: buffer.handle,
                    })
                || raster.transform != SurfaceRasterTransform::Normal
                || raster.pixel_size != buffer.size
                || buffer.size
                    != (Size {
                        width: geometry.width,
                        height: geometry.height,
                    })
            {
                return Err(Unavailable("a window's buffer is not its own content"));
            }
            let right = i64::from(geometry.x) + i64::from(geometry.width);
            let bottom = i64::from(geometry.y) + i64::from(geometry.height);
            visible += usize::from(
                right > 0
                    && bottom > 0
                    && geometry.x < offscreen.viewport.width
                    && geometry.y < offscreen.viewport.height,
            );
        }
        let elements = sources
            .iter()
            .map(|source| LiveCpuCompositionLayerRef {
                geometry: source.geometry,
                buffer: LiveCpuBufferSourceRef {
                    pixel_version: source.buffer.pixel_version,
                    handle: source.buffer.handle,
                    size: source.buffer.size,
                    stride: source.buffer.stride,
                    format: source.buffer.format,
                    generation: source.buffer.generation,
                    bytes: &source.buffer.bytes,
                },
            })
            .collect::<Vec<_>>();
        // Stateless: the scene's retained frame and damage belong to the heads.
        let size = Size {
            width: offscreen.viewport.width,
            height: offscreen.viewport.height,
        };
        let report = compose_live_cpu_frame_ref(size, &elements)
            .map_err(|_| Unavailable("the output is too large"))?;
        if report.layers_composed != visible {
            return Err(Unavailable("a visible window was not drawn"));
        }
        let layers = projection::input_layer_snapshots(committed, order, &self.surface_metadata);
        let routes_kept = previous.as_ref().is_some_and(|prior| {
            projection::same_interaction_projection(prior, &layers)
                && prior
                    .iter()
                    .zip(&layers)
                    .all(|(old, new)| old.input_region == new.input_region)
        });
        if !routes_kept {
            offscreen.epoch = offscreen.epoch.checked_add(1).ok_or(Ended)?;
        }
        offscreen.layers = Some(layers.clone());
        Ok(LiveLockedOffscreenFrame {
            image: report.frame,
            projection: LivePresentedInputProjection {
                output: offscreen.output,
                policy_publication: None,
                frame_completed: true,
                policy_visible: false,
                presented_keyboard: PresentedKeyboardScope::None,
                epoch: offscreen.epoch,
                layers,
                chrome_targets: Vec::new(),
                chrome_occlusion: None,
                descriptor_targets: Vec::new(),
                descriptor_occlusion: None,
                descriptor_projection: None,
                tab_occlusions: Vec::new(),
                content: Vec::new(),
            },
        })
    }

    /// Check the settled layout before offering a review. This says nothing
    /// about lock coverage or permission to open a view.
    /// shortcut: one output at the desktop origin, so frame and input
    /// coordinates agree. Map the origin before allowing a second output.
    pub fn locked_offscreen_output(&self) -> Option<(OutputId, Rect)> {
        let mut outputs = self.outputs.logical_viewports();
        let (output, viewport) = outputs.next()?;
        (outputs.next().is_none() && viewport.x == 0 && viewport.y == 0)
            .then_some((output, viewport))
    }
}
