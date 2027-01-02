#![cfg(test)]
use super::*;
use sophia_renderer_live::{
    LiveRendererScanoutBufferExportDetail as Detail, LiveScanoutAttempt, LiveScanoutAttemptStage,
};

fn attempts() -> LiveScanoutAttempts {
    let attempt = |stage, detail, errno| LiveScanoutAttempt {
        stage,
        detail,
        errno,
        request: None,
    };
    LiveScanoutAttempts {
        refused: vec![
            attempt(
                LiveScanoutAttemptStage::CpuBuffer,
                Detail::GbmSurfaceUnavailable,
                Some(38),
            ),
            attempt(
                LiveScanoutAttemptStage::Target,
                Detail::EglSurfaceUnavailable,
                None,
            ),
        ],
        dropped: 1,
    }
}

fn exported() -> WorkerOutcome {
    use super::super::{
        LiveRendererFrameSlotAcquire, LiveRendererFrameSlotPool, LiveRendererWorkerLeaseId,
    };
    let LiveRendererFrameSlotAcquire::Acquired(slot_token) =
        LiveRendererFrameSlotPool::new().try_acquire()
    else {
        panic!("a new pool has a free slot");
    };
    WorkerOutcome::Exported {
        capture: None,
        descriptor:
            sophia_renderer_live::LiveRendererScanoutBufferDescriptor::for_imported_dma_buf_planes(
                sophia_protocol::Size {
                    width: 1,
                    height: 1,
                },
                sophia_protocol::DRM_FORMAT_XRGB8888,
                1,
                [4, 0, 0, 0],
                [0; 4],
                Some(0),
            ),
        lease_id: LiveRendererWorkerLeaseId(1),
        slot_token,
        files: None,
    }
}

#[test]
fn a_failed_frame_reports_each_attempt_in_order() {
    let failed = WorkerOutcome::Failed(Detail::GbmSurfaceUnavailable);
    assert_eq!(
        AttemptReports::default().records(&failed, &attempts(), 2, 7, "cpu"),
        [
            "sophia_renderer_worker schema=3 status=attempt_refused output=2 request=7 frame=cpu attempt=1 attempts=3 stage=CpuBuffer detail=GbmSurfaceUnavailable errno=38",
            "sophia_renderer_worker schema=3 status=attempt_refused output=2 request=7 frame=cpu attempt=2 attempts=3 stage=Target detail=EglSurfaceUnavailable",
        ]
    );
}

#[test]
fn a_frame_that_another_attempt_made_good_reports_nothing() {
    let mut reports = AttemptReports::default();
    assert!(
        reports
            .records(&exported(), &attempts(), 2, 7, "cpu")
            .is_empty()
    );
}

#[test]
fn a_renderer_that_keeps_failing_stops_repeating_until_it_recovers() {
    let failed = WorkerOutcome::Failed(Detail::GbmSurfaceUnavailable);
    let mut reports = AttemptReports::default();
    let mut counts = Vec::new();
    for _ in 0..4 {
        counts.push(reports.records(&failed, &attempts(), 2, 7, "cpu").len());
    }
    assert_eq!(counts, [2, 2, 0, 0]);
    reports.records(&exported(), &attempts(), 2, 8, "cpu");
    assert_eq!(reports.records(&failed, &attempts(), 2, 9, "cpu").len(), 2);
}
