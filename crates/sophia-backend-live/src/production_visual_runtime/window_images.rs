//! A native window's image goes the way of a software Present: committed,
//! composed, and ended by the retirement of the exact frames that carry it.
//! Its end is reported here and not as X Present feedback. The layout hears of
//! the retirement as it does for X.
use super::*;
use sophia_engine::UsedWindowImage;
use sophia_protocol::{
    AuthorityKind, NamespaceId, Size, SurfaceContentFidelity, SurfaceContentSet,
    SurfaceContentVariant, SurfaceRasterTransform, SurfaceTransactionReadiness,
};
use sophia_renderer_live::{
    LIVE_CPU_BUFFER_MAX_BYTES, LIVE_RENDERER_SCANOUT_FORMAT_ARGB8888,
    LIVE_RENDERER_SCANOUT_FORMAT_XRGB8888, LiveCpuBufferSource, LiveCpuPixelStorage,
};
use sophia_runtime::{WindowImageId, WindowImageRef};

/// The first transaction of a window image. X counts up from 1, and layout
/// epochs from `1 << 63`.
pub const WINDOW_IMAGE_TRANSACTIONS: u64 = 1 << 62;
/// The first buffer handle of a window. X counts up from 1 and from `1 << 63`.
const WINDOW_IMAGE_HANDLES: u64 = 1 << 62;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WindowImagePlacement {
    /// The window's place now, in logical root coordinates. The image starts
    /// at its corner, is never scaled to it, and is seen only within it.
    pub place: Rect,
    /// Pixels of the image for 1000 logical ones: 1000 at scale 1.
    pub density_millis: u32,
    pub namespace: NamespaceId,
}

/// How the use of one image ended.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WindowImageOutcome {
    /// Every output of its frames has flipped, and one of them drew the
    /// window.
    Shown {
        image: WindowImageId,
        /// The clock output's page flip, in microseconds of CLOCK_MONOTONIC.
        time_usec: u64,
        /// The display's own count of refreshes at that flip. Zero if it has
        /// no counter.
        refresh_count: u64,
    },
    /// No screen is known to have shown it: its frames were thrown away, none
    /// of them drew the window, or there was no output. The use stands. The
    /// image is submitted again to be shown.
    Discarded(WindowImageId),
}

/// Makes the authority groups of window images. One for a runtime.
#[derive(Debug, Default)]
pub struct WindowImageGroups {
    submitted: u64,
    opened: u64,
    /// One buffer handle for each window, for as long as it lives.
    handles: BTreeMap<SurfaceId, u64>,
}

impl WindowImageGroups {
    /// The group that shows a used image. It comes back if its pixels are no
    /// whole logical size at this density, if the place is empty, or if the
    /// image is larger than the renderer takes.
    pub fn image(
        &mut self,
        used: UsedWindowImage,
        at: WindowImagePlacement,
    ) -> Result<LiveProductionAuthorityGroup, UsedWindowImage> {
        self.group(&used.image, used.damage, at).ok_or(used)
    }

    /// The same image once more, after it was discarded. All of it is new.
    pub fn again(
        &mut self,
        image: WindowImageRef,
        at: WindowImagePlacement,
    ) -> Result<LiveProductionAuthorityGroup, WindowImageRef> {
        self.group(&image, None, at).ok_or(image)
    }

    /// The group that takes a closed window off the screen.
    pub fn closed(&mut self, window: SurfaceId) -> LiveProductionAuthorityGroup {
        self.handles.remove(&window);
        LiveProductionAuthorityGroup {
            transaction: self.next_transaction(),
            transactions: Vec::new(),
            cpu_buffer_updates: Vec::new(),
            removed_surfaces: vec![window],
            present_submissions: Vec::new(),
            software_present_submissions: Vec::new(),
        }
    }

    fn next_transaction(&mut self) -> TransactionId {
        let transaction = TransactionId::from_raw(WINDOW_IMAGE_TRANSACTIONS + self.submitted);
        self.submitted += 1;
        transaction
    }

