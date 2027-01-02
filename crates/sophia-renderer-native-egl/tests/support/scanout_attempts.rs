#![cfg(test)]
use super::super::rendered_scanout_candidates;
use super::*;

fn refused_by_gbm(errno: i32) -> Detail {
    refused_allocation(&std::io::Error::from_raw_os_error(errno))
}

#[test]
fn every_refused_candidate_keeps_its_own_stage_request_and_errno() {
    take_native_scanout_attempts();
    let candidates = rendered_scanout_candidates(&[gbm::Modifier::Linear], None);
    let requests = candidates
        .iter()
        .map(NativeScanoutRequest::of)
        .collect::<Vec<_>>();
    note_refusal(
        NativeScanoutAttemptStage::Target,
        refused_by_gbm(38),
        Some(requests[0]),
    );
    note_refusal(
        NativeScanoutAttemptStage::Target,
        Detail::EglSurfaceUnavailable,
        Some(requests[2]),
    );
    note_refusal(
        NativeScanoutAttemptStage::Draw,
        Detail::EglSwapBuffersFailed,
        Some(requests[3]),
    );
    let taken = take_native_scanout_attempts();
    assert_eq!(taken.dropped, 0);
    assert_eq!(
        taken
            .refused
            .iter()
            .map(|attempt| (attempt.stage, attempt.detail, attempt.errno))
            .collect::<Vec<_>>(),
        [
            (
                NativeScanoutAttemptStage::Target,
                Detail::GbmSurfaceUnavailable,
                Some(38)
            ),
            (
                NativeScanoutAttemptStage::Target,
                Detail::EglSurfaceUnavailable,
                None
            ),
            (
                NativeScanoutAttemptStage::Draw,
                Detail::EglSwapBuffersFailed,
                None
            ),
        ]
    );
    let linear = gbm::BufferObjectFlags::LINEAR.bits();
    let asked = |index: usize| taken.refused[index].request.expect("a candidate's request");
    assert_eq!(asked(0).modifiers, NativeScanoutModifierMode::Linear);
    assert_eq!(asked(1).modifiers, NativeScanoutModifierMode::Unstated);
    assert_ne!(asked(1).usage & linear, 0);
    assert_eq!(asked(2).modifiers, NativeScanoutModifierMode::Unstated);
    assert_eq!(asked(2).usage & linear, 0);
    assert_eq!(take_native_scanout_attempts(), Default::default());
}

#[test]
fn an_errno_never_reaches_a_later_or_unrelated_refusal() {
    take_native_scanout_attempts();
    let _ = refused_by_gbm(22);
    note_refusal(NativeScanoutAttemptStage::Draw, Detail::GlSmokeFailed, None);
    note_refusal(
        NativeScanoutAttemptStage::ImageBridge,
        Detail::GbmSurfaceUnavailable,
        None,
    );
    let _ = refused_by_gbm(22);
    take_native_scanout_attempts();
    note_refusal(
        NativeScanoutAttemptStage::CaptureTarget,
        refused_allocation(&std::io::Error::other("no errno")),
        None,
    );
    note_refusal(
        NativeScanoutAttemptStage::CaptureTarget,
        refused_by_gbm(0),
        None,
    );
    let taken = take_native_scanout_attempts();
    assert_eq!(taken.refused.len(), 2);
    assert!(taken.refused.iter().all(|attempt| attempt.errno.is_none()));
}

#[test]
fn a_renderer_that_nobody_reads_keeps_a_bounded_record() {
    take_native_scanout_attempts();
    for _ in 0..CAPACITY + 3 {
        note_refusal(
            NativeScanoutAttemptStage::Config,
            Detail::EglConfigUnavailable,
            None,
        );
    }
    let taken = take_native_scanout_attempts();
    assert_eq!((taken.refused.len(), taken.dropped), (CAPACITY, 3));
}

#[test]
fn a_layout_list_is_not_reported_as_linear() {
    let usage = gbm::BufferObjectFlags::RENDERING;
    let mode = |modifiers: &[gbm::Modifier]| {
        NativeScanoutRequest::new(gbm::Format::Argb8888, modifiers, usage).modifiers
    };
    let tiled = gbm::Modifier::from(0x0200_0000_0040_1b03);
    assert_eq!(mode(&[tiled]), NativeScanoutModifierMode::Listed);
    assert_eq!(
        mode(&[gbm::Modifier::Linear, tiled]),
        NativeScanoutModifierMode::Listed
    );
}
