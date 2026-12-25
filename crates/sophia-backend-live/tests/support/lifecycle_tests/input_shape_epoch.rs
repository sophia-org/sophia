//! The input epoch names what a pointer can hit. XTEST and the desktop files
//! keep a copy for as long as it stays the same, so it has to move when only a
//! window's input shape does, and never repeat across an output replacement.
use super::presentation_instances::{commit_shaped_cpu_surface, rect};
use super::*;

const WINDOW: SurfaceId = SurfaceId::new(71, 1);

/// Commit the window again, the same size and place, with this input shape.
fn draw(
    runtime: &mut LiveProductionVisualRuntime,
    scene: &mut LiveProductionCpuScene,
    generation: u64,
    shape: Rect,
) {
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

    // The shape comes from the commit, so it arrives with the next publication
    // even though the same retired frame is still on screen.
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
