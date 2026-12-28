//! A layout may move a window while that window's own Present is in flight.
//! The Present keeps the state it was prepared from; the newer place is owed
//! once the Present leaves, however it leaves, and never outlives it.
use super::*;

#[path = "declined_present.rs"]
mod declined_present;
#[path = "refused_present.rs"]
mod refused_present;

const NEWER: Rect = Rect {
    x: 4,
    y: 0,
    width: 16,
    height: 16,
};

/// Two committed windows on the first of these outputs, already laid out.
fn settled_windows(outputs: &[HeadlessOutput]) -> PresentScene {
    let output = outputs[0].id;
    let mut scene = PresentScene {
        runtime: LiveProductionVisualRuntime::new(outputs, None).unwrap(),
        scene: LiveProductionCpuScene::new(outputs[0].size),
        target: MirroredTarget::new(outputs),
        output,
        application: SurfaceId::new(7, 1),
        previewed: SurfaceId::new(8, 1),
    };
    scene.target.track_retirements();
    for output in outputs {
        scene
            .runtime
            .outputs
            .mark_native_initialized(output.id)
            .unwrap();
    }
    for (surface, handle, x) in [(scene.application, 77, 0), (scene.previewed, 88, 40)] {
        let geometry = rect(x, 0, 16, 16);
        commit_cpu_surface(
            &mut scene.runtime,
            &mut scene.scene,
            surface,
            handle,
            1,
            geometry,
        );
    }
    let settled = layout(&scene, &[]);
    scene.runtime.apply_presentation_layout(&settled, &[]);
    scene
}

/// A committed window whose next Present is submitted, beside a quiet one.
fn submitted_present() -> (PresentScene, TransactionId, LiveProductionNativeFrameId) {
    let mut scene = settled_windows(&[outputs()[0]]);
    let (transaction, frame) = submit(&mut scene, 900);
    scene.runtime.retained_projection_pending = false;
    (scene, transaction, frame)
}

fn submit(scene: &mut PresentScene, id: u64) -> (TransactionId, LiveProductionNativeFrameId) {
    let (transaction, candidate) = scene.queue_present(id, Instant::now());
    let frame = submit_queued(scene, transaction, candidate);
    (transaction, frame)
}

fn submit_queued(
    scene: &mut PresentScene,
    transaction: TransactionId,
    candidate: sophia_protocol::SurfaceTransactionKey,
) -> LiveProductionNativeFrameId {
    let output = scene.output;
    scene
        .runtime
        .surface_content_stream
        .begin(candidate)
        .unwrap();
    scene
        .runtime
        .drive_gpu_presentation_on_target(&scene.scene, Some(&mut scene.target))
        .unwrap();
    scene.target.install(output).unwrap();
    scene.target.prepare(output);
    let frame = NativeRetirementTarget::submitted_frame(&scene.target, output).unwrap();
    let content = NativePresentTarget::submitted_content(&scene.target, output).unwrap();
    scene
        .runtime
        .settle_submission_ownership(
            &mut scene.target,
            output,
            content,
            Some((frame, transaction)),
        )
        .unwrap();
    assert!(scene.runtime.present_scheduler.has_submitted());
    frame
}

/// The committed windows, with these moved.
fn layout(scene: &PresentScene, moves: &[(SurfaceId, Rect)]) -> Vec<LayerSnapshot> {
    let mut layers = crate::production_visual_runtime::projection::committed_layer_snapshots(
        scene.runtime.committed_surfaces(),
        &BTreeMap::new(),
    );
    for layer in &mut layers {
        layer.output = Some(scene.output);
        if let Some((_, place)) = moves.iter().find(|(surface, _)| *surface == layer.surface) {
            layer.geometry = *place;
        }
    }
    layers
}

fn flip(scene: &mut PresentScene) -> Option<LiveProductionRetiredPresent> {
    for head in [1, 0] {
        scene
            .target
            .completion_inputs
            .push_back((scene.output, head));
        let retired = scene
            .runtime
            .retire_native_output_on_target(&mut scene.target, scene.output, false)
            .unwrap();
        if retired.is_some() {
            return retired;
        }
    }
    None
}

