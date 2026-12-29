//! A real retained sheet lease with no worker or GPU destination.
use super::*;
use sophia_engine::HeadCompositorCommand;

fn attach(scene: &mut PresentScene) -> sophia_runtime::SheetKey {
    let output = outputs()[0];
    let outputs = [output];
    let placement = sophia_runtime::ContentAllocationSnapshot {
        native_opening: None,
        output: ContentOutputId {
            id: output.id.raw(),
            generation: 1,
        },
        allocation: ContentAllocationId {
            id: 1,
            generation: 1,
        },
        scale_generation: 1,
        scale_numerator: 1,
        scale_denominator: 1,
        role: 1,
        edge: 1,
        margins: ContentMargins::default(),
        logical: ContentLogicalRect {
            x: 0,
            y: 0,
            width: 4,
            height: 2,
        },
        pixel: ContentPixelRect {
            x: 0,
            y: 0,
            width: 4,
            height: 2,
        },
        parent: ContentAllocationId::default(),
        anchor_parent_rect: ContentPixelRect::default(),
        allowed_reservation_extent: 2,
    };
    let mut store =
        sophia_runtime::ContentResourceStore::new(ContentLimits::prototype(grant())).unwrap();
    let wake = sophia_wake::Wake::new().unwrap();
    let key = store.fixture_sheet_copy(&placement, wake.notifier());
    let lease = store
        .lease(
            grant(),
            ContentResourceId {
                id: 1,
                generation: 1,
            },
        )
        .unwrap();
    assert!(key.matches(&lease) && lease.cpu_bytes().is_none());
    let mut target = Target::new(&outputs);
    assert!(
        scene
            .runtime
            .set_shell_component_content_on_target(
                shell_frame(output, 1, lease),
                LiveShellContentLayer::Shell,
                &scene.scene,
                Some(&mut target),
            )
            .unwrap()
    );
    target.complete(output.id);
    scene.runtime.publish_presented_input_layers(&target);
    key
}

fn check_plans(scene: &PresentScene, key: &sophia_runtime::SheetKey) {
    let runtime = &scene.runtime;
    let committed = runtime.displayed_surface_view();
    let output = scene.output;
    let viewport = runtime.outputs.logical_viewport(output).unwrap();
    let list = runtime
        .display_list_for_present(
            output,
            viewport,
            committed,
            &runtime.presentation_order,
            Some(scene.application),
        )
        .unwrap();
    let snapshot =
        output_scene_snapshot_from_committed_in_view(output, 3, viewport, committed, list, None)
            .unwrap();
    let plans = build_output_head_plans(&snapshot, &scene.target.head_targets(output)).unwrap();
    assert_eq!(plans.len(), 2);
    for plan in plans {
        let mut sheets = plan.compositor.iter().filter_map(|cmd| match cmd {
            HeadCompositorCommand::ContentImage(i) => i.image.resource.shell(),
            _ => None,
        });
        assert!(key.matches(sheets.next().unwrap()));
        assert!(sheets.next().is_none());
        assert!(plan.compositor.iter().any(
            |cmd| matches!(cmd, HeadCompositorCommand::Surface { surface } if *surface == scene.previewed)
        ));
    }
}

#[test]
fn client_present_with_a_retained_panel_sheet() {
    let outputs = [outputs()[0]];
    let mut scene = desktop(&outputs);
    let key = attach(&mut scene);
    check_plans(&scene, &key);
    let focus = scene.application;
    let unchanged = layout(&scene, &[]);
    present_cycle(&mut scene, &outputs, Client::Visible, focus, &unchanged);
    check_plans(&scene, &key);
    assert_eq!(
        scene.runtime.present_scheduler.in_flight_transaction(),
        Some(TransactionId::from_raw(910))
    );
    scene.target.teardown();
}

#[test]
fn repaint_keeps_cpu_windows_and_exact_native_sheet() {
    let mut scene = desktop(&[outputs()[0]]);
    let key = attach(&mut scene);
    let committed = scene.runtime.displayed_surface_view().to_vec();
    let list = scene
        .runtime
        .prepare_repaint(&committed, None, Some(scene.application))
        .unwrap();
    scene
        .scene
        .compose_display_list(outputs()[0], &committed, &list, None)
        .unwrap();
    for id in [scene.application, scene.previewed] {
        assert!(list.commands.iter().any(
            |cmd| matches!(cmd, CompositorDisplayCommand::Surface { surface } if *surface == id)
        ));
    }
    check_plans(&scene, &key);
    scene.target.teardown();
}

