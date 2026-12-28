use super::*;
use rustix::event::PollFd;
use std::os::fd::{AsFd, AsRawFd, BorrowedFd};

/// Why a wait took the bounded short retry instead of an fd wait, one bit per
/// source, so the owner receipt can name the obligation behind each Service
/// deadline. Diagnostic only: `short_service` keeps the scheduling decision.
pub mod native_short_service {
    pub const FENCE_UNOBSERVED: u32 = 1 << 0;
    pub const PREPARATION_PENDING: u32 = 1 << 1;
    pub const PRESENTATION_QUEUED: u32 = 1 << 2;
    pub const SOFTWARE_FRAME_WAITING: u32 = 1 << 3;
    pub const OUTPUT_CLEANUP_PENDING: u32 = 1 << 4;
    pub const SUBMISSION_WITHOUT_DESCRIPTOR: u32 = 1 << 5;
    pub const FENCE_SIGNALED: u32 = 1 << 6;
    pub const POLLER_CALLBACKS: u32 = 1 << 7;
    pub const TOPOLOGY_DRAIN: u32 = 1 << 8;
    pub const HEAD_PENDING_CALLBACK: u32 = 1 << 9;
    pub const HEAD_PENDING_CONTENT: u32 = 1 << 10;
    pub const HEAD_RENDERING_CONTENT: u32 = 1 << 11;
    pub const HEAD_PREPARED_SCANOUT: u32 = 1 << 12;
    pub const HEAD_CLEANUP_PENDING: u32 = 1 << 13;
    pub const PREVIEW_FAILURES: u32 = 1 << 14;
    pub const TOPOLOGY_CLEANUP: u32 = 1 << 15;
    pub const DEFERRED_MIRROR: u32 = 1 << 16;
    pub const EXPORTER_PENDING_FRAME: u32 = 1 << 17;
    pub const EXPORTER_WORKER_IN_FLIGHT: u32 = 1 << 18;
    /// Receipt field suffixes, in bit order.
    pub const NAMES: [&str; 19] = [
        "fence_unobserved",
        "preparation_pending",
        "presentation_queued",
        "software_frame_waiting",
        "output_cleanup_pending",
        "submission_without_descriptor",
        "fence_signaled",
        "poller_callbacks",
        "topology_drain",
        "head_pending_callback",
        "head_pending_content",
        "head_rendering_content",
        "head_prepared_scanout",
        "head_cleanup_pending",
        "preview_failures",
        "topology_cleanup",
        "deferred_mirror",
        "exporter_pending_frame",
        "exporter_worker_in_flight",
    ];
}
use native_short_service as reason;

/// Borrowed readiness only: the existing completion pump remains the sole reader.
/// Drop this view before servicing, retiring or replacing any native owner.
#[derive(Default)]
pub struct LiveNativeCompletionWait<'a> {
    pub descriptors: Vec<BorrowedFd<'a>>,
    /// A submitted singleton's card is the first descriptor. Fences follow.
    pub single_card: Option<LiveNativeCardSubscription<'a>>,
    /// Work without a readiness contract still receives bounded short service.
    pub short_service: bool,
    /// Which `native_short_service` sources set `short_service`.
    pub short_service_reasons: u32,
    pub submissions: bool,
    pub deadline: Option<Instant>,
}

impl<'a> LiveNativeCompletionWait<'a> {
    /// Take the bounded retry when `on`, and record why.
    pub(crate) fn short_if(&mut self, on: bool, reason: u32) {
        if on {
            self.short_service = true;
            self.short_service_reasons |= reason;
        }
    }

    pub(super) fn observe_cursor(&mut self, flight: &'a cursor_fence::CursorFlight) {
        self.submissions = true;
        let deadline = flight.started + LIVE_PRODUCTION_CURSOR_FENCE_LIMIT;
        self.deadline = Some(self.deadline.map_or(deadline, |old| old.min(deadline)));
        if let Some(fd) = flight.descriptor() {
            self.descriptors.push(fd);
        } else {
            self.short_if(true, reason::SUBMISSION_WITHOUT_DESCRIPTOR);
        }
    }

