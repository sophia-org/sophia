//! The renderer may be unable to use one client's image. That client's Present
//! is skipped and the frame is drawn without it; nothing else changes.
use super::*;
use crate::production_visual_runtime::native::check_frame_service_submission;
use crate::{
    LivePreviewFrameFailure, LiveRendererScanoutBufferExportDetail as Detail,
    LiveTrackedRenderedPrimaryPlaneScanoutSubmitStatus as Status,
};

const REFUSED: Option<Detail> = Some(Detail::ClientImageRefused);

/// Queues the application's Present at this place and lets the driver admit it.
fn admit_at(scene: &mut PresentScene, id: u64, place: Rect) -> TransactionId {
    let handle = BufferHandle::from_raw(id);
    let transaction = TransactionId::from_raw(id);
    let resources = scene.runtime.presentation_feedback.resources_mut();
    resources
        .register_source(
            present_descriptor(handle),
            vec![std::os::fd::OwnedFd::from(
                std::fs::File::open("/dev/null").unwrap(),
            )],
        )
        .unwrap();
    let mut group = present_group(transaction, scene.application, handle);
    group.transactions[0].target_geometry = place;
    group.transactions[0].previous_committed_generation =
        committed(scene, scene.application).map_or(0, |(_, generation)| generation);
    scene
        .runtime
        .present_scheduler
        .enqueue_group(
            &group,
            &[],
            scene.runtime.presentation_feedback.resources_mut(),
            Instant::now(),
        )
        .unwrap();
    let candidate = scene
        .runtime
        .present_scheduler
        .front()
        .unwrap()
        .candidate
        .key();
    scene
        .runtime
        .surface_content_stream
        .begin(candidate)
        .unwrap();
    drive(scene);
    transaction
}

fn drive(scene: &mut PresentScene) {
    scene
        .runtime
        .drive_gpu_presentation_on_target(&scene.scene, Some(&mut scene.target))
        .unwrap();
}

fn refuse(scene: &mut PresentScene, output: OutputId) {
    fail(scene, output, Detail::ClientImageRefused, None);
}

/// This output's installed frame fails in the renderer. The native target
/// classifies its failed head through the same function.
fn fail(
    scene: &mut PresentScene,
    output: OutputId,
    detail: Detail,
    preview: Option<(LiveProductionNativeFrameId, SurfaceId)>,
) {
    scene.target.install(output).unwrap();
    let head = scene.target.outputs[&output][0];
    let content = scene.target.heads[head].content.unwrap();
    let preview = preview.map(|(frame, source)| {
        assert_eq!(frame, content.frame());
        LivePreviewFrameFailure::test_failure(output, frame, 41, 1, source)
    });
    let failure =
        LivePreviewFrameFailure::for_frame(preview, output, content, Some(detail)).unwrap();
    check_frame_service_submission(Status::ScanoutExportFailed, Some(detail), true).unwrap();
    scene.target.preview_failures.insert(output, failure);
    scene.target.recovering.insert(output);
}

fn recover(scene: &mut PresentScene) {
    scene
        .runtime
        .recover_policy_preview_frames(&scene.scene, &mut scene.target)
        .unwrap();
}

/// Queues the owed repaint and puts it on both heads. Whether any of its
/// layers is a client's own image.
fn repaint(scene: &mut PresentScene, output: OutputId) -> bool {
    scene
        .runtime
        .service_ordinary_repaints(&scene.scene, &mut scene.target)
        .unwrap();
    scene.target.install(output).unwrap();
    let names_client_image = scene.target.outputs[&output].iter().any(|index| {
        let Some(crate::PendingRenderedFrame::Mixed(frame, _)) =
            &scene.target.heads[*index].pending
        else {
            panic!("a repaint is a composed frame");
        };
        frame.layers.iter().any(|layer| {
            matches!(
                layer,
                sophia_renderer_live::LiveOwnedMixedCompositionLayer::DmaBuf { .. }
            )
        })
    });
    scene.target.prepare(output);
    names_client_image
}

fn flip_on(scene: &mut PresentScene, output: OutputId) -> Option<LiveProductionRetiredPresent> {
    let mut retired = None;
    for head in [1, 0] {
        scene.target.completion_inputs.push_back((output, head));
        retired = scene
            .runtime
            .retire_native_output_on_target(&mut scene.target, output, false)
            .unwrap()
            .or(retired);
    }
    retired
}

