use sophia_engine::*;
use sophia_protocol::*;
#[test]
fn neutral_tabs_are_inert_bounded_and_use_standard_gpu_primitives() {
    let group = PolicyTabGroup {
        output: OutputId::from_raw(1),
        group: 4,
        geometry: Rect {
            x: 0,
            y: 0,
            width: 101,
            height: 24,
        },
        focused: true,
        selected: Some(SurfaceId::new(1, 1)),
        members: vec![
            SurfaceId::new(1, 1),
            SurfaceId::new(2, 1),
            SurfaceId::new(3, 1),
        ],
    };
    let bar = tab_bar_projection(&group, 1, None);
    assert!(bar.targets.is_empty());
    let rects = bar
        .commands
        .iter()
        .filter_map(|c| {
            if let CompositorDisplayCommand::Rect(r) = c {
                Some(r.geometry)
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    assert_eq!(rects.iter().map(|r| r.width).sum::<i32>(), 101);
    assert_eq!(rects[1].x, rects[0].width);
    assert!(bar.commands.iter().all(|c| matches!(
        c,
        CompositorDisplayCommand::Rect(_) | CompositorDisplayCommand::Text(_)
    )));
    let mut changed = group.clone();
    changed.selected = Some(SurfaceId::new(2, 1));
    let mut commands = Vec::new();
    append_tab_bars(&mut commands, &[changed.clone()], 2, &[bar], group.output);
    assert_eq!(commands, tab_bar_projection(&changed, 2, None).commands);
}

#[test]
fn second_head_matches_the_retired_tab_pixels_before_enabling_root_space_input() {
    let output = OutputId::from_raw(2);
    let viewport = Rect {
        x: 1280,
        y: 80,
        width: 640,
        height: 400,
    };
    let group = PolicyTabGroup {
        output,
        group: 4,
        geometry: Rect {
            height: 24,
            ..viewport
        },
        focused: false,
        selected: None,
        members: Vec::new(),
    };
    let bar = tab_bar_projection(&group, 17, None);
    let scene = output_scene_snapshot_from_committed_in_view(
        output,
        1,
        viewport,
        &[],
        CompositorDisplayList {
            output,
            commands: bar.commands.clone(),
        },
        None,
    )
    .unwrap();
    let target = HeadRenderTarget {
        head: RenderHeadId::from_raw(2),
        output,
        target_generation: 1,
        native_size: Size {
            width: 1280,
            height: 800,
        },
        scale: 2,
        refresh_millihz: 60000,
        transform: OutputTransform::Normal,
        mapping: OutputHeadMapping::Fit,
    };
    let mut frame =
        head_output_damage_snapshot(&build_head_composition_plan(&scene, target).unwrap());
    assert_eq!(
        frame
            .compositor_display_list
            .rects()
            .next()
            .unwrap()
            .geometry,
        Rect {
            x: 0,
            y: 0,
            width: 1280,
            height: 48
        }
    );
    assert!(bar.presented_on_head(viewport, target, &frame));
    assert!(!tab_bar_projection(&group, 18, None).presented_on_head(viewport, target, &frame));
    let CompositorDisplayCommand::Text(label) = &mut frame.compositor_display_list.commands[1]
    else {
        panic!()
    };
    label.text.push('!');
    assert!(!bar.presented_on_head(viewport, target, &frame));
}