    pub(crate) fn observe_fence(
        &mut self,
        fence: BorrowedFd<'a>,
        observed: crate::LibdrmNativeCompletionFenceStatus,
    ) {
        // A signalled sync_file stays readable even if retirement refused its
        // synthesized callback. Service it on the bounded fallback instead of
        // subscribing a permanently ready fd. Custody and watchdog stay intact.
        if observed == crate::LibdrmNativeCompletionFenceStatus::Signaled {
            self.short_if(true, reason::FENCE_SIGNALED);
        } else {
            self.descriptors.push(fence);
        }
    }

    pub(super) fn observe_group(
        &mut self,
        card: BorrowedFd<'a>,
        submissions: impl Iterator<Item = Instant>,
        pending_callbacks: bool,
    ) {
        let mut active = false;
        for started in submissions {
            active = true;
            let deadline = started + LIVE_PRODUCTION_PAGE_FLIP_HARD_STALL;
            self.deadline = Some(self.deadline.map_or(deadline, |old| old.min(deadline)));
        }
        self.submissions |= active;
        self.short_if(pending_callbacks, reason::POLLER_CALLBACKS);
        if active {
            // A mirror has several submitted heads but only one card reader.
            self.descriptors.push(card);
        }
    }
}

/// One borrowed card subscription, consumed after the owner's successful poll.
pub struct LiveNativeCardSubscription<'a> {
    fd: BorrowedFd<'a>,
    submission: LiveNativeQuietCard,
}

impl<'a> LiveNativeCardSubscription<'a> {
    pub(super) fn for_submission(
        fd: BorrowedFd<'a>,
        owner: u64,
        card: u64,
        heads: &[LiveProductionNativeHead],
        read_calls: usize,
        pending_callbacks: usize,
    ) -> Option<Self> {
        let [head] = heads else { return None };
        if !head.enabled
            || head.group != 0
            || head.submitted_at.is_none()
            || head.pending_callback.is_some()
            || pending_callbacks != 0
            || head.submissions == usize::MAX
            || read_calls == usize::MAX
        {
            return None;
        }
        Some(Self {
            fd,
            submission: LiveNativeQuietCard {
                owner,
                card,
                head: head.head,
                target_generation: head.target_generation,
                submission: head.submissions,
                read_calls,
            },
        })
    }

    /// Anything ready, including a fence or a descriptor error, gets normal service.
    pub fn observe(self, native: &[PollFd<'_>]) -> Option<LiveNativeQuietCard> {
        let first = native.first()?;
        (first.as_fd().as_raw_fd() == self.fd.as_raw_fd()
            && native.iter().all(|fd| fd.revents().is_empty()))
        .then_some(self.submission)
    }
}

/// One negative poll observation for one submitted request; never a retirement proof.
#[derive(Debug, PartialEq, Eq)]
pub struct LiveNativeQuietCard {
    owner: u64,
    card: u64,
    head: sophia_engine::RenderHeadId,
    target_generation: u64,
    submission: usize,
    read_calls: usize,
}

impl LiveNativeQuietCard {
    pub(super) fn still_quiet(self, current: Option<LiveNativeCardSubscription<'_>>) -> bool {
        current.is_some_and(|current| current.submission == self)
    }
}

impl LiveProductionNativeScanout {
    fn single_submitted_card(&self) -> Option<LiveNativeCardSubscription<'_>> {
        let [group] = self.groups.as_slice() else {
            return None;
        };
        if self.output_topology_preparation.is_some() {
            return None;
        }
        let session = &group.session;
        let card = session.card();
        LiveNativeCardSubscription::for_submission(
            card.as_fd(),
            self.retirement_owner_identity(),
            card.property_identity(),
            &self.heads,
            session.page_flip_poller_cumulative_diagnostics().read_calls,
            session.page_flip_poller_diagnostics().pending_callbacks,
        )
    }

