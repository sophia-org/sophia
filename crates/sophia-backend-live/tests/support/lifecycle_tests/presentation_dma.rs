//! Full DMA driver and composed retirement with simulated worker allocation
//! and device completion. The driver creates the submitted candidate itself.
use super::*;

#[path = "in_flight_place.rs"]
mod in_flight_place;
#[path = "overview_cpu.rs"]
mod overview_cpu;

#[test]
fn native_dma_driver_retires_the_exact_candidate_after_image_promotion() {
    retire_candidate(false, false, false);
}

#[test]
fn native_dma_authority_cycle_retires_its_admitted_candidate() {
    retire_candidate(true, false, false);
}

#[test]
fn native_dma_present_waits_for_both_heads_of_an_existing_retirement() {
    retire_candidate(false, true, false);
}

#[test]
fn native_dma_present_retires_before_its_surface_takes_a_newer_place() {
    retire_candidate(false, false, true);
}

fn retire_candidate(authority_cycle: bool, protected: bool, moved: bool) {
    let outputs = [outputs()[0]];
    let output = outputs[0].id;
    let application = SurfaceId::new(7, 1);
    let mut scene = PresentScene {
        runtime: LiveProductionVisualRuntime::new(&outputs, None).unwrap(),
        scene: LiveProductionCpuScene::new(outputs[0].size),
        target: MirroredTarget::new(&outputs),
        output,
        application,
        previewed: SurfaceId::new(8, 1),
    };
    scene.target.track_retirements();
    scene
        .runtime
        .outputs
        .mark_native_initialized(output)
        .unwrap();
    scene.runtime.presentation_order = vec![application];
    scene.runtime.surface_outputs.insert(application, output);
    if protected {
        let frames = scene
            .runtime
            .retained_output_head_composition_frames(&scene.scene, &scene.target)
            .unwrap();
        scene
            .target
            .queue_retained_batch(frames, &BTreeSet::from([output]))
            .unwrap();
    }
    let (transaction, candidate) = if authority_cycle {
        let transaction = TransactionId::from_raw(900);
        let handle = BufferHandle::from_raw(900);
        let group = present_group(transaction, application, handle);
        let candidate = authority_group_present_owners(&group).unwrap()[0];
        let geometry = group.transactions[0].target_geometry;
        let layout = [LayerSnapshot {
            translation: None,
            surface: application,
            authority_local_id: None,
            namespace: None,
            stack_rank: 0,
            geometry,
            source: candidate.target_buffer,
            source_size: group.transactions[0].presentation_extent,
            damage: Region::single(geometry),
            opacity: 1.0,
            crop: None,
            transform: Transform::IDENTITY,
            generation: 1,
            resize_sync: ResizeSyncCapability::ImplicitOnly,
            output: Some(output),
            input_region: None,
        }];
        let batch = LiveProductionAuthorityBatch {
            groups: vec![group],
            dma_buf_registrations: vec![crate::LiveProductionDmaBufRegistration {
                descriptor: present_descriptor(handle),
                plane_fds: vec![std::sync::Arc::new(
                    std::fs::File::open("/dev/null").unwrap().into(),
                )],
            }],
            fence_registrations: vec![],
            released_dma_bufs: vec![],
            released_fences: vec![],
        };
        scene
            .runtime
            .run_gpu_cycle_on_target(
                LiveProductionCycleRequest {
                    batch: &batch,
                    scene: &mut scene.scene,
                    raised_surface: None,
                    focused_surface: None,
                    cursor_presentation: crate::LiveProductionCursorPresentation::Software(None),
                    defer_frame: false,
                    output_descriptors: &outputs,
                    native_scanout: None,
                    wm_update: None,
                    presentation_layout: &layout,
                    geometry_routed_surfaces: &[],
                    chrome_surfaces: &[],
                    indicator_publication: None,
                    staged_cpu_buffer_handles: &[],
                },
                Some(&mut scene.target),
            )
            .unwrap();
        assert_eq!(scene.runtime.surface_content_stream.active_len(), 1);
        (transaction, candidate)
    } else {
        let (transaction, candidate) = scene.queue_present(900, Instant::now());
        scene
            .runtime
            .surface_content_stream
            .begin(candidate)
            .unwrap();
        if protected {
            let queued = scene.target.queued_batches;
            scene
                .runtime
                .drive_gpu_presentation_on_target(&scene.scene, Some(&mut scene.target))
                .unwrap();
            assert_eq!(scene.target.queued_batches, queued);
            assert!(!scene.runtime.present_scheduler.has_submitted());
            scene.target.install(output).unwrap();
            scene.target.prepare(output);
            scene.target.flip(output, 0);
            // Primary completion alone cannot release the sibling's debt.
            scene
                .runtime
                .drive_gpu_presentation_on_target(&scene.scene, Some(&mut scene.target))
                .unwrap();
            assert_eq!(scene.target.queued_batches, queued);
            scene.target.flip(output, 1);
        }
        scene
            .runtime
            .drive_gpu_presentation_on_target(&scene.scene, Some(&mut scene.target))
            .unwrap();
        (transaction, candidate)
    };
    assert!(
        scene.target.queue.pending(output),
        "DMA driver must queue the Present frame"
    );
    scene.target.install(output).unwrap();
    scene.target.prepare(output);
    let frame = NativeRetirementTarget::submitted_frame(&scene.target, output)
        .expect("DMA driver must queue and submit an actual native frame");
    assert_eq!(
        scene.runtime.present_scheduler.in_flight_frame(output),
        Some(frame)
    );
    assert!(!scene.runtime.present_scheduler.has_submitted());
    let image = renderer_image_for_present(transaction);
    assert!(
        !scene
            .target
            .images
            .get(&image)
            .expect("worker must capture the queued DMA layer")
            .is_promoted()
    );
    assert!(scene.runtime.committed_surfaces().is_empty());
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
    // The layout moves the window while its own frame is on the way out.
    let shown = scene.runtime.displayed_surface_view()[0].geometry;
    let place = Rect {
        x: shown.x + 8,
        ..shown
    };
    if moved {
        let mut layer = crate::production_visual_runtime::projection::committed_layer_snapshots(
            scene.runtime.displayed_surface_view(),
            &BTreeMap::new(),
        );
        layer[0].geometry = place;
        layer[0].output = Some(output);
        scene.runtime.apply_presentation_layout(&layer, &[]);
        assert_eq!(scene.runtime.displayed_surface_view()[0].geometry, shown);
    }
    scene.target.completion_inputs.push_back((output, 1));
    assert!(
        scene
            .runtime
            .retire_native_output_on_target(&mut scene.target, output, false)
            .unwrap()
            .is_none()
    );
    assert!(
        !scene.target.images[&image].is_promoted(),
        "sibling completion cannot promote the image"
    );
    assert!(scene.runtime.committed_surfaces().is_empty());
    scene.target.completion_inputs.push_back((output, 0));
    let retired = scene
        .runtime
        .retire_native_output_on_target(&mut scene.target, output, false)
        .unwrap()
        .expect("composed DMA retirement must produce the exact Present candidate");
    assert_eq!(retired.candidate, candidate);
    assert_eq!(retired.transaction, transaction);
    assert_eq!(retired.surface, application);
    assert_eq!(retired.outputs, vec![output]);
    assert!(
        scene.target.images[&image].is_promoted(),
        "DMA retirement must promote its captured image"
    );
    assert!(!scene.runtime.present_scheduler.has_submitted());
    let committed = scene.runtime.committed_surfaces();
    assert_eq!(committed.len(), 1);
    assert_eq!(committed[0].surface, application);
    assert_eq!(committed[0].buffer(), candidate.target_buffer);
    assert_eq!(committed[0].committed_generation, 1);
    assert_eq!(committed[0].geometry, if moved { place } else { shown });
    if moved {
        let layer = &scene.runtime.displayed_surfaces[&application].layer;
        assert_eq!(layer.placement.target.x, place.x);
        assert!(
            scene.runtime.retained_projection_pending,
            "the newer place still owes a frame"
        );
    }
    assert_eq!(scene.runtime.surface_content_stream.active_len(), 0);
    let mut feedback = Vec::new();
    scene
        .runtime
        .drain_present_feedback_into(&mut feedback)
        .unwrap();
    assert_eq!(feedback.len(), 1);
    assert_eq!(
        feedback[0].feedback,
        vec![
            LivePresentProtocolFeedback::Idle { transaction },
            LivePresentProtocolFeedback::Complete {
                transaction,
                ust: retired.ust_usec,
                msc: retired.msc,
                disposition: LivePresentBufferDisposition::Copied
            },
        ]
    );
    assert!(
        scene
            .runtime
            .retire_native_output_on_target(&mut scene.target, output, false)
            .unwrap()
            .is_none()
    );
    scene.target.teardown();
    assert!(scene.target.images.is_empty());
}

