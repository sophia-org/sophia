use sophia_renderer_live::{
    LiveRendererScanoutBufferExportDetail as Detail, LiveScanoutRefusal,
    LiveScanoutRefusalReason as Reason,
};
use sophia_session::diagnostics::reduced_record;

#[test]
fn the_ordinary_log_keeps_every_field_of_a_refusal() {
    let mut import = LiveScanoutRefusal::new(Reason::BufferImportFailed, Some(95));
    let line = "sophia_live_scanout_prepare schema=1 status=refused output=4294967298 head=2 stage=Import reason=BufferImportFailed errno=95";
    assert_eq!(import.record(4294967298, 2), line);
    assert_eq!(reduced_record(line).as_deref(), Some(line));
    import.errno = Some(-1);
    assert!(!import.record(1, 2).contains("errno"));

    for (refusal, stage) in [
        (
            LiveScanoutRefusal::new(Reason::DonorNotLinear, None),
            "DonorFrame",
        ),
        (
            LiveScanoutRefusal::new(Reason::ModeRefused, Some(22)),
            "ModeBlob",
        ),
        (
            LiveScanoutRefusal::new(Reason::FramebufferCreateFailed, Some(22)),
            "Framebuffer",
        ),
        (
            LiveScanoutRefusal {
                reason: Reason::RendererExportFailed,
                detail: Some(Detail::EglSwapBuffersFailed),
                errno: None,
            },
            "Renderer",
        ),
    ] {
        let record = refusal.record(u64::MAX, u64::MAX);
        assert!(record.contains(&format!(" stage={stage} ")), "{record}");
        assert_eq!(reduced_record(&record).as_deref(), Some(record.as_str()));
    }
}

#[test]
fn anything_else_is_dropped() {
    let base = "sophia_live_scanout_prepare schema=1 status=refused output=1 head=2";
    for record in [
        base.to_owned(),
        format!("{base} reason=Private"),
        format!("{base} reason=import"),
        "sophia_live_scanout_prepare schema=2 status=refused reason=InvalidSize".to_owned(),
        "sophia_live_scanout_prepare schema=1 status=ready reason=InvalidSize".to_owned(),
    ] {
        assert_eq!(reduced_record(&record), None, "{record}");
    }
    // Private text, a wrong stage and another step's detail do not pass.
    assert_eq!(
        reduced_record(
            "sophia_live_scanout_prepare schema=1 status=refused output=DVI-I-1 head=2 stage=/secret reason=InvalidBuffer detail=EglSwapBuffersFailed errno=EINVAL path=/secret"
        )
        .as_deref(),
        Some(
            "sophia_live_scanout_prepare schema=1 status=refused head=2 stage=Buffer reason=InvalidBuffer"
        )
    );
}
