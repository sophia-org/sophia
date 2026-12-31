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

struct Opaque([u8; 32]);

impl BackgroundPixels for Opaque {
    fn size(&self) -> Size {
        Size {
            width: 4,
            height: 2,
        }
    }
    fn bytes(&self) -> &[u8] {
        &self.0
    }
    fn pixel_version(&self) -> std::num::NonZeroU64 {
        std::num::NonZeroU64::new(97).unwrap()
    }
}

fn internal_background() -> OutputSceneSnapshot {
    let mut scene = scene_with_background();
    scene.display_list.commands.remove(0);
    let pixels = std::sync::Arc::new(Opaque([255; 32]));
    scene
        .display_list
        .prepend_background(pixels.size(), pixels)
        .unwrap();
    scene
}

#[test]
fn mirrors_project_one_base_layer_without_a_shell_or_lock_identity() {
    let scene = internal_background();
    let targets = [
        target(1, 4, 2, OutputHeadMapping::Fit),
        target(2, 8, 4, OutputHeadMapping::Fit),
    ];
    let plans = build_output_head_plans(&scene, &targets).unwrap();
    assert_eq!(plans.len(), 2);
    for plan in &plans {
        let [
            HeadCompositorCommand::ContentImage(ref content),
            HeadCompositorCommand::Surface { .. },
        ] = plan
            .compositor
            .iter()
            .filter(|c| !matches!(c, HeadCompositorCommand::Background(_)))
            .cloned()
            .collect::<Vec<_>>()[..]
        else {
            panic!("background must precede the application")
        };
        assert_eq!(
            content.geometry,
            Rect {
                x: 0,
                y: 0,
                width: plan.native_size.width,
                height: plan.native_size.height
            }
        );
        assert_eq!(content.clip, content.geometry);
        assert_eq!(
            content.image.node,
            CompositorNodeId::Background {
                output: scene.output
            }
        );
        assert!(content.image.resource.shell().is_none());
        assert!(content.image.resource.identity().shell().is_none());
        let damage = head_output_damage_snapshot(plan);
        assert!(presented_session_lock_image(scene.output, &[Some(&damage)]).is_none());
    }
    assert!(opaque_plan(&scene).direct_scanout.is_eligible());
}

#[test]
fn background_cannot_stand_in_for_granted_content_or_be_raised() {
    let mut background = internal_background();
    let mut shell = scene_with_background();
    let rejects = |scene: &OutputSceneSnapshot| {
        assert!(matches!(
            build_head_composition_plan(scene, target(1, 4, 2, OutputHeadMapping::Fit)),
            Err(HeadCompositionPlanError::InvalidSnapshot)
        ));
    };
    background.display_list.commands.swap(0, 1);
    rejects(&background);
    background.display_list.commands.swap(0, 1);
    let CompositorDisplayCommand::ContentImage(a) = &mut background.display_list.commands[0] else {
        unreachable!()
    };
    let CompositorDisplayCommand::ContentImage(b) = &mut shell.display_list.commands[0] else {
        unreachable!()
    };
    std::mem::swap(&mut a.node, &mut b.node);
    rejects(&background);
    rejects(&shell);
    let mut other = internal_background();
    let CompositorDisplayCommand::ContentImage(image) = &mut other.display_list.commands[0] else {
        unreachable!()
    };
    image.node = CompositorNodeId::Background {
        output: OutputId::from_raw(2),
    };
    rejects(&other);
}
