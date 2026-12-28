//! The images of native windows on their way to the screen and back. The layout
//! sees an ordinary software Present. The pixels wait here until it lets the
//! transaction go, and what became of them is told to the application.
use super::*;
use crate::namespace_launch::images::UnwantedImage;
use crate::namespace_launch::native_windows::{NativeTurn, NativeWindows};
use sophia_backend_live::{
    LiveProductionAuthorityGroup, WindowImageGroups, WindowImageOutcome, WindowImagePlacement,
};
use sophia_engine::{WindowImageQueue, WindowImageWithdrawal};
use sophia_protocol::AuthoritySoftwarePresentSubmission;
use sophia_protocol::pixel_ring::{NeverShownCause, PresentedResult};
use sophia_runtime::{WindowImageId, WindowImageRef};

/// shortcut: every window is drawn at scale 1, as `native_windows` tells it.
const DENSITY_MILLIS: u32 = 1_000;

/// The contract has no word for an image that the renderer does not take.
const NOT_SHOWN: PresentedResult = PresentedResult::NeverShown(NeverShownCause::NotShowable);

const WITHDRAWN: PresentedResult = PresentedResult::NeverShown(NeverShownCause::Withdrawn);

pub(super) struct WindowImageFlow {
    queue: WindowImageQueue,
    groups: WindowImageGroups,
    windows: BTreeSet<SurfaceId>,
    /// What the layout does not see of a group, by its transaction.
    held: BTreeMap<TransactionId, LiveProductionAuthorityGroup>,
    outcomes: Vec<WindowImageOutcome>,
    /// Windows whose used image has to be submitted once more.
    again: BTreeSet<SurfaceId>,
    /// The last submission of each window, until it is shown.
    submitted: BTreeMap<SurfaceId, Submitted>,
    /// Windows whose last submission ended in no frame that drew them.
    undrawn: BTreeSet<SurfaceId>,
    /// Images that Engine is asked for, once it cannot draw their windows.
    unwanted: Vec<UnwantedImage>,
}

/// How long a discarded image waits on a still screen, where no frame leaves
/// an output. It may have been discarded with no frame of its own, as when the
/// outputs were changed.
const STILL_SCREEN: Duration = Duration::from_secs(1);

struct Submitted {
    at: Instant,
    candidate: sophia_protocol::SurfaceTransactionKey,
    /// `Screens::retirements` at that time.
    retirements: u64,
}

/// What the renderer has on its outputs now.
#[derive(Default)]
pub(super) struct Screens {
    /// Each output's part of the root.
    pub(super) viewports: Vec<(sophia_protocol::OutputId, Rect)>,
    /// Counts the frames that have left an output.
    pub(super) retirements: u64,
}

impl Screens {
    fn meet(&self, place: Rect) -> bool {
        let place = [place];
        self.viewports.iter().any(|(_, screen)| {
            sophia_protocol::region_algebra::intersect(&[*screen], &place)
                .is_ok_and(|seen| !seen.is_empty())
        })
    }
}

impl WindowImageFlow {
    pub(super) fn new(engine: sophia_runtime::EngineInstance) -> Self {
        Self {
            queue: WindowImageQueue::new(engine),
            groups: WindowImageGroups::default(),
            windows: BTreeSet::new(),
            held: BTreeMap::new(),
            outcomes: Vec::new(),
            again: BTreeSet::new(),
            submitted: BTreeMap::new(),
            undrawn: BTreeSet::new(),
            unwanted: Vec::new(),
        }
    }

    pub(super) fn has_windows(&self) -> bool {
        !self.windows.is_empty()
    }

    /// Takes in what the applications did, before the turn's batches go on.
    pub(super) fn take(&mut self, turn: &mut NativeTurn, native: &NativeWindows) {
        for batch in &turn.batches {
            for intent in &batch.presentation_intents {
                self.queue.open(intent.surface);
                self.windows.insert(intent.surface);
            }
        }
        for (surface, image) in turn.accepted.drain(..) {
            if let Err(image) = self.queue.accept(image) {
                native.presented(surface, image.id().frame, NOT_SHOWN, false);
            }
        }
        self.unwanted.append(&mut turn.unwanted);
        for surface in turn
            .batches
            .iter()
            .flat_map(|batch| &batch.removed_surfaces)
        {
            self.queue.close(*surface);
            // The layout takes the window off the screen with the batch.
            let _ = self.groups.closed(*surface);
            self.windows.remove(surface);
            self.again.remove(surface);
            self.submitted.remove(surface);
            self.undrawn.remove(surface);
            // What is held stays until the layout lets go of it: its batch may
            // still wait before this one, and must not go on without pixels.
        }
    }