fn committed(scene: &PresentScene, surface: SurfaceId) -> Option<(Rect, u64)> {
    scene
        .runtime
        .committed_surfaces()
        .iter()
        .find(|state| state.surface == surface)
        .map(|state| (state.geometry, state.committed_generation))
}

#[derive(Clone, Copy, Debug)]
enum Exit {
    StaleFlip,
    Skipped,
    Superseded,
}

#[test]
fn a_rejected_present_leaves_its_surface_at_the_newest_place() {
    for exit in [Exit::StaleFlip, Exit::Skipped, Exit::Superseded] {
        let (mut scene, _, frame) = submitted_present();
        let application = scene.application;
        let moved = layout(&scene, &[(application, NEWER)]);
        scene.runtime.apply_presentation_layout(&moved, &[]);
        assert_eq!(
            committed(&scene, application),
            Some((rect(0, 0, 16, 16), 1)),
            "the prepared baseline stays as it was"
        );
        let mut generation = 1;
        match exit {
            Exit::StaleFlip => {
                // The surviving state is newer than the Present's baseline.
                generation = 2;
                commit_cpu_surface(
                    &mut scene.runtime,
                    &mut scene.scene,
                    application,
                    77,
                    generation,
                    rect(0, 0, 16, 16),
                );
                assert!(flip(&mut scene).is_none());
                assert_eq!(scene.runtime.discarded_presents.len(), 1);
            }
            Exit::Skipped => {
                let report = scene.runtime.skip_presentations_for_topology(None);
                assert!(report.skipped_in_flight.is_some());
            }
            Exit::Superseded => scene
                .runtime
                .settle_superseded_retirement(scene.output, frame),
        }
        assert!(!scene.runtime.present_scheduler.has_in_flight());
        assert_eq!(
            committed(&scene, application),
            Some((NEWER, generation)),
            "{exit:?}: the window takes its newest place with its content unchanged"
        );
        assert!(
            scene.runtime.retained_projection_pending,
            "{exit:?}: no client will draw, so the move owes a frame"
        );
        assert!(scene.runtime.in_flight_place.is_none());
        scene.target.teardown();
    }
}

#[test]
fn a_rejected_present_does_not_stretch_its_surface_to_a_pending_resize() {
    let (mut scene, _, _) = submitted_present();
    let application = scene.application;
    let resized = Rect { width: 12, ..NEWER };
    let moved = layout(&scene, &[(application, resized)]);
    scene.runtime.apply_presentation_layout(&moved, &[]);
    scene.runtime.skip_presentations_for_topology(None);
    assert_eq!(
        committed(&scene, application),
        Some((rect(0, 0, 16, 16), 1))
    );
    assert!(!scene.runtime.retained_projection_pending);
    assert!(scene.runtime.in_flight_place.is_none());
    scene.target.teardown();
}

/// A client can present its new size before the layout that asked for it
/// commits. That Present is held at the old rectangle and owes no successor.
#[test]
fn a_present_already_at_its_new_size_takes_the_resized_place_when_it_settles() {
    let mut scene = settled_windows(&[outputs()[0]]);
    let application = scene.application;
    let old = rect(0, 0, 20, 16);
    commit_cpu_surface(
        &mut scene.runtime,
        &mut scene.scene,
        application,
        77,
        2,
        old,
    );
    let (transaction, candidate) = scene.queue_present(900, Instant::now());
    let held = layout(&scene, &[(application, old)]);
    scene.runtime.apply_presentation_layout(&held, &[]);
    submit_queued(&mut scene, transaction, candidate);

    let moved = layout(&scene, &[(application, NEWER)]);
    scene.runtime.apply_presentation_layout(&moved, &[]);
    assert_eq!(
        committed(&scene, application),
        Some((old, 2)),
        "the prepared baseline stays as it was"
    );
    assert!(flip(&mut scene).is_some());
    assert_eq!(committed(&scene, application), Some((NEWER, 3)));
    assert!(scene.runtime.retained_projection_pending);
    scene.target.teardown();
}