#[cfg(feature = "test-support")]
#[test]
fn explicit_capture_must_refuse_the_gpu_only_sheet() {
    let output = outputs()[0];
    let mut scene = desktop(&[output]);
    scene.runtime = LiveProductionVisualRuntime::new(&[output], None).unwrap();
    scene
        .runtime
        .outputs
        .mark_native_initialized(output.id)
        .unwrap();
    scene.scene = LiveProductionCpuScene::new(output.size);
    commit_cpu_surface(
        &mut scene.runtime,
        &mut scene.scene,
        scene.application,
        77,
        1,
        rect(0, 4, 16, 16),
    );
    let layout = layout(&scene, &[]);
    scene.runtime.apply_presentation_layout(&layout, &[]);
    scene
        .runtime
        .compose_disposable_capture(&mut scene.scene, output)
        .unwrap();
    let _key = attach(&mut scene);
    assert_eq!(
        scene
            .runtime
            .compose_disposable_capture(&mut scene.scene, output)
            .err()
            .unwrap()
            .to_string(),
        "GPU content is unavailable to the CPU renderer"
    );
    scene.target.teardown();
}

#[test]
fn cpu_only_native_cycle_keeps_both_windows_on_both_heads() {
    let outputs = [outputs()[0]];
    let mut scene = desktop(&outputs);
    let key = attach(&mut scene);
    let windows = [scene.application, scene.previewed];
    let layout = layout(&scene, &[]);
    let surface = scene.application;
    let size = Size {
        width: 16,
        height: 16,
    };
    let geometry = rect(0, 0, 16, 16);
    let transaction = SurfaceTransaction {
        transaction: TransactionId::from_raw(77002),
        authority: AuthorityKind::SophiaX,
        surface,
        namespace: None,
        target_geometry: geometry,
        presentation_extent: size,
        content: SurfaceContentSet::singleton(BufferSource::CpuBuffer { handle: 77 }, size),
        damage: Region::single(geometry),
        readiness: SurfaceTransactionReadiness::Ready,
        timeout_msec: 250,
        previous_committed_generation: 1,
        input_region: None,
    };
    let batch = LiveProductionAuthorityBatch {
        groups: vec![LiveProductionAuthorityGroup {
            transaction: transaction.transaction,
            cpu_buffer_updates: vec![LiveProductionCpuBufferUpdate::new(
                transaction.transaction,
                surface,
                LiveCpuBufferUpdate::Replace(LiveCpuBufferSource {
                    pixel_version: None,
                    handle: 77,
                    generation: 2,
                    size,
                    stride: 64,
                    format: LIVE_RENDERER_SCANOUT_FORMAT_XRGB8888,
                    bytes: std::sync::Arc::new(vec![80; 1024]).into(),
                }),
            )],
            transactions: vec![transaction],
            removed_surfaces: vec![],
            present_submissions: vec![],
            software_present_submissions: vec![],
        }],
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
                focused_surface: Some(scene.application),
                cursor_presentation: crate::LiveProductionCursorPresentation::Software(None),
                defer_frame: false,
                output_descriptors: &outputs,
                native_scanout: None,
                wm_update: None,
                presentation_layout: &layout,
                geometry_routed_surfaces: &[],
                chrome_surfaces: &windows,
                indicator_publication: None,
                staged_cpu_buffer_handles: &[],
            },
            Some(&mut scene.target),
        )
        .unwrap();
    check_plans(&scene, &key);
    assert_eq!(scene.target.installed_heads, 2);
    for head in &scene.target.heads {
        assert!(head.cpu_samples.contains(&(77, 80)), "missing update");
        assert!(
            head.cpu_samples.contains(&(88, 40)),
            "missing retained neighbor"
        );
    }
    assert!(
        scene
            .target
            .heads
            .iter()
            .all(|head| head.custody.submitted().is_some())
    );
    scene.target.teardown();
}
