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

fn plan(scene: &OutputSceneSnapshot) -> HeadCompositionPlan {
    build_head_composition_plan(scene, target(1, 4, 2, OutputHeadMapping::Fit)).unwrap()
}

fn assert_visible_below_window(scene: &OutputSceneSnapshot) {
    let plan = plan(scene);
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
    let fullscreen = plan(&scene);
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
    assert_visible_below_window(&scene);
}

#[test]
fn a_clip_or_translucency_keeps_the_background_visible() {
    let mut clipped = scene_with_background();
    clipped.surfaces[0].clip.width -= 1;
    assert_visible_below_window(&clipped);
    let mut translucent = scene_with_background();
    translucent.surfaces[0].opacity_millis = 999;
    assert_visible_below_window(&translucent);
}
