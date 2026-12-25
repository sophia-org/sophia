use super::*;

#[test]
fn deferred_replacement_keeps_retired_application_lease_eligibility_until_install() {
    let outputs = outputs();
    let output = outputs[0].id;
    let mut runtime = LiveProductionVisualRuntime::new(&outputs, None).unwrap();
    let mut scene = LiveProductionCpuScene::new(outputs[0].size);
    let surface = SurfaceId::new(91, 1);
    commit_cpu_surface(&mut runtime, &mut scene, surface, 91, 1, rect(0, 0, 32, 16));
    runtime.presentation_order = vec![surface];
    runtime.surface_outputs.insert(surface, output);
    let mut target = MirroredTarget::new(&outputs);
    let retire = |runtime: &mut LiveProductionVisualRuntime, target: &mut MirroredTarget| {
        let frames = runtime
            .retained_output_head_composition_frames(&scene, &*target)
            .unwrap();
        target
            .queue_retained_batch(frames, &BTreeSet::new())
            .unwrap();
        target.install(output).unwrap();
        target.prepare(output);
        target.flip(output, 0);
        target.flip(output, 1);
        runtime.publish_presented_input_layers(target);
    };
    retire(&mut runtime, &mut target);
    // This is the same eligibility predicate used by the session's lease
    // recheck, fed by the real retired production projection rather than a
    // manually retained application layer.
    assert!(sophia_engine::scene_contains_input_surface(
        &runtime.input_projections()[0].layers,
        surface
    ));
    let replacement = published(
        1,
        vec![presentation_output(
            output,
            PolicyPresentationMode::ReplaceApplications,
        )],
        vec![],
        vec![region(
            output,
            1,
            0,
            PolicyPresentationRegionRole::Backdrop,
            rect(0, 0, 64, 32),
            rect(0, 0, 64, 32),
        )],
    );
    // Session owns the deferral (covered by its install-boundary control).
    // Other frame service while a capture is held must keep the old eligibility.
    runtime.validate_policy_presentation(&replacement).unwrap();
    runtime.publish_presented_input_layers(&target);
    assert!(sophia_engine::scene_contains_input_surface(
        &runtime.input_projections()[0].layers,
        surface
    ));
    assert!(runtime.input_projections()[0].policy_publication.is_none());
    runtime
        .set_policy_presentation(Some(replacement), &scene, None)
        .unwrap();
    assert!(sophia_engine::scene_contains_input_surface(
        &runtime.input_projections()[0].layers,
        surface
    ));
    retire(&mut runtime, &mut target);
    assert!(!sophia_engine::scene_contains_input_surface(
        &runtime.input_projections()[0].layers,
        surface
    ));
    assert!(runtime.input_projections()[0].policy_publication.is_some());
    target.teardown();
}

#[test]
fn input_publication_comes_from_all_completed_heads_not_the_requested_getter() {
    let outputs = outputs();
    let output = outputs[0].id;
    let mut runtime = LiveProductionVisualRuntime::new(&outputs, None).unwrap();
    let scene = LiveProductionCpuScene::new(outputs[0].size);
    let mut target = MirroredTarget::new(&outputs);
    let publication = |generation| {
        published(
            generation,
            vec![presentation_output(
                output,
                PolicyPresentationMode::ReplaceApplications,
            )],
            vec![],
            vec![region(
                output,
                1,
                0,
                PolicyPresentationRegionRole::Backdrop,
                rect(0, 0, 64, 32),
                rect(0, 0, 64, 32),
            )],
        )
    };
    runtime
        .set_policy_presentation(Some(publication(1)), &scene, None)
        .unwrap();
    let queue = |runtime: &LiveProductionVisualRuntime, target: &mut MirroredTarget| {
        let frames = runtime
            .retained_output_head_composition_frames(&scene, &*target)
            .unwrap();
        target
            .queue_retained_batch(frames, &BTreeSet::new())
            .unwrap();
        target.install(output).unwrap();
        target.prepare(output);
    };
    queue(&runtime, &mut target);
    runtime
        .set_policy_presentation(Some(publication(2)), &scene, None)
        .unwrap();
    runtime.publish_presented_input_layers(&target);
    assert!(runtime.input_projections()[0].policy_publication.is_none());
    target.flip(output, 1);
    runtime.publish_presented_input_layers(&target);
    assert!(runtime.input_projections()[0].policy_publication.is_none());
    target.flip(output, 0);
    runtime.publish_presented_input_layers(&target);
    let first = runtime.input_projections()[0].clone();
    assert_eq!(first.policy_publication.as_ref().unwrap().generation, 1);
    assert_eq!(
        runtime
            .policy_presentation()
            .unwrap()
            .presentation
            .generation,
        2
    );
    runtime.publish_presented_input_layers(&target);
    assert_eq!(runtime.input_projections()[0], first);
    queue(&runtime, &mut target);
    target.flip(output, 0);
    runtime.publish_presented_input_layers(&target);
    assert!(
        runtime.input_projections()[0].policy_visible,
        "old mirror pixels still shield input"
    );
    assert!(!runtime.input_projections()[0].frame_completed);
    assert!(runtime.input_projections()[0].policy_publication.is_none());
    target.flip(output, 1);
    runtime.publish_presented_input_layers(&target);
    let second = runtime.input_projections()[0].clone();
    assert_eq!(second.policy_publication.as_ref().unwrap().generation, 2);
    assert!(second.epoch > first.epoch);
    runtime.set_policy_presentation(None, &scene, None).unwrap();
    runtime.publish_presented_input_layers(&target);
    assert_eq!(runtime.input_projections()[0], second);
    queue(&runtime, &mut target);
    target.flip(output, 0);
    runtime.publish_presented_input_layers(&target);
    assert!(
        runtime.input_projections()[0].policy_visible,
        "primary withdrawal cannot uncover old mirror pixels"
    );
    assert!(!runtime.input_projections()[0].frame_completed);
    assert!(runtime.input_projections()[0].policy_publication.is_none());
    target.flip(output, 1);
    runtime.publish_presented_input_layers(&target);
    assert!(runtime.input_projections()[0].policy_publication.is_none());
    assert!(!runtime.input_projections()[0].policy_visible);
    assert!(runtime.input_projections()[0].frame_completed);
    assert!(runtime.input_projections()[0].epoch > second.epoch);
    target.teardown();
}