/// A DMA-BUF Present that is submitted and has not flipped.
fn dma_present_in_flight() -> (PresentScene, SurfaceTransactionKey) {
    let outputs = [outputs()[0]];
    let output = outputs[0].id;
    let application = SurfaceId::new(7, 1);
    let mut scene = PresentScene {
        runtime: LiveProductionVisualRuntime::new(&outputs, None).unwrap(),
        scene: LiveProductionCpuScene::new(outputs[0].size),
        target: MirroredTarget::new(&outputs),
        output,
        application,
        previewed: SurfaceId::new(8, 1),
    };
    scene.target.track_retirements();
    scene
        .runtime
        .outputs
        .mark_native_initialized(output)
        .unwrap();
    scene.runtime.presentation_order = vec![application];
    scene.runtime.surface_outputs.insert(application, output);
    let (transaction, candidate) = scene.queue_present(900, Instant::now());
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
    (scene, candidate)
}

/// Commits a software Present of a window above the application, beside the
/// Present in flight. Then that one flips, and the software frame is staged
/// and installed. The CPU layer that the first head draws at `place`, if any.
fn software_present_beside(
    scene: &mut PresentScene,
    candidate: SurfaceTransactionKey,
    group: LiveProductionAuthorityGroup,
    place: Rect,
) -> Option<u8> {
    let output = scene.output;
    let mut layout = crate::production_visual_runtime::projection::committed_layer_snapshots(
        scene.runtime.displayed_surface_view(),
        &BTreeMap::new(),
    );
    layout[0].output = Some(output);
    layout.push(LayerSnapshot {
        surface: group.transactions[0].surface,
        stack_rank: 1,
        geometry: place,
        ..layout[0].clone()
    });
    let batch = LiveProductionAuthorityBatch {
        groups: vec![group],
        dma_buf_registrations: vec![],
        fence_registrations: vec![],
        released_dma_bufs: vec![],
        released_fences: vec![],
    };
    scene
        .runtime
        .run_cpu_cycle_on_target(
            LiveProductionCycleRequest {
                batch: &batch,
                scene: &mut scene.scene,
                raised_surface: None,
                focused_surface: None,
                cursor_presentation: crate::LiveProductionCursorPresentation::Software(None),
                defer_frame: false,
                output_descriptors: &[outputs()[0]],
                native_scanout: None,
                wm_update: None,
                presentation_layout: &layout,
                geometry_routed_surfaces: &[],
                chrome_surfaces: &[],
                indicator_publication: None,
                staged_cpu_buffer_handles: &[],
            },
            Some(&mut scene.target),
        )
        .unwrap();
    assert!(
        !scene
            .runtime
            .stage_software_present_frame(&mut scene.target, output)
            .unwrap(),
        "the DMA Present owns the output"
    );
    assert_eq!(flip_both(scene).unwrap().candidate, candidate);
    let mut feedback = Vec::new();
    scene
        .runtime
        .drain_present_feedback_into(&mut feedback)
        .unwrap();
    assert_eq!(feedback.len(), 1, "that flip ends the DMA Present alone");
    assert!(
        scene
            .runtime
            .stage_software_present_frame(&mut scene.target, output)
            .unwrap()
    );
    scene.target.install(output).unwrap();
    let Some(crate::PendingRenderedFrame::Mixed(frame, _)) = &scene.target.heads[0].pending else {
        panic!("a composed frame waits for its renderer");
    };
    let drawn = frame.layers.iter().find_map(|layer| match layer {
        LiveOwnedMixedCompositionLayer::Cpu { buffer, placement } if placement.target == place => {
            Some(buffer.bytes[0])
        }
        _ => None,
    });
    scene.target.prepare(output);
    drawn
}

