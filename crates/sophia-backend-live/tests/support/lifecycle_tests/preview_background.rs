//! Workspace previews share the output's wallpaper. The recent-window
//! overlay darkens the current desktop, including any visible wallpaper.
use super::super::presentation_instances::{presentation_output, published, rect, region};
use super::*;

fn wallpaper(
    runtime: &mut LiveProductionVisualRuntime,
    output: HeadlessOutput,
    budget: &ImageBudget,
) {
    let mut bytes = vec![255; BYTES as usize];
    for pixel in bytes[BYTES as usize / 2..].as_chunks_mut::<4>().0 {
        pixel.copy_from_slice(&[100, 50, 0, 255]);
    }
    let image = LiveBackgroundImage::reserve(budget, output.size)
        .unwrap()
        .finish(validated(bytes.into_boxed_slice()))
        .unwrap();
    let target = runtime.background_target(output.id).unwrap();
    runtime.replace_background(&target, 1, Some(image)).unwrap();
}

#[test]
fn overview_scales_the_same_wallpaper_into_each_frame_and_crops_at_the_screen_edge() {
    let output = outputs()[0];
    let mut runtime = LiveProductionVisualRuntime::new(&[output], None).unwrap();
    let mut scene = LiveProductionCpuScene::new(output.size);
    let budget = ImageBudget::new(BYTES);
    wallpaper(&mut runtime, output, &budget);
    let id = output.id;
    let cover = rect(0, 0, 64, 32);
    let middle = rect(16, 8, 32, 16);
    let top = rect(16, -10, 32, 16);
    let policy = published(
        1,
        vec![presentation_output(
            id,
            PolicyPresentationMode::ReplaceApplications,
        )],
        vec![],
        vec![
            region(
                id,
                1,
                0,
                PolicyPresentationRegionRole::Backdrop,
                cover,
                cover,
            ),
            region(
                id,
                2,
                1,
                PolicyPresentationRegionRole::Frame,
                middle,
                middle,
            ),
            region(
                id,
                3,
                2,
                PolicyPresentationRegionRole::Frame,
                top,
                rect(0, 0, 64, 6),
            ),
        ],
    );
    runtime
        .set_policy_presentation(Some(policy), &scene, None)
        .unwrap();
    let overview = list(&runtime, id);
    let frame = scene
        .compose_display_list(output, &[], &overview, None)
        .unwrap();
    let pixel = |x: usize, y: usize| {
        let offset = (y * 64 + x) * 4;
        &frame.frame.bytes[offset..offset + 3]
    };
    assert_eq!(pixel(4, 17), [38; 3]);
    assert_eq!(pixel(32, 12), [255; 3]);
    assert_eq!(pixel(32, 20), [100, 50, 0]);
    // Only the bottom of the preceding workspace fits on screen.
    assert_eq!(pixel(32, 2), [100, 50, 0]);
    let target = MirroredTarget::new(&[output]);
    let native = runtime
        .retained_output_head_composition_frames(&scene, &target)
        .unwrap();
    assert_eq!(native[0].1.len(), 2);
    for head in &native[0].1 {
        let copies = head
            .frame
            .layers
            .iter()
            .filter_map(|layer| match layer {
                LiveOwnedMixedCompositionLayer::Cpu { buffer, placement }
                    if matches!(buffer.bytes, LiveCpuPixelStorage::Background(_)) =>
                {
                    Some((buffer.handle, placement.target, placement.clip))
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(copies.len(), 3);
        assert_eq!(copies[1], (copies[0].0, middle, Some(middle)));
        assert_eq!(copies[2], (copies[0].0, top, Some(rect(16, 0, 32, 6))));
    }
    assert_eq!(budget.used(), BYTES);
    runtime
        .set_session_lock_on::<MirroredTarget>(
            Some(SessionLockCover::fill(SessionLockEpoch::FIRST, RGB)),
            &scene,
            None,
        )
        .unwrap();
    assert_eq!(list(&runtime, id).content_images().count(), 0);
}

#[test]
fn alt_tab_dims_the_desktop_and_withdrawal_restores_it() {
    let output = outputs()[0];
    let mut runtime = LiveProductionVisualRuntime::new(&[output], None).unwrap();
    let mut scene = LiveProductionCpuScene::new(output.size);
    wallpaper(&mut runtime, output, &ImageBudget::new(BYTES));
    let cover = rect(0, 0, 64, 32);
    let id = output.id;
    let policy = published(
        1,
        vec![presentation_output(id, PolicyPresentationMode::Overlay)],
        vec![],
        vec![region(
            id,
            1,
            0,
            PolicyPresentationRegionRole::Backdrop,
            cover,
            cover,
        )],
    );
    runtime
        .set_policy_presentation(Some(policy), &scene, None)
        .unwrap();
    let overlay = list(&runtime, id);
    let frame = scene
        .compose_display_list(output, &[], &overlay, None)
        .unwrap();
    assert_eq!(frame.frame.bytes[..3], [51; 3]);
    assert_eq!(frame.frame.bytes[4096..4099], [20, 10, 0]);
    let native = runtime
        .retained_output_head_composition_frames(&scene, &MirroredTarget::new(&[output]))
        .unwrap();
    for head in &native[0].1 {
        assert!(head.frame.layers.iter().any(|layer| matches!(layer,
            LiveOwnedMixedCompositionLayer::Cpu { placement, .. }
            if placement.target == cover && placement.alpha == 0.8)));
    }
    runtime.set_policy_presentation(None, &scene, None).unwrap();
    let frame = scene
        .compose_display_list(output, &[], &list(&runtime, id), None)
        .unwrap();
    assert_eq!(frame.frame.bytes[..3], [255; 3]);
    assert_eq!(frame.frame.bytes[4096..4099], [100, 50, 0]);
}
