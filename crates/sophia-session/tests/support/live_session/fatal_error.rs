use super::*;
use crate::diagnostics::{SessionFailurePhase, failure_code, session_failure_record};

#[test]
fn runtime_fatal_cleanup_preserves_the_engine_error_after_clean_drain() {
    let original = "engine backend tick failed: invalid surface ID";
    let evidence = SessionFatalCleanupEvidence {
        frontend_intake_stopped: true,
        native_heads_in_flight_before: 1,
        native_cleanup_required: true,
        native_suspend_attempted: true,
        native_suspend_reported: true,
        native_drained: true,
        abandoned_scanouts: 0,
        renderer_images_cleared: true,
        presentations_shutdown: true,
    };

    assert!(evidence.clean());
    assert_eq!(
        settle_session_fatal_error(original, "unclassified", evidence, &[]).text,
        original
    );
}

/// The owner loop keeps only an error's text over the cleanup, and the last
/// record is made from what the cleanup returns.
#[test]
fn a_settled_error_keeps_the_code_of_the_original() {
    use crate::diagnostics::SessionCompletionFailure;
    let clean = SessionFatalCleanupEvidence {
        frontend_intake_stopped: true,
        presentations_shutdown: true,
        ..Default::default()
    };
    assert!(clean.clean());
    let stalled = sophia_backend_live::LivePageFlipHardStall {
        head: sophia_engine::RenderHeadId::from_raw(1),
        retirements: 8,
    };
    let late = sophia_backend_live::LiveFirstPictureTimeout {
        heads: vec![sophia_engine::RenderHeadId::from_raw(1)],
        limit: std::time::Duration::from_secs(10),
        cleanup: Some("renderer abort failed: still at work".to_owned()),
    };
    let renderer = sophia_renderer_live::LiveRendererScanoutBufferExportDetail::WorkerStalled;
    let originals: [(Box<dyn std::error::Error>, &str); 6] = [
        (stalled.into(), "page_flip_hard_stall"),
        (late.into(), "first_picture_timeout"),
        (renderer.into(), "renderer_worker_stalled"),
        (
            SessionCompletionFailure::NoCommittedLayout.into(),
            "completion_no_committed_layout",
        ),
        (
            "native completion descriptor failed".into(),
            "native_completion_descriptor_failed",
        ),
        ("private client text".into(), "unclassified"),
    ];
    for (original, code) in originals {
        let text = original.to_string();
        for failures in [vec![], vec!["presentation shutdown failed".to_owned()]] {
            let settled: Box<dyn std::error::Error> = settle_session_fatal_error(
                &text,
                failure_code(original.as_ref()),
                clean,
                &failures,
            )
            .into();
            assert!(settled.to_string().starts_with(&text));
            assert_eq!(
                session_failure_record(SessionFailurePhase::Authority, settled.as_ref()),
                format!(
                    "sophia_session_failure schema=1 status=failed phase=authority failure_code={code}"
                )
            );
        }
    }
}
