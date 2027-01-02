#![cfg(test)]

use super::*;
use crate::{BusyFirstFlip, BusyFirstFlipEnd};

fn head() -> LiveProductionNativeHead {
    native_head_fixture::head(
        1,
        1,
        crate::LibdrmNativePlaneFormatCapabilities::parse(201, 0, &[]),
    )
}

#[test]
fn every_modeset_owes_one_first_flip() {
    let mut head = head();
    assert!(!head.owes_first_flip(), "no modeset yet");
    head.initial_modeset_submission = Some(1);
    assert!(head.owes_first_flip());
    head.first_flip = LiveHeadFirstFlip::Accepted(head.target_generation);
    assert!(!head.owes_first_flip());
    head.target_generation += 1;
    assert!(head.owes_first_flip(), "a new target is a new modeset");
}

#[test]
fn a_refused_head_owes_nothing_more_even_on_a_new_target() {
    for refused in [LiveHeadFirstFlip::Refused, LiveHeadFirstFlip::LeftOut] {
        let mut head = head();
        head.initial_modeset_submission = Some(1);
        head.first_flip = refused;
        assert!(head.first_flip_refused() && !head.owes_first_flip());
        head.target_generation += 1;
        assert!(head.first_flip_refused() && !head.owes_first_flip());
    }
    assert!(!head().first_flip_refused());
}

#[test]
fn only_a_flip_that_stayed_busy_is_refused() {
    use crate::LiveTrackedRenderedPrimaryPlaneScanoutSubmitStatus as Status;
    let busy = |end| {
        Some(BusyFirstFlip {
            retries: 7,
            waited: Duration::from_millis(111),
            end,
        })
    };
    let failed = Status::PrimaryPlaneSubmitFailed;
    assert!(first_flip_was_refused(
        failed,
        busy(BusyFirstFlipEnd::StillBusy)
    ));
    assert!(!first_flip_was_refused(failed, None), "any other screen");
    for end in [BusyFirstFlipEnd::Failed, BusyFirstFlipEnd::Accepted] {
        assert!(!first_flip_was_refused(failed, busy(end)), "{end:?}");
    }
    for status in [
        Status::SubmittedWaitingForPageFlip,
        Status::ScanoutExportFailed,
        Status::ScanoutExportPending,
    ] {
        assert!(!first_flip_was_refused(
            status,
            busy(BusyFirstFlipEnd::StillBusy)
        ));
    }
}

#[test]
fn a_refused_flip_drops_its_frame_and_is_reported_as_deferred() {
    use crate::LiveTrackedRenderedPrimaryPlaneScanoutSubmitStatus as Status;
    let content = LiveProductionScanoutContent::RetainedMixed {
        frame: LiveProductionNativeFrameId::from_raw(3),
        requires_retirement: true,
        logical_content_checksum: Some(3),
        nonzero_rgb_pixels: 1,
    };
    for worker in [false, true] {
        let mut head = head();
        head.initial_modeset_submission = Some(1);
        *(if worker {
            &mut head.rendering_content
        } else {
            &mut head.pending_content
        }) = Some(content);
        let mut status = Status::PrimaryPlaneSubmitFailed;
        head.refuse_first_flip(worker, &mut status);
        assert_eq!(status, Status::ScanoutExportPending);
        assert!(head.pending_content.is_none() && head.rendering_content.is_none());
        assert_eq!(head.first_flip, LiveHeadFirstFlip::Refused);
    }
}