    pub(crate) fn pump_native_after_wait(
        &mut self,
        quiet: Option<LiveNativeQuietCard>,
    ) -> Result<(), Box<dyn std::error::Error>> {
        if quiet.is_some_and(|quiet| quiet.still_quiet(self.single_submitted_card())) {
            return Ok(());
        }
        self.pump_native_completions()
    }

    /// Attach the owner wake to every exporter worker, once each, so a render
    /// result ends the owner's wait instead of its 1 ms fallback.
    pub fn attach_owner_wake(&self, notifier: &sophia_wake::Notifier) {
        for exporter in &self.exporters {
            exporter.attach_owner_wake(notifier);
        }
    }

    pub(crate) fn completion_wait(&self) -> LiveNativeCompletionWait<'_> {
        let mut wait = LiveNativeCompletionWait::default();
        if !self.output_topology_allows_frame_service() {
            // Topology drains have their own service deadline and ownership.
            wait.short_if(true, reason::TOPOLOGY_DRAIN);
            return wait;
        }
        wait.single_card = self.single_submitted_card();
        for (group, owner) in self.groups.iter().enumerate() {
            wait.observe_group(
                owner.session.card().as_fd(),
                self.heads
                    .iter()
                    .filter(|head| head.group == group && !head.left_out())
                    .filter_map(|head| head.submitted_at),
                owner
                    .session
                    .page_flip_poller_diagnostics()
                    .pending_callbacks
                    != 0,
            );
        }
        for head in &self.heads {
            if let Some(flight) = &head.cursor_flight {
                wait.observe_cursor(flight);
            }
            if let Some(fence) = head
                .scanout_custody
                .submitted()
                .and_then(crate::LiveRenderedPrimaryPlaneScanoutSubmission::completion_fence)
            {
                wait.observe_fence(fence, head.completion_fence_status);
            }
            wait.short_if(
                head.pending_callback.is_some(),
                reason::HEAD_PENDING_CALLBACK,
            );
            wait.short_if(head.pending_content.is_some(), reason::HEAD_PENDING_CONTENT);
            wait.short_if(
                head.rendering_content.is_some(),
                reason::HEAD_RENDERING_CONTENT,
            );
            wait.short_if(
                head.prepared_scanout.is_some(),
                reason::HEAD_PREPARED_SCANOUT,
            );
            wait.short_if(
                head.scanout_custody.cleanup_pending(),
                reason::HEAD_CLEANUP_PENDING,
            );
        }
        wait.short_if(!self.preview_failures.is_empty(), reason::PREVIEW_FAILURES);
        wait.short_if(
            !self.output_topology_cleanup.is_empty(),
            reason::TOPOLOGY_CLEANUP,
        );
        wait.short_if(
            self.logical_outputs
                .iter()
                .any(|output| self.deferred_mirror_generations.pending(output.id)),
            reason::DEFERRED_MIRROR,
        );
        wait.short_if(
            self.exporters
                .iter()
                .any(|exporter| exporter.pending_frame()),
            reason::EXPORTER_PENDING_FRAME,
        );
        wait.short_if(
            self.exporters
                .iter()
                .any(|exporter| exporter.worker_in_flight()),
            reason::EXPORTER_WORKER_IN_FLIGHT,
        );
        wait
    }

    pub(crate) fn completion_fence_observation(
        &self,
        output: OutputId,
    ) -> Option<crate::LibdrmNativeCompletionFenceStatus> {
        self.primary_head_index(output)
            .map(|index| self.heads[index].completion_fence_status)
    }

    /// Successful reader drains and out-fence retirements, for wake attribution.
    /// This is not presentation permission or a count of displayed frames.
    pub fn completion_progress(&self) -> (u64, u64) {
        let reads = self.groups.iter().fold(0_u64, |sum, group| {
            let d = group.session.page_flip_poller_cumulative_diagnostics();
            sum.saturating_add(
                d.read_calls
                    .saturating_sub(d.would_block_reads)
                    .saturating_sub(d.read_failures) as u64,
            )
        });
        let progress = self.heads.iter().fold(reads, |sum, head| {
            sum.saturating_add(head.out_fence_retirements as u64)
        });
        (self.retirement_owner_identity(), progress)
    }
}
