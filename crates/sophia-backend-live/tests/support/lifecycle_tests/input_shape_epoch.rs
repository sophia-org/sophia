//! The input epoch names what a pointer can hit. XTEST and the desktop files
//! keep a copy for as long as it stays the same, so it has to move when only a
//! window's input shape does, and never repeat across an output replacement.
use super::presentation_instances::{commit_shaped_cpu_surface, rect};
use super::*;

const WINDOW: SurfaceId = SurfaceId::new(71, 1);

/// Commit the window again, the same size and place, with this input shape,
/// which Session tells the runtime when the draw arrives.
fn draw(
    runtime: &mut LiveProductionVisualRuntime,
    scene: &mut LiveProductionCpuScene,
    generation: u64,
    shape: Rect,
) {
    runtime.observe_input_regions([(WINDOW, Some(Region::single(shape)))]);
    commit_shaped_cpu_surface(
        runtime,
        scene,
        WINDOW,
        71,
        generation,
        rect(0, 0, 32, 16),
        Some(Region::single(shape)),
    );
}

/// What a pointer over the window's right half hits.
fn right_half(projection: &LivePresentedInputProjection) -> Option<SurfaceId> {
    let event = sophia_protocol::InputEventPacket {
        serial: 1,
        seat: sophia_protocol::SeatId::from_raw(1),
        device: sophia_protocol::DeviceId::from_raw(1),
        time_msec: 1,
        kind: sophia_protocol::InputEventKind::PointerMotion,
        global_position: Some(sophia_protocol::Point { x: 24.0, y: 8.0 }),
        target_surface: None,
        local_position: None,
    };
    sophia_engine::hit_test_scene_surface_for_input(&event, &projection.layers).target_surface
}

/// Present every output's current scene on both of its heads.
fn present(
    runtime: &mut LiveProductionVisualRuntime,
    scene: &LiveProductionCpuScene,
    target: &mut MirroredTarget,
    outputs: &[HeadlessOutput],
) {
    let frames = runtime
        .retained_output_head_composition_frames(scene, &*target)
        .unwrap();
    target
        .queue_retained_batch(frames, &BTreeSet::new())
        .unwrap();
    for output in outputs {
        target.install(output.id).unwrap();
        target.prepare(output.id);
        target.flip(output.id, 0);
        target.flip(output.id, 1);
    }
    runtime.publish_presented_input_layers(target);
}

#[test]
fn a_shape_only_commit_moves_the_committed_input_epoch() {
    let outputs = &outputs()[..1];
    let mut runtime = LiveProductionVisualRuntime::new(outputs, None).unwrap();
    let mut scene = LiveProductionCpuScene::new(outputs[0].size);
    runtime.presentation_order = vec![WINDOW];
    let mut publish = |generation, shape| {
        draw(&mut runtime, &mut scene, generation, shape);
        runtime.publish_committed_input_layers();
        runtime.input_projections()[0].clone()
    };

    let left = publish(1, rect(0, 0, 16, 16));
    assert_eq!(right_half(&left), None);
    let repainted = publish(2, rect(0, 0, 16, 16));
    assert_eq!(repainted.epoch, left.epoch, "a repaint alone keeps it");

    let whole = publish(3, rect(0, 0, 32, 16));
    assert_eq!(
        right_half(&whole),
        Some(WINDOW),
        "the list has the new shape"
    );
    assert_ne!(whole.epoch, left.epoch, "a new target needs a new epoch");
}