/// Tells the runtime that the output's installed Present frame was submitted.
fn settle_submitted(scene: &mut PresentScene, output: OutputId) {
    let content = NativePresentTarget::submitted_content(&scene.target, output).unwrap();
    let expected = scene
        .runtime
        .present_scheduler
        .unsubmitted_frame(output)
        .zip(scene.runtime.present_scheduler.in_flight_transaction());
    scene
        .runtime
        .settle_submission_ownership(&mut scene.target, output, content, expected)
        .unwrap();
}

fn assert_skipped_once(scene: &mut PresentScene, transaction: TransactionId) {
    let mut feedback = Vec::new();
    scene
        .runtime
        .drain_present_feedback_into(&mut feedback)
        .unwrap();
    assert_eq!(feedback.len(), 1, "one Present is answered once");
    assert!(
        matches!(
            feedback[0].feedback[..],
            [
                LivePresentProtocolFeedback::Complete {
                    transaction: completed,
                    disposition: LivePresentBufferDisposition::Skipped,
                    ..
                },
                LivePresentProtocolFeedback::Idle { transaction: idle },
            ] if completed == transaction && idle == transaction
        ),
        "the client learns that its picture was skipped and may use its buffer"
    );
}

fn assert_nothing_held(scene: &PresentScene) {
    assert!(!scene.runtime.present_scheduler.has_in_flight());
    assert_eq!(scene.runtime.surface_content_stream.active_len(), 0);
    assert!(scene.target.images.is_empty());
    assert!(scene.target.preview_failures.is_empty());
    let resources = scene.runtime.presentation_feedback.resources();
    assert_eq!(resources.presentation_count(), 0);
}

#[test]
fn one_unusable_picture_is_dropped_and_the_next_one_is_shown() {
    let mut scene = settled_windows(&[outputs()[0]]);
    scene.runtime.retained_projection_pending = false;
    let output = scene.output;
    let before = scene.runtime.committed_surfaces().to_vec();
    let refused = admit_at(&mut scene, 900, rect(0, 0, 16, 16));
    refuse(&mut scene, output);
    recover(&mut scene);
    assert_skipped_once(&mut scene, refused);
    assert_nothing_held(&scene);
    assert_eq!(scene.runtime.committed_surfaces(), before);
    assert!(!repaint(&mut scene, output), "drawn without the picture");
    assert!(flip_on(&mut scene, output).is_none());

    let shown = admit_at(&mut scene, 901, rect(0, 0, 16, 16));
    scene.target.install(output).unwrap();
    scene.target.prepare(output);
    settle_submitted(&mut scene, output);
    let retired = flip_on(&mut scene, output).expect("a usable picture is shown");
    assert_eq!(retired.transaction, shown);
    let application = scene.application;
    assert_eq!(committed(&scene, application).unwrap().1, 2);
}

#[test]
fn a_first_picture_that_is_unusable_leaves_its_window_without_one() {
    let mut scene = settled_windows(&[outputs()[0]]);
    let output = scene.output;
    let neighbours = scene.runtime.committed_surfaces().to_vec();
    scene.application = SurfaceId::new(9, 1);
    scene.runtime.presentation_order.push(scene.application);
    scene
        .runtime
        .surface_outputs
        .insert(scene.application, output);
    let refused = admit_at(&mut scene, 900, rect(20, 0, 16, 16));
    refuse(&mut scene, output);
    recover(&mut scene);
    assert_skipped_once(&mut scene, refused);
    assert_nothing_held(&scene);
    assert_eq!(scene.runtime.committed_surfaces(), neighbours);
    assert!(!repaint(&mut scene, output));
}

/// A Present across both outputs, admitted on each.
fn spanning() -> (PresentScene, [OutputId; 2], TransactionId) {
    let all = outputs();
    let mut scene = settled_windows(&all);
    scene.runtime.retained_projection_pending = false;
    scene.runtime.surface_outputs.remove(&scene.application);
    scene
        .runtime
        .geometry_routed_surfaces
        .insert(scene.application);
    let transaction = admit_at(&mut scene, 900, rect(56, 0, 16, 16));
    let both = all.map(|output| output.id);
    for output in both {
        assert!(
            scene
                .runtime
                .present_scheduler
                .in_flight_frame(output)
                .is_some()
        );
    }
    (scene, both, transaction)
}

