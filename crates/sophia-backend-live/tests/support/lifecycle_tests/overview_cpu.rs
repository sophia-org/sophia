//! Opening the overview or switcher on an empty workspace can sample a window that is
//! absent from the layout. Session installs the publication without a native
//! target immediately before a cycle with no new Present.
use super::*;

fn empty_workspace_cycle(scene: &mut PresentScene, native: bool) {
    let batch = LiveProductionAuthorityBatch {
        groups: vec![],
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
                cursor_presentation: LiveProductionCursorPresentation::Software(None),
                defer_frame: false,
                output_descriptors: &[outputs()[0]],
                native_scanout: None,
                wm_update: None,
                presentation_layout: &[],
                geometry_routed_surfaces: &[],
                chrome_surfaces: &[],
                indicator_publication: None,
                staged_cpu_buffer_handles: &[],
            },
            native.then_some(&mut scene.target),
        )
        .unwrap();
    assert!(scene.runtime.presentation_order.is_empty());
}

fn hidden_application() -> PresentScene {
    let (mut scene, candidate) = dma_present_in_flight();
    assert_eq!(flip_both(&mut scene).unwrap().candidate, candidate);
    // The workspace and the software composition report are already empty
    // when the overview opens. No layout or focus change can cause a redraw.
    empty_workspace_cycle(&mut scene, false);
    assert!(!scene.runtime.retained_projection_pending);
    scene
}

fn open_preview(scene: &mut PresentScene, mode: PolicyPresentationMode, source: SurfaceId) -> Rect {
    let output = scene.output;
    let preview = rect(40, 4, 8, 8);
    let cover = rect(0, 0, 64, 32);
    let publication = published(
        1,
        vec![presentation_output(output, mode)],
        vec![shown_instance(output, 2, 1, source, preview)],
        vec![region(
            output,
            1,
            0,
            PolicyPresentationRegionRole::Backdrop,
            cover,
            cover,
        )],
    );
    scene
        .runtime
        .set_policy_presentation(Some(publication), &scene.scene, None)
        .unwrap();
    empty_workspace_cycle(scene, true);
    preview
}

#[test]
fn overview_draws_a_hidden_dma_window() {
    dma_preview(PolicyPresentationMode::ReplaceApplications);
}

#[test]
fn alt_tab_draws_a_hidden_dma_window() {
    dma_preview(PolicyPresentationMode::Overlay);
}

fn dma_preview(mode: PolicyPresentationMode) {
    let mut scene = hidden_application();
    let image = scene.runtime.displayed_surfaces[&scene.application]
        .layer
        .image_id;
    let source = scene.application;
    let preview = open_preview(&mut scene, mode, source);
    assert!(scene.runtime.retained_projection_pending);
    assert!(
        scene
            .runtime
            .queue_retained_projection(&scene.scene, &mut scene.target)
            .unwrap()
    );
    let queued = scene.target.queue.get(scene.output).unwrap();
    assert_eq!(queued.heads.len(), 2);
    for head in &queued.heads {
        assert!(head.frame.layers.iter().any(|layer| matches!(layer,
            LiveOwnedMixedCompositionLayer::RendererImage { image_id, placement, .. }
                if *image_id == image && placement.target == preview)));
    }
    assert!(!scene.runtime.retained_projection_pending);
    scene
        .runtime
        .set_policy_presentation(None, &scene.scene, None)
        .unwrap();
    assert!(scene.runtime.retained_projection_pending);
}

#[test]
fn overview_draws_a_hidden_cpu_window() {
    cpu_preview(PolicyPresentationMode::ReplaceApplications);
}

#[test]
fn alt_tab_draws_a_hidden_cpu_window() {
    cpu_preview(PolicyPresentationMode::Overlay);
}

fn cpu_preview(mode: PolicyPresentationMode) {
    let mut scene = hidden_application();
    commit_cpu_surface(
        &mut scene.runtime,
        &mut scene.scene,
        scene.previewed,
        88,
        1,
        rect(0, 0, 16, 16),
    );
    let source = scene.previewed;
    let preview = open_preview(&mut scene, mode, source);
    // Ordinary CPU frames are installed and submitted by the same tick.
    assert_eq!(scene.target.heads.len(), 2);
    for head in &scene.target.heads {
        let list = &head
            .frames
            .submitted()
            .unwrap()
            .snapshot
            .compositor_display_list;
        let instances = list.surface_instances().collect::<Vec<_>>();
        assert_eq!(instances.len(), 1);
        assert_eq!(instances[0].source, source);
        assert_eq!(instances[0].source_generation, 1);
        assert_eq!(instances[0].destination, preview);
    }
}