#[test]
fn a_shape_only_commit_moves_the_presented_input_epoch() {
    let outputs = &outputs()[..1];
    let mut runtime = LiveProductionVisualRuntime::new(outputs, None).unwrap();
    let mut scene = LiveProductionCpuScene::new(outputs[0].size);
    let mut target = MirroredTarget::new(outputs);
    runtime.presentation_order = vec![WINDOW];
    runtime.surface_outputs.insert(WINDOW, outputs[0].id);
    draw(&mut runtime, &mut scene, 1, rect(0, 0, 16, 16));
    present(&mut runtime, &scene, &mut target, outputs);
    let left = runtime.input_projections()[0].clone();
    runtime.publish_presented_input_layers(&target);
    let unchanged = runtime.input_projections()[0].clone();

    // The same retired frame is still on screen; only the shape is new.
    draw(&mut runtime, &mut scene, 2, rect(0, 0, 32, 16));
    runtime.publish_presented_input_layers(&target);
    let whole = runtime.input_projections()[0].clone();
    target.teardown();

    assert_eq!(right_half(&left), None);
    assert_eq!(unchanged.epoch, left.epoch, "publishing alone keeps it");
    assert_eq!(
        right_half(&whole),
        Some(WINDOW),
        "the list has the new shape"
    );
    assert_ne!(whole.epoch, left.epoch, "a new target needs a new epoch");
}

#[test]
fn a_reversed_output_proposal_keeps_input_on_the_display_that_presented_it() {
    let outputs = outputs();
    let mut runtime = LiveProductionVisualRuntime::new(&outputs, None).unwrap();
    let mut scene = LiveProductionCpuScene::new(outputs[0].size);
    let mut target = MirroredTarget::new(&outputs);
    runtime.presentation_order = vec![WINDOW];
    runtime.surface_outputs.insert(WINDOW, outputs[0].id);
    draw(&mut runtime, &mut scene, 1, rect(0, 0, 32, 16));
    present(&mut runtime, &scene, &mut target, &outputs);
    target.teardown();

    let reversed = [outputs[1], outputs[0]];
    let viewports = [
        (outputs[1].id, rect(64, 0, 64, 32)),
        (outputs[0].id, rect(0, 0, 64, 32)),
    ];
    let mut target = MirroredTarget::new(&reversed);
    runtime
        .rebind_applied_topology_on(&mut target, &reversed, &viewports)
        .unwrap();
    present(&mut runtime, &scene, &mut target, &reversed);
    target.teardown();

    let hit = |id| {
        let row = runtime
            .input_projections()
            .iter()
            .find(|row| row.output == id)
            .unwrap();
        right_half(row)
    };
    assert_eq!(hit(outputs[0].id), Some(WINDOW));
    assert_eq!(hit(outputs[1].id), None);
}

/// Two replacements with no publication between them, as one owner pass can
/// make: the output leaves and returns under its own ID.
#[test]
fn an_output_that_returns_in_one_pass_never_repeats_its_epoch() {
    let outputs = outputs();
    let mut runtime = LiveProductionVisualRuntime::new(&outputs, None).unwrap();
    let mut scene = LiveProductionCpuScene::new(outputs[0].size);
    let mut target = MirroredTarget::new(&outputs);
    runtime.presentation_order = vec![WINDOW];
    runtime.surface_outputs.insert(WINDOW, outputs[0].id);
    draw(&mut runtime, &mut scene, 1, rect(0, 0, 32, 16));
    present(&mut runtime, &scene, &mut target, &outputs);
    let before = runtime.input_projections()[0].clone();

    for kept in [&outputs[1..], &outputs[..1]] {
        target.teardown();
        target = MirroredTarget::new(kept);
        let viewports = [(kept[0].id, rect(0, 0, 64, 32))];
        runtime
            .rebind_applied_topology_on(&mut target, kept, &viewports)
            .unwrap();
    }
    let returned = runtime.input_projections()[0].clone();
    present(&mut runtime, &scene, &mut target, &outputs[..1]);
    let shown = runtime.input_projections()[0].clone();
    target.teardown();

    assert_eq!(right_half(&before), Some(WINDOW));
    assert_eq!(returned.output, before.output);
    assert!(returned.layers.is_empty(), "nothing is presented yet");
    assert!(returned.epoch > before.epoch);
    assert_eq!(right_half(&shown), Some(WINDOW));
    assert!(shown.epoch > returned.epoch);
}

