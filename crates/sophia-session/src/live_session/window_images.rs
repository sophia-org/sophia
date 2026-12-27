//! The images of native windows on their way to the screen and back. The layout
//! sees an ordinary software Present. The pixels wait here until it lets the
//! transaction go, and what became of them is told to the application.
use super::*;
use crate::namespace_launch::native_windows::{NativeTurn, NativeWindows};
use sophia_backend_live::{
    LiveProductionAuthorityGroup, WindowImageGroups, WindowImageOutcome, WindowImagePlacement,
};
use sophia_engine::WindowImageQueue;
use sophia_protocol::AuthoritySoftwarePresentSubmission;
use sophia_protocol::pixel_ring::{NeverShownCause, PresentedResult};
use sophia_runtime::{WindowImageId, WindowImageRef};

/// shortcut: every window is drawn at scale 1, as `native_windows` tells it.
const DENSITY_MILLIS: u32 = 1_000;

/// The contract has no word for an image that the renderer does not take.
const NOT_SHOWN: PresentedResult = PresentedResult::NeverShown(NeverShownCause::NotShowable);

pub(super) struct WindowImageFlow {
    queue: WindowImageQueue,
    groups: WindowImageGroups,
    windows: BTreeSet<SurfaceId>,
    /// What the layout does not see of a group, by its transaction.
    held: BTreeMap<TransactionId, LiveProductionAuthorityGroup>,
    outcomes: Vec<WindowImageOutcome>,
    /// Windows whose used image has to be submitted once more.
    again: BTreeSet<SurfaceId>,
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
        }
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
                native.presented(surface, image.id().frame, NOT_SHOWN);
            }
        }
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
            self.held
                .retain(|_, group| submits(group) != Some(*surface));
        }
    }

    /// Tells the applications what became of their images.
    pub(super) fn settle(
        &mut self,
        runtime: Option<&mut LiveProductionVisualRuntime>,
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
                    if self.queue.shown(image).is_some() {
                        native.presented(image.window, image.frame, shown);
                    }
                }
                WindowImageOutcome::Discarded(image) => {
                    if self.is_current(image) {
                        self.again.insert(image.window);
                    }
                }
            }
        }
    }

    /// Submits the next image of each window that `may_be_shown`.
    pub(super) fn submit(
        &mut self,
        native: &mut NativeWindows,
        layout: &mut PersistentLiveLayout,
        batches: &mut VecDeque<AuthorityObservedTransactionBatch>,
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
        self.again.extend(dropped);
        for window in self.windows.clone() {
            let Some(at) = native.placement(window) else {
                continue; // The layout has not placed it.
            };
            if !may_be_shown(layout, window) {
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
                    if let Some(batch) = self.divide(group, native, layout) {
                        batches.push_back(batch);
                    }
                }
                // The renderer never takes it. The next one may be better.
                Err(image) => refuse(&mut self.queue, native, &image),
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

fn submits(group: &LiveProductionAuthorityGroup) -> Option<SurfaceId> {
    let submission = group.software_present_submissions.first()?;
    Some(submission.surface)
}

fn refuse(queue: &mut WindowImageQueue, native: &NativeWindows, image: &WindowImageRef) {
    let id = image.id();
    queue.shown(id);
    native.presented(id.window, id.frame, NOT_SHOWN);
}