    fn group(
        &mut self,
        image: &WindowImageRef,
        damage: Option<Rect>,
        at: WindowImagePlacement,
    ) -> Option<LiveProductionAuthorityGroup> {
        let (layout, id) = (image.layout(), image.id());
        if at.place.is_empty() || image.bytes().len() > LIVE_CPU_BUFFER_MAX_BYTES {
            return None;
        }
        let logical = |pixels: i32| {
            (i64::from(pixels) * 1_000)
                .checked_div(at.density_millis.into())
                .and_then(|extent| i32::try_from(extent).ok())
        };
        let handle = self.handles.get(&id.window).copied();
        let handle = handle.unwrap_or(WINDOW_IMAGE_HANDLES + self.opened);
        let source = BufferSource::CpuBuffer { handle };
        let damage = match damage {
            Some(rect) if rect.is_empty() => Region::empty(),
            Some(rect) => Region::single(rect),
            None => Region::single(Rect {
                x: 0,
                y: 0,
                width: layout.size.width,
                height: layout.size.height,
            }),
        };
        let extent = Size {
            width: logical(layout.size.width)?,
            height: logical(layout.size.height)?,
        };
        let content = SurfaceContentSet::new(
            extent,
            vec![SurfaceContentVariant {
                variant: 1,
                source,
                pixel_size: layout.size,
                density_millis: at.density_millis,
                transform: SurfaceRasterTransform::Normal,
                fidelity: SurfaceContentFidelity::AuthorityRaster,
                damage,
            }],
        )
        .ok()?
        .clipped_to_surface();
        if self.handles.insert(id.window, handle).is_none() {
            self.opened += 1;
        }
        let transaction = self.next_transaction();
        let surface = SurfaceTransaction {
            transaction,
            authority: AuthorityKind::SophiaNative,
            surface: id.window,
            namespace: Some(at.namespace),
            target_geometry: at.place,
            input_region: None,
            content,
            // What the window asks for, not what this image has: by it the
            // layout tells a frame of an older size from one that ends a
            // resize.
            presentation_extent: Size {
                width: at.place.width,
                height: at.place.height,
            },
            damage: Region::single(at.place),
            readiness: SurfaceTransactionReadiness::Ready,
            timeout_msec: 0,
            // The runtime sets it when it takes the group in.
            previous_committed_generation: 0,
        };
        let update = LiveProductionCpuBufferUpdate::new(
            transaction,
            id.window,
            crate::LiveCpuBufferUpdate::Replace(LiveCpuBufferSource {
                pixel_version: None,
                handle,
                size: layout.size,
                stride: layout.stride,
                format: match layout.format {
                    1 => LIVE_RENDERER_SCANOUT_FORMAT_ARGB8888,
                    _ => LIVE_RENDERER_SCANOUT_FORMAT_XRGB8888,
                },
                generation: id.generation.get(),
                bytes: LiveCpuPixelStorage::Window(image.clone()),
            }),
        );
        let submission = LiveProductionSoftwarePresentSubmission {
            superseded: false,
            window_image: Some(id),
            candidate: surface.key(),
            source_size: layout.size,
            transaction,
            surface: id.window,
            acquire_fence: None,
            idle_fence: None,
        };
        Some(LiveProductionAuthorityGroup {
            transaction,
            transactions: vec![surface],
            cpu_buffer_updates: vec![update],
            removed_surfaces: Vec::new(),
            present_submissions: Vec::new(),
            software_present_submissions: vec![submission],
        })
    }
}

pub(super) fn is_window_image(update: &crate::LiveCpuBufferUpdate) -> bool {
    matches!(
        update,
        crate::LiveCpuBufferUpdate::Replace(LiveCpuBufferSource {
            bytes: LiveCpuPixelStorage::Window(_),
            ..
        })
    )
}

/// Which submitted surfaces each frame of a batch draws, as a window or as a
/// preview of one.
pub(super) fn drawn_surfaces(
    batch: &[(OutputId, Vec<crate::LiveProductionHeadCompositionFrame>)],
    submissions: &[LiveProductionSoftwarePresentSubmission],
) -> BTreeSet<(OutputId, SurfaceId)> {
    batch
        .iter()
        .flat_map(|(output, frames)| frames.iter().map(move |frame| (*output, frame)))
        .filter_map(|(output, frame)| Some((output, frame.frame.output_damage_snapshot.as_ref()?)))
        .flat_map(|(output, snapshot)| {
            submissions
                .iter()
                .map(|submission| submission.surface)
                .filter(|surface| {
                    snapshot
                        .surfaces
                        .iter()
                        .any(|state| state.surface == *surface)
                        || snapshot
                            .compositor_display_list
                            .surface_instances()
                            .any(|instance| instance.source == *surface)
                })
                .map(move |surface| (output, surface))
        })
        .collect()
}

/// A retirement's `msc` numbers its frame. The display's own count is in the
/// evidence of the head whose flip gave the retirement its time.
pub(super) fn refresh_count(retirement: &LiveProductionNativeFrameRetirement) -> u64 {
    retirement
        .clocks
        .evidence()
        .iter()
        .find(|clock| clock.sample.ust_usec == retirement.ust)
        .map_or(0, |clock| clock.sample.msc)
}

impl LiveProductionVisualRuntime {
    /// How the images submitted before have ended, in that order. To be asked
    /// after each cycle, each native service and each change of outputs.
    pub fn drain_window_images_into(&mut self, outcomes: &mut Vec<WindowImageOutcome>) {
        outcomes.append(&mut self.window_image_outcomes);
    }

    /// Counts the frames that have left an output, of whatever content. An
    /// image that was discarded waits for the next one.
    pub fn native_retirements(&self) -> u64 {
        self.native_retirements
    }

    /// Lets go of what removed surfaces held, once they are committed away. A
    /// frame that still shows one has its own clones. An idle desktop may run
    /// no other cycle that would do it.
    pub(super) fn release_removed_cpu_buffers(
        &mut self,
        scene: &mut LiveProductionCpuScene,
        removed: &[SurfaceId],
        staged: &[u64],
    ) {
        if removed.is_empty() {
            return;
        }
        write_cpu_buffer_residency(
            &mut self.cpu_buffer_residency,
            self.production.committed_surfaces(),
            &LiveProductionAuthorityBatch::default(),
            self.surface_content_stream
                .deferred_items()
                .chain(self.released_surface_content.iter()),
            self.present_scheduler.retained_cpu_buffer_handles(),
            staged,
            &self.recent_cpu_buffer_updates,
        );
        scene.reconcile_buffer_residency(&self.cpu_buffer_residency);
    }

    /// Tells the owner of a rejected software Present: X, or a window image's.
    pub(super) fn route_software_rejection(
        &mut self,
        submission: &LiveProductionSoftwarePresentSubmission,
        outcome: crate::LivePresentFeedbackOutcome,
    ) {
        match submission.window_image {
            Some(image) => self
                .window_image_outcomes
                .push(WindowImageOutcome::Discarded(image)),
            None => self.route_present_feedback(outcome),
        }
    }
}