fn flip_both(scene: &mut PresentScene) -> Option<LiveProductionRetiredPresent> {
    let mut retired = None;
    for head in [1, 0] {
        scene
            .target
            .completion_inputs
            .push_back((scene.output, head));
        retired = scene
            .runtime
            .retire_native_output_on_target(&mut scene.target, scene.output, false)
            .unwrap();
    }
    retired
}

#[test]
fn an_x_software_present_beside_a_dma_present_draws_what_it_committed() {
    let (mut scene, candidate) = dma_present_in_flight();
    let surface = SurfaceId::new(9, 1);
    let place = rect(32, 0, 16, 16);
    let size = Size {
        width: 16,
        height: 16,
    };
    let transaction = SurfaceTransaction {
        transaction: TransactionId::from_raw(901),
        authority: AuthorityKind::SophiaX,
        surface,
        namespace: None,
        target_geometry: place,
        presentation_extent: size,
        content: SurfaceContentSet::singleton(BufferSource::CpuBuffer { handle: 91 }, size),
        damage: Region::single(place),
        readiness: SurfaceTransactionReadiness::Ready,
        timeout_msec: 250,
        previous_committed_generation: 0,
        input_region: None,
    };
    let software = transaction.key();
    let group = LiveProductionAuthorityGroup {
        transaction: transaction.transaction,
        cpu_buffer_updates: vec![LiveProductionCpuBufferUpdate::new(
            transaction.transaction,
            surface,
            LiveCpuBufferUpdate::Replace(LiveCpuBufferSource {
                pixel_version: None,
                handle: 91,
                generation: 1,
                size,
                stride: 64,
                format: LIVE_RENDERER_SCANOUT_FORMAT_XRGB8888,
                bytes: std::sync::Arc::new(vec![9; 16 * 16 * 4]).into(),
            }),
        )],
        removed_surfaces: vec![],
        present_submissions: vec![],
        software_present_submissions: vec![LiveProductionSoftwarePresentSubmission {
            superseded: false,
            window_image: None,
            candidate: software,
            source_size: size,
            transaction: transaction.transaction,
            surface,
            acquire_fence: None,
            idle_fence: None,
        }],
        transactions: vec![transaction],
    };
    assert_eq!(
        software_present_beside(&mut scene, candidate, group, place),
        Some(9),
        "its frame shows its pixels"
    );
    flip_both(&mut scene);
    let mut retired = Vec::new();
    scene
        .runtime
        .drain_retired_software_presents_into(&mut retired)
        .unwrap();
    assert_eq!(retired.len(), 1);
    assert_eq!(retired[0].candidate, software);
    scene.target.teardown();
}