#[test]
fn both_outputs_of_one_frame_drop_the_picture_once() {
    let (mut scene, both, transaction) = spanning();
    let before = scene.runtime.committed_surfaces().to_vec();
    for output in both {
        refuse(&mut scene, output);
    }
    recover(&mut scene);
    assert_skipped_once(&mut scene, transaction);
    assert_nothing_held(&scene);
    assert_eq!(scene.runtime.committed_surfaces(), before);
    assert_eq!(
        scene.runtime.ordinary_repaints_pending,
        BTreeSet::from(both)
    );
}

/// The other output may have shown the picture already, or show it after the
/// drop. Either flip settles as a superseded frame and commits nothing.
#[test]
fn an_output_that_could_use_the_picture_settles_without_it() {
    for submitted_first in [true, false] {
        let (mut scene, [good, bad], transaction) = spanning();
        let before = scene.runtime.committed_surfaces().to_vec();
        scene.target.install(good).unwrap();
        if submitted_first {
            scene.target.prepare(good);
            settle_submitted(&mut scene, good);
        }
        refuse(&mut scene, bad);
        recover(&mut scene);
        assert_skipped_once(&mut scene, transaction);
        assert!(!scene.runtime.present_scheduler.has_in_flight());
        assert!(scene.target.images.is_empty(), "no copy is kept");
        if !submitted_first {
            scene.target.prepare(good);
            settle_submitted(&mut scene, good);
        }
        assert!(flip_on(&mut scene, good).is_none());
        assert_eq!(scene.runtime.committed_surfaces(), before);
        let mut feedback = Vec::new();
        scene
            .runtime
            .drain_present_feedback_into(&mut feedback)
            .unwrap();
        assert!(feedback.is_empty(), "submitted first: {submitted_first}");
    }
}

#[test]
fn a_lock_covers_the_frame_that_follows_a_dropped_picture() {
    let mut scene = settled_windows(&[outputs()[0]]);
    let output = scene.output;
    let refused = admit_at(&mut scene, 900, rect(0, 0, 16, 16));
    let cover = sophia_engine::SessionLockCover::fill(
        sophia_engine::SessionLockEpoch::from_raw(3).unwrap(),
        sophia_engine::CompositorRgb8 {
            red: 1,
            green: 2,
            blue: 3,
        },
    );
    scene
        .runtime
        .set_session_lock_on(Some(cover), &scene.scene, Some(&mut scene.target))
        .unwrap();
    refuse(&mut scene, output);
    recover(&mut scene);
    assert_skipped_once(&mut scene, refused);
    assert_nothing_held(&scene);
    assert!(!repaint(&mut scene, output));
    for index in &scene.target.outputs[&output] {
        let list = &scene.target.heads[*index]
            .frames
            .submitted()
            .unwrap()
            .snapshot
            .compositor_display_list;
        assert!(
            matches!(
                list.commands.as_slice(),
                [sophia_engine::CompositorDisplayCommand::Rect(rect)]
                    if matches!(rect.node, sophia_engine::CompositorNodeId::SessionLock { .. })
            ),
            "the cover alone"
        );
    }
}

/// Each refusal costs its client one flip, so it cannot present faster than
/// the display, and nothing gathers over many of them.
#[test]
fn repeated_refusals_are_paced_by_flips_and_keep_nothing() {
    let mut scene = settled_windows(&[outputs()[0]]);
    scene.runtime.retained_projection_pending = false;
    let output = scene.output;
    let mut waiting = admit_at(&mut scene, 900, rect(0, 0, 16, 16));
    for id in 901..1001 {
        refuse(&mut scene, output);
        recover(&mut scene);
        assert_skipped_once(&mut scene, waiting);
        assert_nothing_held(&scene);
        let queued = scene.target.queued_batches;
        recover(&mut scene);
        assert_eq!(scene.target.queued_batches, queued, "no work of its own");
        assert!(!repaint(&mut scene, output));
        assert!(scene.runtime.ordinary_repaints_pending.is_empty());
        assert!(flip_on(&mut scene, output).is_none());
        waiting = admit_at(&mut scene, id, rect(0, 0, 16, 16));
    }
    let application = scene.application;
    assert_eq!(committed(&scene, application).unwrap().1, 1);
}

