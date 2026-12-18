#[cfg(feature = "libdrm-events")]
use super::*;
#[cfg(feature = "libdrm-events")]
use crate::prelude::*;

#[cfg(feature = "libdrm-events")]
pub fn retire_rendered_primary_plane_scanout_after_page_flip<D, Owner>(
    device: &D,
    submission: LiveRenderedPrimaryPlaneScanoutSubmission<Owner>,
    callback: &LivePageFlipCallbackReport,
) -> LiveRenderedPrimaryPlaneScanoutRetireResult<Owner>
where
    D: LibdrmNativePrimaryPlaneResourceDevice,
{
    let waiting_for_newer_page_flip = callback.decision == LivePageFlipCallbackDecision::Accepted
        && submission
            .submitted_after_page_flip_serial
            .is_some_and(|baseline| match callback.event.frame_serial {
                Some(serial) => serial <= baseline,
                None => true,
            });
    if waiting_for_newer_page_flip {
        return LiveRenderedPrimaryPlaneScanoutRetireResult {
            status: LibdrmNativePrimaryPlaneScanoutRetireStatus::WaitingForAcceptedPageFlip,
            destroy: None,
            layout_witness: None,
            submission: Some(submission),
            cleanup: None,
        };
    }

    let LiveRenderedPrimaryPlaneScanoutSubmission {
        scanout_buffer,
        correlation,
        primary_plane,
        submitted_after_page_flip_serial,
        layout_witness,
    } = submission;
    let retired =
        retire_native_primary_plane_scanout_after_page_flip(device, primary_plane, callback);

    if let Some(primary_plane) = retired.submission {
        return LiveRenderedPrimaryPlaneScanoutRetireResult {
            status: retired.status,
            destroy: retired.destroy,
            layout_witness: None,
            submission: Some(LiveRenderedPrimaryPlaneScanoutSubmission {
                scanout_buffer,
                correlation,
                primary_plane,
                submitted_after_page_flip_serial,
                layout_witness,
            }),
            cleanup: None,
        };
    }

    if let Some(primary_plane) = retired.cleanup {
        return LiveRenderedPrimaryPlaneScanoutRetireResult {
            status: retired.status,
            destroy: retired.destroy,
            layout_witness,
            submission: None,
            cleanup: Some(LiveRenderedPrimaryPlaneScanoutCleanup {
                scanout_buffer,
                correlation,
                primary_plane,
            }),
        };
    }

    LiveRenderedPrimaryPlaneScanoutRetireResult {
        status: retired.status,
        destroy: retired.destroy,
        layout_witness,
        submission: None,
        cleanup: None,
    }
}

#[cfg(feature = "libdrm-events")]
#[derive(Debug)]
pub struct LiveRenderedPrimaryPlaneScanoutCleanupResult<Owner> {
    pub destroy: LibdrmNativePrimaryPlaneResourceDestroyStatus,
    pub cleanup: Option<LiveRenderedPrimaryPlaneScanoutCleanup<Owner>>,
}

#[cfg(feature = "libdrm-events")]
pub(super) fn retire_persistent_submission<D, Owner>(
    device: &D,
    submission: LiveRenderedPrimaryPlaneScanoutSubmission<Owner>,
) -> LiveRenderedPrimaryPlaneScanoutCleanupResult<Owner>
where
    D: LibdrmNativePrimaryPlaneResourceDevice,
{
    // from_bundle leaves the pool's framebuffer out of the removal list.
    #[cfg(feature = "experimental-sustained-panel")]
    if submission.primary_plane.resources.borrowed
        && let Some(id) = submission.correlation.and_then(|c| c.native)
    {
        tracing::debug!(
            target: "sophia_retirement",
            "sophia_scanout_borrow schema=1 output={} head={} target_generation={} native_owner={} native_frame={} framebuffer={}",
            id.output().raw(), id.head().raw(), id.target_generation(), id.owner(), id.frame(),
            u32::from(submission.primary_plane.resources.framebuffer),
        );
    }
    let cleanup = LiveRenderedPrimaryPlaneScanoutCleanup {
        scanout_buffer: submission.scanout_buffer,
        correlation: submission.correlation,
        primary_plane: LibdrmNativePrimaryPlaneResourceCleanup::from_bundle(
            submission.primary_plane.resources,
        ),
    };
    cleanup_rendered_scanout(device, cleanup, false)
}

#[cfg(feature = "libdrm-events")]
pub fn retry_rendered_primary_plane_scanout_cleanup<D, Owner>(
    device: &D,
    cleanup: LiveRenderedPrimaryPlaneScanoutCleanup<Owner>,
) -> LiveRenderedPrimaryPlaneScanoutCleanupResult<Owner>
where
    D: LibdrmNativePrimaryPlaneResourceDevice,
{
    cleanup_rendered_scanout(device, cleanup, true)
}

#[cfg(feature = "libdrm-events")]
fn cleanup_rendered_scanout<D: LibdrmNativePrimaryPlaneResourceDevice, Owner>(
    device: &D,
    cleanup: LiveRenderedPrimaryPlaneScanoutCleanup<Owner>,
    retry: bool,
) -> LiveRenderedPrimaryPlaneScanoutCleanupResult<Owner> {
    let correlation = cleanup.correlation;
    let owner = cleanup.scanout_buffer;
    let report = cleanup.primary_plane.retry(device);
    let remaining = report
        .cleanup
        .map(|primary_plane| LiveRenderedPrimaryPlaneScanoutCleanup {
            scanout_buffer: owner,
            correlation,
            primary_plane,
        });

    if let Some(id) = correlation.and_then(|c| c.native) {
        // Borrowed buffers and retries after successful RmFB have no handle to remove.
        let fb = cleanup.primary_plane.pending_framebuffer();
        let rmfb = if fb.is_none() {
            "skipped"
        } else if report
            .cleanup
            .and_then(|c| c.pending_framebuffer())
            .is_some()
        {
            "failed"
        } else {
            "removed"
        };
        tracing::debug!(
            target: "sophia_retirement",
            "sophia_scanout_retirement schema=1 output={} head={} target_generation={} native_owner={} native_frame={} retry={retry} framebuffer={} rmfb={rmfb} destroy={:?} released={}",
            id.output().raw(), id.head().raw(), id.target_generation(), id.owner(), id.frame(),
            fb.unwrap_or(0), report.status, remaining.is_none(),
        );
    }

    LiveRenderedPrimaryPlaneScanoutCleanupResult {
        destroy: report.status,
        cleanup: remaining,
    }
}