    /// Tells the applications what became of their images.
    pub(super) fn settle(
        &mut self,
        runtime: Option<&mut LiveProductionVisualRuntime>,
        layout: &mut PersistentLiveLayout,
        native: &NativeWindows,
    ) {
        if let Some(runtime) = runtime {
            runtime.drain_window_images_into(&mut self.outcomes);
        }
        for outcome in std::mem::take(&mut self.outcomes) {
            match outcome {
                WindowImageOutcome::Shown {
                    image,
                    time_usec,
                    refresh_count,
                } => {
                    let shown = PresentedResult::Shown {
                        time_usec,
                        refresh_count,
                    };
                    if let Some(told) = self.queue.shown(image) {
                        self.submitted.remove(&image.window);
                        self.undrawn.remove(&image.window);
                        native.presented(image.window, image.frame, shown, told.full_damage);
                    }
                }
                WindowImageOutcome::Discarded(image) => {
                    if self.is_current(image) {
                        if let Some(submitted) = self.submitted.get(&image.window) {
                            layout.reject_window_image(submitted.candidate);
                        }
                        self.again.insert(image.window);
                        self.undrawn.insert(image.window);
                    }
                }
            }
        }
    }

    /// Submits the next image of each window that `may_be_shown` and has a
    /// place on `screens`. One that was discarded waits until another frame
    /// has left an output, so it cannot keep the owner loop busy by itself, or
    /// for `STILL_SCREEN`, so it cannot wait for ever.
    pub(super) fn submit(
        &mut self,
        native: &mut NativeWindows,
        layout: &mut PersistentLiveLayout,
        batches: &mut VecDeque<AuthorityObservedTransactionBatch>,
        screens: &Screens,
        now: Instant,
        mut may_be_shown: impl FnMut(&PersistentLiveLayout, SurfaceId) -> bool,
    ) {
        // The layout may give up what it held back. No frame had the image.
        let mut dropped = Vec::new();
        self.held.retain(|transaction, group| {
            let known = layout.holds_group(*transaction)
                || batches
                    .iter()
                    .any(|batch| batch.transaction == *transaction);
            if !known {
                dropped.extend(submits(group));
            }
            known
        });
        for window in dropped {
            if self.windows.contains(&window) {
                self.submitted.remove(&window);
                self.again.insert(window);
            }
        }
        for window in self.windows.clone() {
            let Some(at) = placed(native, layout, screens, window, &mut may_be_shown) else {
                continue;
            };
            let retirements = screens.retirements;
            if self.again.contains(&window)
                && let Some(submitted) = self.submitted.get(&window)
                && submitted.retirements == retirements
                && now.duration_since(submitted.at) < STILL_SCREEN
            {
                continue;
            }
            let at = WindowImagePlacement {
                place: at.0,
                density_millis: DENSITY_MILLIS,
                namespace: at.1,
            };
            let group = if self.again.remove(&window) {
                let Some(image) = self.queue.current(window).cloned() else {
                    continue;
                };
                self.groups.again(image, at)
            } else {
                let Some(used) = self.queue.use_next(window, true) else {
                    continue;
                };
                self.groups.image(used, at).map_err(|used| used.image)
            };
            match group {
                Ok(group) => {
                    if let Some(submission) = group.software_present_submissions.first() {
                        let candidate = submission.candidate;
                        let submitted = Submitted {
                            at: now,
                            candidate,
                            retirements,
                        };
                        self.submitted.insert(window, submitted);
                    }
                    if let Some(batch) = self.divide(group, native, layout) {
                        batches.push_back(batch);
                    }
                }
                // The renderer never takes it. The next one may be better.
                Err(image) => refuse(&mut self.queue, native, &image),
            }
        }
        self.withdraw(native, now, |window| {
            placed(native, layout, screens, window, &mut may_be_shown).is_some()
        });
    }