#[test]
fn rejecting_a_queued_present_leaves_the_in_flight_one_its_baseline() {
    let (mut scene, _, _) = submitted_present();
    let application = scene.application;
    let moved = layout(&scene, &[(application, NEWER)]);
    scene.runtime.apply_presentation_layout(&moved, &[]);
    scene
        .runtime
        .reject_gpu_presentation(TransactionId::from_raw(999));
    assert_eq!(
        committed(&scene, application),
        Some((rect(0, 0, 16, 16), 1))
    );
    assert!(flip(&mut scene).is_some(), "the baseline is still current");
    assert_eq!(committed(&scene, application), Some((NEWER, 2)));
    scene.target.teardown();
}

#[test]
fn another_window_moving_does_not_stale_an_in_flight_present() {
    let (mut scene, transaction, _) = submitted_present();
    let (application, quiet) = (scene.application, scene.previewed);
    let place = rect(44, 0, 16, 16);
    let moved = layout(&scene, &[(quiet, place)]);
    assert!(scene.runtime.apply_presentation_layout(&moved, &[]));
    assert_eq!(committed(&scene, quiet), Some((place, 1)));

    let retired = flip(&mut scene).expect("the outstanding baseline is untouched");
    assert_eq!(retired.transaction, transaction);
    assert!(scene.runtime.discarded_presents.is_empty());
    assert_eq!(
        committed(&scene, application),
        Some((rect(0, 0, 16, 16), 2))
    );
    assert_eq!(
        committed(&scene, quiet),
        Some((place, 1)),
        "settling the candidate does not bring the old place back"
    );
    scene.target.teardown();
}

#[test]
fn a_removed_surface_leaves_no_place_for_a_later_present() {
    let (mut scene, _, _) = submitted_present();
    let application = scene.application;
    let moved = layout(&scene, &[(application, NEWER)]);
    // The layout still names the window in the cycle that removes it.
    let removal = LiveProductionAuthorityBatch {
        groups: vec![crate::LiveProductionAuthorityGroup {
            transaction: TransactionId::from_raw(950),
            transactions: Vec::new(),
            cpu_buffer_updates: Vec::new(),
            removed_surfaces: vec![application],
            present_submissions: Vec::new(),
            software_present_submissions: Vec::new(),
        }],
        dma_buf_registrations: vec![],
        fence_registrations: vec![],
        released_dma_bufs: vec![],
        released_fences: vec![],
    };
    let output_descriptors = [outputs()[0]];
    scene
        .runtime
        .run_gpu_cycle_on_target(
            LiveProductionCycleRequest {
                batch: &removal,
                scene: &mut scene.scene,
                raised_surface: None,
                focused_surface: None,
                cursor_presentation: crate::LiveProductionCursorPresentation::Software(None),
                defer_frame: false,
                output_descriptors: &output_descriptors,
                native_scanout: None,
                wm_update: None,
                presentation_layout: &moved,
                geometry_routed_surfaces: &[],
                chrome_surfaces: &[],
                indicator_publication: None,
                staged_cpu_buffer_handles: &[],
            },
            Some(&mut scene.target),
        )
        .unwrap();
    assert_eq!(committed(&scene, application), None);
    assert!(scene.runtime.present_scheduler.has_in_flight());

    assert!(flip(&mut scene).is_none(), "its baseline is gone");
    assert_eq!(committed(&scene, application), None);
    assert!(scene.runtime.in_flight_place.is_none());

    // The same identity presents again before another layout arrives.
    submit(&mut scene, 901);
    assert!(flip(&mut scene).is_some());
    assert_eq!(
        committed(&scene, application),
        Some((rect(0, 0, 16, 16), 1)),
        "the removed window's place belongs to no later Present"
    );
    scene.target.teardown();
}