/// A rolled back output change rebinds the outputs it started with. The window
/// is still on screen, but a click finds it only after another retired frame.
#[test]
fn a_rebind_to_the_same_outputs_hides_the_window_until_a_frame_retires() {
    let outputs = &outputs()[..1];
    let mut runtime = LiveProductionVisualRuntime::new(outputs, None).unwrap();
    let mut scene = LiveProductionCpuScene::new(outputs[0].size);
    let mut target = MirroredTarget::new(outputs);
    runtime.presentation_order = vec![WINDOW];
    runtime.surface_outputs.insert(WINDOW, outputs[0].id);
    draw(&mut runtime, &mut scene, 1, rect(0, 0, 32, 16));
    present(&mut runtime, &scene, &mut target, outputs);
    let before = right_half(&runtime.input_projections()[0]);

    target.teardown();
    target = MirroredTarget::new(outputs);
    runtime
        .rebind_applied_topology_on(&mut target, outputs, &[(outputs[0].id, rect(0, 0, 64, 32))])
        .unwrap();
    let rebound = right_half(&runtime.input_projections()[0]);
    present(&mut runtime, &scene, &mut target, outputs);
    let repainted = right_half(&runtime.input_projections()[0]);
    target.teardown();

    assert_eq!(before, Some(WINDOW));
    assert_eq!(rebound, None, "nothing is presented yet");
    assert_eq!(repainted, Some(WINDOW));
}

/// One output that shows the window with its left half taking the pointer.
fn shown() -> (LiveProductionVisualRuntime, LiveProductionCpuScene) {
    let outputs = &outputs()[..1];
    let mut runtime = LiveProductionVisualRuntime::new(outputs, None).unwrap();
    let mut scene = LiveProductionCpuScene::new(outputs[0].size);
    runtime.presentation_order = vec![WINDOW];
    draw(&mut runtime, &mut scene, 1, rect(0, 0, 16, 16));
    runtime.publish_committed_input_layers();
    (runtime, scene)
}

fn everywhere() -> Option<Region> {
    Some(Region::single(rect(0, 0, 32, 16)))
}

/// A shape takes effect on the frame that is on screen: nothing is drawn,
/// committed or presented between the two looks (t404).
#[test]
fn a_shape_alone_takes_effect_on_the_frame_on_screen() {
    let outputs = &outputs()[..1];
    let mut runtime = LiveProductionVisualRuntime::new(outputs, None).unwrap();
    let mut scene = LiveProductionCpuScene::new(outputs[0].size);
    let mut target = MirroredTarget::new(outputs);
    runtime.presentation_order = vec![WINDOW];
    runtime.surface_outputs.insert(WINDOW, outputs[0].id);
    draw(&mut runtime, &mut scene, 1, rect(0, 0, 16, 16));
    present(&mut runtime, &scene, &mut target, outputs);
    let left = runtime.input_projections()[0].clone();

    runtime.observe_input_regions([(WINDOW, None)]);
    let whole = runtime.input_projections()[0].clone();
    runtime.publish_presented_input_layers(&target);
    let published = runtime.input_projections()[0].clone();
    target.teardown();

    assert_eq!(right_half(&left), None);
    assert_eq!(right_half(&whole), Some(WINDOW));
    assert_eq!(whole.epoch, left.epoch + 1);
    assert_eq!(whole.layers[0].source, left.layers[0].source);
    assert_eq!(whole.layers[0].generation, left.layers[0].generation);
    assert_eq!(published.epoch, whole.epoch, "the next look finds the same");
}

/// A window whose pixels are the client's own GPU buffer has nothing to
/// upload and nothing to redraw, and is shaped all the same.
#[test]
fn a_shape_alone_takes_effect_on_a_gpu_window() {
    let (mut runtime, _scene) = shown();
    let size = Size {
        width: 32,
        height: 16,
    };
    let transaction = SurfaceTransaction {
        transaction: TransactionId::from_raw(71_002),
        authority: AuthorityKind::SophiaX,
        surface: WINDOW,
        namespace: None,
        target_geometry: rect(0, 0, 32, 16),
        presentation_extent: size,
        content: SurfaceContentSet::singleton(BufferSource::DmaBuf { handle: 72 }, size),
        damage: Region::single(rect(0, 0, 32, 16)),
        readiness: SurfaceTransactionReadiness::Ready,
        timeout_msec: 250,
        previous_committed_generation: 1,
        input_region: None,
    };
    runtime
        .prepare_authority_transactions(transaction.transaction, &[transaction], &[])
        .unwrap();
    runtime.publish_committed_input_layers();
    let left = runtime.input_projections()[0].clone();
    assert_eq!(left.layers[0].source, BufferSource::DmaBuf { handle: 72 });
    assert_eq!(right_half(&left), None);

    runtime.observe_input_regions([(WINDOW, everywhere())]);
    let whole = &runtime.input_projections()[0];
    assert_eq!(right_half(whole), Some(WINDOW));
    assert_eq!(whole.layers[0].source, left.layers[0].source);
}