    /// Asks Engine for the unwanted images. It comes after the use of what can
    /// be used, and an image that Engine will use by itself is not asked for:
    /// otherwise an application that draws faster than the display would have
    /// each one taken away before its refresh.
    fn withdraw(
        &mut self,
        native: &NativeWindows,
        now: Instant,
        mut may_be_drawn: impl FnMut(SurfaceId) -> bool,
    ) {
        for unwanted in std::mem::take(&mut self.unwanted) {
            let image = unwanted.image;
            let current = self.queue.current(image.window);
            if !self.windows.contains(&image.window)
                || current.is_some_and(|current| current.id().frame >= image.frame)
            {
                continue; // It was used, or its window has gone.
            }
            let last = self.submitted.get(&image.window);
            let is_drawn = !self.undrawn.contains(&image.window)
                && last.is_none_or(|last| now.duration_since(last.at) < STILL_SCREEN);
            if !unwanted.outdated && is_drawn && may_be_drawn(image.window) {
                self.unwanted.push(unwanted);
            } else if self.queue.withdraw(image) == WindowImageWithdrawal::Withdrawn {
                native.presented(image.window, image.frame, WITHDRAWN, false);
            }
        }
    }

    fn divide(
        &mut self,
        mut group: LiveProductionAuthorityGroup,
        native: &mut NativeWindows,
        layout: &mut PersistentLiveLayout,
    ) -> Option<AuthorityObservedTransactionBatch> {
        let surface = submits(&group)?;
        let mut batch = native.batch(surface, group.transaction)?;
        batch.transactions = std::mem::take(&mut group.transactions);
        batch.software_present_submissions = group
            .software_present_submissions
            .iter()
            .map(|submission| AuthoritySoftwarePresentSubmission {
                transaction: submission.transaction,
                surface,
                acquire_fence: None,
                idle_fence: None,
            })
            .collect();
        for submission in &group.software_present_submissions {
            if let BufferSource::CpuBuffer { handle } = submission.candidate.target_buffer {
                // X says this with its pixels, which the layout does not get.
                layout
                    .cpu_buffer_sizes
                    .insert(handle, submission.source_size);
            }
        }
        self.held.insert(group.transaction, group);
        Some(batch)
    }

    /// Puts the pixels back to the transactions that the layout let go.
    pub(super) fn join(&mut self, groups: &mut [LiveProductionAuthorityGroup]) {
        if self.held.is_empty() {
            return;
        }
        for group in groups {
            let Some(mut held) = self.held.remove(&group.transaction) else {
                continue;
            };
            let superseded = group
                .software_present_submissions
                .iter()
                .any(|s| s.superseded);
            for submission in &mut held.software_present_submissions {
                submission.superseded = superseded;
            }
            group.software_present_submissions = held.software_present_submissions;
            group.cpu_buffer_updates = held.cpu_buffer_updates;
        }
    }

    fn is_current(&self, image: WindowImageId) -> bool {
        let current = self.queue.current(image.window);
        current.is_some_and(|current| current.id() == image)
    }
}

/// Where Engine may draw the window now. None: it is not placed, or not on a
/// screen, or may not be shown.
fn placed(
    native: &NativeWindows,
    layout: &PersistentLiveLayout,
    screens: &Screens,
    window: SurfaceId,
    may_be_shown: &mut impl FnMut(&PersistentLiveLayout, SurfaceId) -> bool,
) -> Option<(Rect, NamespaceId)> {
    let at = native.placement(window)?;
    // Admission itself waits for the first image.
    let layer = layout.layers.get(&window);
    let on_screen = layer.is_none_or(|layer| screens.meet(layer.geometry));
    (on_screen && may_be_shown(layout, window)).then_some(at)
}

fn submits(group: &LiveProductionAuthorityGroup) -> Option<SurfaceId> {
    let submission = group.software_present_submissions.first()?;
    Some(submission.surface)
}

fn refuse(queue: &mut WindowImageQueue, native: &NativeWindows, image: &WindowImageRef) {
    let id = image.id();
    queue.shown(id);
    native.presented(id.window, id.frame, NOT_SHOWN, false);
}

#[path = "../../tests/support/live_session/window_images.rs"]
pub(super) mod tests;
