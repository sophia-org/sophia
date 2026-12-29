//! A production cycle records the focus and layout it was given even when its
//! only client work is a Present no head will show. That change still owes a
//! frame, and only a frame composed from it can settle the debt.
use super::*;

const MOVED: Rect = Rect {
    x: 44,
    y: 0,
    width: 16,
    height: 16,
};

/// Focus settled on the application, with nothing owed.
fn desktop(outputs: &[HeadlessOutput]) -> PresentScene {
    let mut scene = settled_windows(outputs);
    focus_settled(&mut scene);
    scene
}

fn focus_settled(scene: &mut PresentScene) {
    scene.runtime.set_surface_chrome_style(SurfaceChromeStyle {
        frame: SurfaceFrameStyle {
            width: 1,
            ..SurfaceFrameStyle::default()
        },
        ..SurfaceChromeStyle::default()
    });
    scene.runtime.focused_surface = Some(scene.application);
    scene.runtime.chrome_surfaces = vec![scene.application, scene.previewed];
    scene.runtime.retained_projection_pending = false;
}

#[derive(Clone, Copy, Debug)]
enum Client {
    /// The application's ordinary Present.
    Visible,
    /// A window outside the presentation order, as on another workspace.
    Hidden,
    /// The application's Present, held for a layout epoch.
    Held,
}

/// One cycle whose only client work is this Present.
fn present_cycle(
    scene: &mut PresentScene,
    outputs: &[HeadlessOutput],
    client: Client,
    focus: SurfaceId,
    layout: &[LayerSnapshot],
) {
    let handle = BufferHandle::from_raw(910);
    let presenting = match client {
        Client::Hidden => SurfaceId::new(9, 1),
        _ => scene.application,
    };
    let mut group = present_group(TransactionId::from_raw(910), presenting, handle);
    if matches!(client, Client::Held) {
        group.present_submissions[0].layout_disposition =
            crate::LiveProductionPresentDisposition::StageLayout {
                epoch: TransactionId::from_raw(77),
            };
    }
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
    let chrome = [scene.application, scene.previewed];
    scene
        .runtime
        .run_gpu_cycle_on_target(
            LiveProductionCycleRequest {
                batch: &batch,
                scene: &mut scene.scene,
                raised_surface: None,
                focused_surface: Some(focus),
                cursor_presentation: crate::LiveProductionCursorPresentation::Software(None),
                defer_frame: false,
                output_descriptors: outputs,
                native_scanout: None,
                wm_update: None,
                presentation_layout: layout,
                geometry_routed_surfaces: &[],
                chrome_surfaces: &chrome,
                indicator_publication: None,
                staged_cpu_buffer_handles: &[],
            },
            Some(&mut scene.target),
        )
        .unwrap();
}

fn assert_one_repaint_settles_it(scene: &mut PresentScene) {
    let queued = scene.target.queued_batches;
    assert!(
        scene
            .runtime
            .queue_retained_projection(&scene.scene, &mut scene.target)
            .unwrap()
    );
    assert!(scene.target.queued_batches > queued);
    assert!(!scene.runtime.retained_projection_pending);
}

#[test]
fn a_focus_change_beside_a_declined_present_still_owes_its_frame() {
    for client in [Client::Hidden, Client::Held] {
        let outputs = [outputs()[0]];
        let mut scene = desktop(&outputs);
        let quiet = scene.previewed;
        let unchanged = layout(&scene, &[]);
        present_cycle(&mut scene, &outputs, client, quiet, &unchanged);
        assert!(
            !scene.runtime.present_scheduler.has_in_flight(),
            "{client:?}"
        );
        assert!(scene.runtime.present_scheduler.has_queued(), "{client:?}");
        assert!(
            !scene.runtime.focus_frame_owed(Some(quiet)),
            "the owner runs no second cycle for it"
        );
        assert!(
            scene.runtime.retained_projection_pending,
            "{client:?}: nothing else will draw the new focus"
        );
        assert_one_repaint_settles_it(&mut scene);
        scene.target.teardown();
    }
}

#[test]
fn a_quiet_move_beside_a_declined_present_still_owes_its_frame() {
    let outputs = [outputs()[0]];
    let mut scene = desktop(&outputs);
    let (application, quiet) = (scene.application, scene.previewed);
    let moved = layout(&scene, &[(quiet, MOVED)]);
    present_cycle(&mut scene, &outputs, Client::Hidden, application, &moved);
    assert_eq!(committed(&scene, quiet), Some((MOVED, 1)));
    assert!(scene.runtime.retained_projection_pending);
    assert_one_repaint_settles_it(&mut scene);
    scene.target.teardown();
}

#[test]
fn a_declined_present_that_changes_nothing_owes_nothing() {
    let outputs = [outputs()[0]];
    let mut scene = desktop(&outputs);
    let application = scene.application;
    let unchanged = layout(&scene, &[]);
    present_cycle(
        &mut scene,
        &outputs,
        Client::Hidden,
        application,
        &unchanged,
    );
    assert!(!scene.runtime.retained_projection_pending);
    scene.target.teardown();
}

#[test]
fn an_earlier_present_in_flight_does_not_pay_for_a_later_change() {
    let outputs = [outputs()[0]];
    let (mut scene, transaction, _) = submitted_present();
    focus_settled(&mut scene);
    let quiet = scene.previewed;
    let moved = layout(&scene, &[(quiet, MOVED)]);
    let queued = scene.target.queued_batches;
    present_cycle(&mut scene, &outputs, Client::Hidden, quiet, &moved);
    assert_eq!(
        scene.runtime.present_scheduler.in_flight_transaction(),
        Some(transaction)
    );
    assert!(
        scene.runtime.retained_projection_pending,
        "that frame was composed with the old focus and place"
    );
    assert!(
        !scene
            .runtime
            .queue_retained_projection(&scene.scene, &mut scene.target)
            .unwrap()
    );
    assert_eq!(
        scene.target.queued_batches, queued,
        "the repaint must not replace the frame in flight"
    );
    let retired = flip(&mut scene).expect("its baseline is untouched");
    assert_eq!(retired.transaction, transaction);
    assert_one_repaint_settles_it(&mut scene);
    scene.target.teardown();
}

#[test]
fn a_visible_present_carries_the_change_on_every_output_it_draws() {
    for count in [1, 2] {
        let outputs = &outputs()[..count];
        let mut scene = desktop(outputs);
        let quiet = scene.previewed;
        let moved = layout(&scene, &[(quiet, MOVED)]);
        present_cycle(&mut scene, outputs, Client::Visible, quiet, &moved);
        assert_eq!(
            scene.runtime.present_scheduler.in_flight_transaction(),
            Some(TransactionId::from_raw(910))
        );
        assert_eq!(
            scene.runtime.retained_projection_pending,
            count == 2,
            "outputs={count}: only an output this Present does not draw owes a repaint"
        );
        scene.target.teardown();
    }
}

#[cfg(all(
    feature = "experimental-panel-loan",
    target_os = "linux",
    target_pointer_width = "64",
    target_has_atomic = "64"
))]
#[test]
fn client_present_with_a_retained_panel_sheet() {
    let outputs = [outputs()[0]];
    let output = outputs[0];
    let mut scene = desktop(&outputs);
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
    let focus = scene.application;
    let unchanged = layout(&scene, &[]);
    present_cycle(&mut scene, &outputs, Client::Visible, focus, &unchanged);
    assert_eq!(
        scene.runtime.present_scheduler.in_flight_transaction(),
        Some(TransactionId::from_raw(910))
    );
    scene.target.teardown();
}