#[test]
fn every_other_failure_keeps_its_handling() {
    let mut scene = settled_windows(&[outputs()[0]]);
    let output = scene.output;
    admit_at(&mut scene, 900, rect(0, 0, 16, 16));
    scene.target.install(output).unwrap();
    let head = scene.target.outputs[&output][0];
    let content = scene.target.heads[head].content.unwrap();
    for detail in [
        Detail::DmaBufImageCreateFailed,
        Detail::DmaBufImageBindFailed,
        Detail::DmaBufImportFailed,
        Detail::RendererImageTransferBusy,
        Detail::EglImageDestroyFailed,
        Detail::EglMakeCurrentFailed,
        Detail::WorkerStalled,
    ] {
        assert!(LivePreviewFrameFailure::for_frame(None, output, content, Some(detail)).is_none());
        assert!(
            check_frame_service_submission(Status::ScanoutExportFailed, Some(detail), false)
                .is_err()
        );
    }
    // A frame that is no client's Present has no Present to give up.
    let own = LiveProductionScanoutContent::RetainedMixed {
        frame: content.frame(),
        requires_retirement: false,
        logical_content_checksum: None,
        nonzero_rgb_pixels: 0,
    };
    for detail in [Detail::ClientImageRefused, Detail::RendererImageStoreFull] {
        assert!(LivePreviewFrameFailure::for_frame(None, output, own, Some(detail)).is_none());
    }
    assert!(check_frame_service_submission(Status::ScanoutExportFailed, REFUSED, false).is_err());
    assert!(scene.runtime.present_scheduler.has_in_flight());
}

/// The dropped Present's frame on the other output may fail only after a newer
/// Present has started. That one is not its to give up.
#[test]
fn a_late_refusal_does_not_drop_a_newer_present() {
    let (mut scene, [late, first], old) = spanning();
    refuse(&mut scene, first);
    recover(&mut scene);
    assert_skipped_once(&mut scene, old);
    assert!(!repaint(&mut scene, first));
    assert!(flip_on(&mut scene, first).is_none());
    scene.application = SurfaceId::new(9, 1);
    scene.runtime.presentation_order.push(scene.application);
    scene
        .runtime
        .geometry_routed_surfaces
        .insert(scene.application);
    let newer = admit_at(&mut scene, 901, rect(100, 0, 16, 16));
    assert_eq!(
        scene.runtime.present_scheduler.in_flight_transaction(),
        Some(newer)
    );
    refuse(&mut scene, late);
    recover(&mut scene);
    assert_eq!(
        scene.runtime.present_scheduler.in_flight_transaction(),
        Some(newer)
    );
    assert!(scene.runtime.ordinary_repaints_pending.contains(&late));
    let mut feedback = Vec::new();
    scene
        .runtime
        .drain_present_feedback_into(&mut feedback)
        .unwrap();
    assert!(feedback.is_empty());
}

/// A neighbour's directly shown buffer may be the unusable image. The Present
/// of the frame is skipped all the same.
#[test]
fn a_present_drawn_beside_a_directly_shown_buffer_is_skipped_too() {
    let mut scene = settled_windows(&[outputs()[0]]);
    let output = scene.output;
    let transaction = admit_at(&mut scene, 900, rect(0, 0, 16, 16));
    let mut frame = scene
        .runtime
        .presentation_feedback
        .resources()
        .build_mixed_frame(transaction, None, rect(0, 0, 16, 16), None, 1.0)
        .unwrap();
    let sophia_renderer_live::LiveOwnedMixedCompositionLayer::DmaBuf { frame, .. } =
        frame.layers.pop().unwrap()
    else {
        panic!("client buffer");
    };
    let mut present = scene.runtime.present_scheduler.take_rendering().unwrap();
    present
        .recovery_sources
        .push(sophia_renderer_live::LiveOwnedHeadCompositionSource {
            surface: scene.previewed,
            source: BufferSource::DmaBuf { handle: 77 },
            kind: sophia_renderer_live::LiveOwnedHeadCompositionSourceKind::DmaBuf {
                image_id: LiveRendererImageId::from_raw(777),
                frame,
            },
        });
    scene.runtime.present_scheduler.mark_rendering(present);
    refuse(&mut scene, output);
    recover(&mut scene);
    assert_skipped_once(&mut scene, transaction);
    assert_nothing_held(&scene);
    assert!(!repaint(&mut scene, output));
}