/// Both flip paths share the outputs. Neither takes the other's end.
#[test]
fn a_window_image_waits_behind_a_dma_present_in_flight_and_each_ends_once() {
    let (mut scene, candidate) = dma_present_in_flight();
    let mut app = super::super::window_images::App::new(72);
    let place = rect(32, 0, 16, 16);
    let engine = sophia_runtime::EngineInstance::next().unwrap();
    let image = app.draw(engine, (16, 16), 9).unwrap();
    let id = image.id();
    let at = WindowImagePlacement {
        place,
        density_millis: 1_000,
        namespace: sophia_protocol::NamespaceId::from_raw(1),
    };
    let group = WindowImageGroups::default().again(image, at).unwrap();
    assert_eq!(
        software_present_beside(&mut scene, candidate, group, place),
        Some(9)
    );
    let mut outcomes = Vec::new();
    scene.runtime.drain_window_images_into(&mut outcomes);
    assert!(outcomes.is_empty(), "the DMA flip was not the window's");
    flip_both(&mut scene);
    scene.runtime.drain_window_images_into(&mut outcomes);
    assert!(
        matches!(outcomes[..], [WindowImageOutcome::Shown { image, .. }] if image == id),
        "{outcomes:?}"
    );
    let mut feedback = Vec::new();
    scene
        .runtime
        .drain_present_feedback_into(&mut feedback)
        .unwrap();
    assert!(feedback.is_empty(), "X hears nothing of a window image");
    scene.target.teardown();
}