/// A draw waits behind its fence with the shape of its own time while the
/// client shapes the window again. Letting it go brings nothing back.
#[test]
fn a_draw_that_waited_does_not_restore_an_older_shape() {
    let (mut runtime, mut scene) = shown();
    runtime.observe_input_regions([(WINDOW, everywhere())]);
    commit_shaped_cpu_surface(
        &mut runtime,
        &mut scene,
        WINDOW,
        71,
        2,
        rect(0, 0, 32, 16),
        Some(Region::single(rect(0, 0, 16, 16))),
    );
    runtime.publish_committed_input_layers();
    assert_eq!(right_half(&runtime.input_projections()[0]), Some(WINDOW));
}

/// However often a client shapes its window, one region is kept for it, and
/// one that is equal to the present one is no change.
#[test]
fn many_shapes_keep_one_region_and_an_equal_one_keeps_the_epoch() {
    let (mut runtime, _scene) = shown();
    let first = runtime.input_projections()[0].epoch;
    let many = |last: Rect| {
        (0..1_000)
            .map(|step| rect(0, 0, 1 + step % 32, 16))
            .chain([last])
            .map(|shape| (WINDOW, Some(Region::single(shape))))
    };

    runtime.observe_input_regions(many(rect(0, 0, 32, 16)));
    assert_eq!(runtime.input_regions.len(), 1);
    assert_eq!(runtime.input_projections()[0].epoch, first + 1);

    for _ in 0..1_000 {
        runtime.observe_input_regions([(WINDOW, everywhere())]);
    }
    assert_eq!(runtime.input_regions.len(), 1);
    assert_eq!(runtime.input_projections()[0].epoch, first + 1);

    runtime.observe_input_regions([(WINDOW, None)]);
    assert!(
        runtime.input_regions.is_empty(),
        "an unset shape keeps nothing"
    );
}

/// The shape ends with its window: another one under the same index starts
/// without it.
#[test]
fn a_removed_window_leaves_no_shape_to_its_successor() {
    let (mut runtime, mut scene) = shown();
    runtime
        .prepare_authority_transactions(TransactionId::from_raw(71_900), &[], &[WINDOW])
        .unwrap();
    assert!(runtime.input_regions.is_empty());

    let successor = SurfaceId::new(WINDOW.index(), 2);
    runtime.presentation_order = vec![successor];
    commit_shaped_cpu_surface(
        &mut runtime,
        &mut scene,
        successor,
        73,
        1,
        rect(0, 0, 32, 16),
        None,
    );
    runtime.publish_committed_input_layers();
    assert_eq!(right_half(&runtime.input_projections()[0]), Some(successor));
}

/// The window became smaller between the shape and the draw. Its size still
/// cuts the shape: nothing answers beside it.
#[test]
fn a_smaller_window_cuts_the_shape_it_was_given_before() {
    let (mut runtime, mut scene) = shown();
    runtime.observe_input_regions([(WINDOW, everywhere())]);
    assert_eq!(right_half(&runtime.input_projections()[0]), Some(WINDOW));
    commit_shaped_cpu_surface(
        &mut runtime,
        &mut scene,
        WINDOW,
        71,
        2,
        rect(0, 0, 16, 16),
        everywhere(),
    );
    runtime.publish_committed_input_layers();
    assert_eq!(right_half(&runtime.input_projections()[0]), None);
}