/// A window wider than its output runs on over the neighbour's part of the
/// desktop. Its own output draws the visible part and takes the pointer there;
/// the neighbour, though it has presented a frame, does neither.
#[test]
fn a_too_wide_window_is_drawn_and_pointed_at_only_on_its_own_output() {
    let outputs = outputs();
    let [first, second] = outputs.map(|output| output.id);
    let mut runtime = LiveProductionVisualRuntime::new(&outputs, None).unwrap();
    let mut scene = LiveProductionCpuScene::new(outputs[0].size);
    let surface = SurfaceId::new(91, 1);
    let window = rect(8, 4, 96, 20);
    let edge = outputs[0].size.width;
    assert_eq!(
        runtime.outputs.logical_viewport(second),
        Some(rect(edge, 0, 64, 32))
    );
    assert!(window.width > edge && window.x + window.width > edge);
    commit_cpu_surface(&mut runtime, &mut scene, surface, 91, 1, window);
    runtime.presentation_order = vec![surface];
    runtime.surface_outputs.insert(surface, first);

    let mut target = MirroredTarget::new(&outputs);
    let frames = runtime
        .retained_output_head_composition_frames(&scene, &target)
        .unwrap();
    // Contents only: the window's frame is drawn as solids.
    let contents = |output| {
        let (_, heads) = frames.iter().find(|(id, _)| *id == output).unwrap();
        assert_eq!(heads.len(), 2);
        heads
            .iter()
            .flat_map(|head| &head.frame.layers)
            .filter_map(|layer| match layer {
                LiveOwnedMixedCompositionLayer::Cpu { placement, .. } => {
                    Some((placement.target, placement.clip))
                }
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let clipped = rect(window.x, window.y, edge - window.x, window.height);
    assert_eq!(contents(first), vec![(window, Some(clipped)); 2]);
    assert!(contents(second).is_empty());
    // The display list also carries the window's frame, before any background.
    let list = runtime
        .display_list_for_output(
            second,
            runtime.outputs.logical_viewport(second).unwrap(),
            runtime.committed_surfaces(),
            &runtime.presentation_order,
        )
        .unwrap();
    assert!(list.commands.is_empty(), "{:?}", list.commands);

    target
        .queue_retained_batch(frames, &BTreeSet::new())
        .unwrap();
    target.drain();
    runtime.publish_presented_input_layers(&target);
    assert!(target.presented_frame(second).is_some());
    let hit = |index: usize, x: i32| {
        sophia_engine::hit_test_scene_surface_for_input(
            &sophia_protocol::InputEventPacket {
                serial: 1,
                seat: sophia_protocol::SeatId::from_raw(1),
                device: sophia_protocol::DeviceId::from_raw(1),
                time_msec: 1,
                kind: sophia_protocol::InputEventKind::PointerMotion,
                global_position: Some(sophia_protocol::Point {
                    x: f64::from(x),
                    y: 10.0,
                }),
                target_surface: None,
                local_position: None,
            },
            &runtime.input_projections()[index].layers,
        )
        .target_surface
    };
    assert_eq!(runtime.input_projections()[0].output, first);
    assert_eq!(runtime.input_projections()[1].output, second);
    assert_eq!(hit(0, edge - 1), Some(surface));
    // The window's rectangle does cover this point. Only the neighbour's own
    // list keeps it from answering there.
    assert_eq!(hit(0, edge), Some(surface));
    assert_eq!(hit(1, edge), None);
    target.teardown();
}
