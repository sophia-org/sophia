//! Visibility of an output image drawn before the application (t049).
use super::*;

fn scene_with_background() -> OutputSceneSnapshot {
    // Match the four-by-two resource so there is no image resampling.
    let mut scene = direct_scanout_scene();
    let size = Size {
        width: 4,
        height: 2,
    };
    let full = Rect {
        x: 0,
        y: 0,
        width: size.width,
        height: size.height,
    };
    scene.logical_viewport = full;
    scene.logical_damage = Region::single(full);
    let window = &mut scene.surfaces[0];
    window.geometry = full;
    window.clip = full;
    window.content = SurfaceContentSet::singleton(BufferSource::DmaBuf { handle: 77 }, size);
    window.damage = Region::single(full);

    let image = CompositorContentImage {
        node: CompositorNodeId::ShellContent {
            grant: ContentGrant {
                connection_epoch: 7,
                content_grant_epoch: 9,
            },
            output: scene.output,
            candidate: 17,
            surface: 0,
            placement: 0,
        },
        generation: 1,
        output_size_px: size,
        geometry_px: full,
        size_px: size,
        stride: 16,
        format: u32::from_le_bytes(*b"AR24"),
        resource: content_resource().into(),
    };
    scene
        .display_list
        .commands
        .insert(0, CompositorDisplayCommand::ContentImage(image));
    scene
}

fn opaque_plan(scene: &OutputSceneSnapshot) -> HeadCompositionPlan {
    build_output_head_plans_with_source_opacity(
        scene,
        &[target(1, 4, 2, OutputHeadMapping::Fit)],
        &|_| true,
    )
    .unwrap()
    .remove(0)
}

fn assert_visible_below_window(scene: &OutputSceneSnapshot, plan: &HeadCompositionPlan) {
    assert!(!plan.direct_scanout.is_eligible());
    let mut commands = plan
        .compositor
        .iter()
        .filter(|c| !matches!(c, HeadCompositorCommand::Background(_)));
    assert!(
        matches!(commands.next(), Some(HeadCompositorCommand::ContentImage(image))
        if image.clip == scene.logical_viewport && image.geometry == scene.logical_viewport)
    );
    assert!(
        matches!(commands.next(), Some(HeadCompositorCommand::Surface { surface })
        if *surface == scene.surfaces[0].surface)
    );
    assert!(commands.next().is_none());
}

#[test]
fn fullscreen_dma_buf_hides_the_background_until_the_window_shrinks() {
    let mut scene = scene_with_background();
    let fullscreen = opaque_plan(&scene);
    assert!(
        !fullscreen
            .compositor
            .iter()
            .any(|c| matches!(c, HeadCompositorCommand::ContentImage(_)))
    );
    assert_eq!(fullscreen.direct_scanout, DirectScanoutVerdict::Eligible);

    let window = &mut scene.surfaces[0];
    window.geometry.width = 3;
    window.clip = window.geometry;
    window.content = SurfaceContentSet::singleton(
        BufferSource::DmaBuf { handle: 78 },
        Size {
            width: 3,
            height: 2,
        },
    );
    window.committed_generation += 1;
    window.damage = Region::single(window.geometry);
    scene.scene_generation += 1;
    let revealed = opaque_plan(&scene);
    assert_visible_below_window(&scene, &revealed);
    let before = head_output_damage_snapshot(&fullscreen);
    let after = head_output_damage_snapshot(&revealed);
    let (damage, causes) = output_frame_damage_with_causes(Some(&before), &after).unwrap();
    assert!(causes.contains(OutputDamageCause::Compositor));
    assert!(damage.rects.contains(&scene.logical_viewport));
    assert!(
        output_frame_damage(Some(&after), &after)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn a_clip_or_translucency_keeps_the_background_visible() {
    let mut clipped = scene_with_background();
    clipped.surfaces[0].clip.width -= 1;
    assert_visible_below_window(&clipped, &opaque_plan(&clipped));
    let mut translucent = scene_with_background();
    translucent.surfaces[0].opacity_millis = 999;
    assert_visible_below_window(&translucent, &opaque_plan(&translucent));
}

#[test]
fn an_unknown_pixel_format_cannot_hide_the_background() {
    let scene = scene_with_background();
    assert_eq!(scene.surfaces[0].opacity_millis, 1_000);
    let target = target(1, 4, 2, OutputHeadMapping::Fit);
    assert_visible_below_window(
        &scene,
        &build_head_composition_plan(&scene, target).unwrap(),
    );
    assert_visible_below_window(
        &scene,
        &build_output_head_plans(&scene, &[target]).unwrap()[0],
    );
    let plans = build_output_head_plans_with_source_opacity(&scene, &[target], &|_| false).unwrap();
    assert_visible_below_window(&scene, &plans[0]);
}

#[test]
fn a_preview_only_source_cannot_cover_the_background() {
    let mut scene = scene_with_background();
    let source = &scene.surfaces[0];
    let preview = Rect {
        width: 2,
        height: 1,
        ..scene.logical_viewport
    };
    scene.display_list.commands[1] =
        CompositorDisplayCommand::SurfaceInstance(CompositorSurfaceInstance {
            owner_epoch: 1,
            id: 1,
            generation: 1,
            source: source.surface,
            source_generation: source.committed_generation,
            destination: preview,
            clip: preview,
            opacity_millis: 1_000,
        });
    let plan = opaque_plan(&scene);
    assert!(!plan.direct_scanout.is_eligible());
    assert!(
        plan.compositor
            .iter()
            .any(|cmd| matches!(cmd, HeadCompositorCommand::ContentImage(_)))
    );
    assert!(
        plan.compositor
            .iter()
            .any(|cmd| matches!(cmd, HeadCompositorCommand::SurfaceInstance(_)))
    );
    assert!(head_output_damage_snapshot(&plan).surfaces.is_empty());
}

#[test]
fn even_an_opaque_frame_cannot_hide_an_image_above_it() {
    let mut scene = scene_with_background();
    scene.display_list.commands.swap(0, 1);
    let plan = opaque_plan(&scene);
    assert!(matches!(
        plan.compositor.last(),
        Some(HeadCompositorCommand::ContentImage(_))
    ));
    assert!(!plan.direct_scanout.is_eligible());
}
