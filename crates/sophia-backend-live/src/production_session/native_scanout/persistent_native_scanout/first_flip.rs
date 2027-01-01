//! The first flip after a modeset on a screen that borrows its renderer.

use super::*;

/// What is known of a head's first flip on its current target.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum LiveHeadFirstFlip {
    #[default]
    Owed,
    /// The target generation whose flip was accepted last.
    Accepted(u64),
    /// Still busy after every repeat. The head draws nothing more.
    Refused,
    /// Refused, and the session goes on without it.
    LeftOut,
}

/// A screen that borrows its renderer never took its first flip. The other
/// screens had no part in it, so a session may go on without this one.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LiveBorrowedFlipRefusal {
    pub head: RenderHeadId,
}

impl std::fmt::Display for LiveBorrowedFlipRefusal {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "the first flip of head {}, a screen without its own GPU, stayed busy",
            self.head.raw()
        )
    }
}

impl std::error::Error for LiveBorrowedFlipRefusal {}

impl LiveProductionNativeHead {
    /// Whether the next frame is the first flip after this target's modeset.
    pub(crate) fn owes_first_flip(&self) -> bool {
        self.initial_modeset_submission.is_some()
            && !self.first_flip_refused()
            && self.first_flip != LiveHeadFirstFlip::Accepted(self.target_generation)
    }

    pub(crate) fn first_flip_refused(&self) -> bool {
        matches!(
            self.first_flip,
            LiveHeadFirstFlip::Refused | LiveHeadFirstFlip::LeftOut
        )
    }

    /// Drops the refused frame and draws nothing more. The report says deferred,
    /// not failed: a failed one would end the session for the other screens too.
    pub(crate) fn refuse_first_flip(
        &mut self,
        worker_was_in_flight: bool,
        status: &mut crate::LiveTrackedRenderedPrimaryPlaneScanoutSubmitStatus,
    ) {
        self.take_failed_content(worker_was_in_flight);
        self.first_flip = LiveHeadFirstFlip::Refused;
        *status = crate::LiveTrackedRenderedPrimaryPlaneScanoutSubmitStatus::ScanoutExportPending;
    }
}

impl LiveProductionNativeScanout {
    /// A screen whose refused first flip nobody has answered yet.
    pub fn borrowed_flip_refusal(&self) -> Option<LiveBorrowedFlipRefusal> {
        self.heads
            .iter()
            .find(|head| head.first_flip == LiveHeadFirstFlip::Refused)
            .map(|head| LiveBorrowedFlipRefusal { head: head.head })
    }

    /// The session goes on without this screen, which is not named again.
    pub fn go_on_without_refused_flip(&mut self, refused: LiveBorrowedFlipRefusal) {
        for head in &mut self.heads {
            if head.head == refused.head && head.first_flip == LiveHeadFirstFlip::Refused {
                head.first_flip = LiveHeadFirstFlip::LeftOut;
            }
        }
    }
}

/// Only a borrowed screen that is still busy after the repeats. Every other
/// failure keeps its status, and so its answer.
pub(crate) fn first_flip_was_refused(
    status: crate::LiveTrackedRenderedPrimaryPlaneScanoutSubmitStatus,
    busy: Option<crate::BusyFirstFlip>,
) -> bool {
    status == crate::LiveTrackedRenderedPrimaryPlaneScanoutSubmitStatus::PrimaryPlaneSubmitFailed
        && busy.is_some_and(|busy| busy.end == crate::BusyFirstFlipEnd::StillBusy)
}

#[path = "../../../../tests/support/borrowed_first_flip.rs"]
mod tests;