/// Others hold all the room in the renderer's store. The Present that finds
/// none is skipped, and the next one is shown once some is given back.
#[test]
fn a_present_that_finds_the_store_full_is_skipped_until_there_is_room() {
    let mut scene = settled_windows(&[outputs()[0]]);
    let output = scene.output;
    scene.target.images.insert(
        LiveRendererImageId::from_raw(777),
        LiveRendererImageCustody::staged(vec![0; 4], None, 4),
    );
    for id in 900..903 {
        let waiting = admit_at(&mut scene, id, rect(0, 0, 16, 16));
        fail(&mut scene, output, Detail::RendererImageStoreFull, None);
        recover(&mut scene);
        assert_skipped_once(&mut scene, waiting);
        assert_eq!(scene.target.images.len(), 1, "the others keep theirs");
        assert!(!repaint(&mut scene, output));
        assert!(flip_on(&mut scene, output).is_none());
    }
    scene.target.images.clear();
    let shown = admit_at(&mut scene, 903, rect(0, 0, 16, 16));
    scene.target.install(output).unwrap();
    scene.target.prepare(output);
    settle_submitted(&mut scene, output);
    assert_eq!(
        flip_on(&mut scene, output).unwrap().transaction,
        shown,
        "a picture is shown again"
    );
}

/// A preview in the frame gives way first and the Present is tried again. Only
/// if that does not help is the Present skipped.
#[test]
fn a_full_store_takes_the_preview_before_the_present() {
    for enough in [true, false] {
        let mut scene = settled_windows(&[outputs()[0]]);
        let output = scene.output;
        let previewed = scene.previewed;
        scene
            .runtime
            .set_policy_presentation(
                Some(published(
                    1,
                    vec![presentation_output(output, PolicyPresentationMode::Overlay)],
                    vec![shown_instance(output, 2, 1, previewed, rect(40, 4, 8, 8))],
                    vec![],
                )),
                &scene.scene,
                None,
            )
            .unwrap();
        let transaction = admit_at(&mut scene, 900, rect(0, 0, 16, 16));
        let frame = scene
            .runtime
            .present_scheduler
            .in_flight_frame(output)
            .unwrap();
        fail(
            &mut scene,
            output,
            Detail::RendererImageStoreFull,
            Some((frame, previewed)),
        );
        recover(&mut scene);
        assert!(scene.runtime.policy_presentation().is_none());
        assert_eq!(
            scene.runtime.present_scheduler.in_flight_transaction(),
            Some(transaction),
            "tried again without the preview"
        );
        if enough {
            scene.target.install(output).unwrap();
            scene.target.prepare(output);
            settle_submitted(&mut scene, output);
            let retired = flip_on(&mut scene, output).unwrap();
            assert_eq!(retired.transaction, transaction);
        } else {
            fail(&mut scene, output, Detail::RendererImageStoreFull, None);
            recover(&mut scene);
            assert_skipped_once(&mut scene, transaction);
            assert_nothing_held(&scene);
        }
    }
}

#[cfg(all(
    feature = "experimental-panel-loan",
    target_os = "linux",
    target_pointer_width = "64",
    target_has_atomic = "64"
))]
#[test]
fn panel_pending_replans_only_the_unsubmitted_present_and_keeps_the_last_scanout() {
    let mut scene = settled_windows(&[outputs()[0]]);
    let output = scene.output;
    let before = scene.runtime.committed_surfaces().to_vec();
    let tx = admit_at(&mut scene, 912, rect(0, 0, 16, 16));
    let frame = scene
        .runtime
        .present_scheduler
        .unsubmitted_frame(output)
        .unwrap();
    assert!(
        check_frame_service_submission(
            Status::ScanoutExportFailed,
            Some(Detail::PanelReadPending),
            false
        )
        .is_err()
    );
    fail(&mut scene, output, Detail::PanelReadPending, None);
    recover(&mut scene);
    assert_eq!(scene.runtime.committed_surfaces(), before);
    assert_eq!(
        scene.runtime.present_scheduler.in_flight_transaction(),
        Some(tx)
    );
    assert_ne!(
        scene
            .runtime
            .present_scheduler
            .unsubmitted_frame(output)
            .unwrap(),
        frame
    );
    scene.target.install(output).unwrap();
    scene.target.prepare(output);
    settle_submitted(&mut scene, output);
    assert_eq!(flip_on(&mut scene, output).unwrap().transaction, tx);
}

/// Why a borrowed screen's refused first flip is reported as deferred (t552).
#[test]
fn a_failed_plane_submit_ends_the_service_and_a_deferred_one_does_not() {
    for recovering in [false, true] {
        let check = |status| check_frame_service_submission(status, None, recovering);
        assert!(check(Status::PrimaryPlaneSubmitFailed).is_err());
        assert!(check(Status::ScanoutExportPending).is_ok());
    }
}
