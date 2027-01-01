//! Internal static pixels through the actual CPU and per-head paths.
use super::*;
use sophia_runtime::{CpuPixelValidation, ValidatedCpuPixels, image_budget::ImageBudget};
use std::sync::Arc;

#[path = "preview_background.rs"]
mod preview_background;

const BYTES: u64 = 64 * 32 * 4;
const RGB: CompositorRgb8 = CompositorRgb8 {
    red: 30,
    green: 20,
    blue: 10,
};

fn validated(bytes: Box<[u8]>) -> ValidatedCpuPixels {
    let mut check = CpuPixelValidation::from_owned(bytes).unwrap();
    while !check.step().unwrap() {}
    check.finish().unwrap()
}

fn image(budget: &ImageBudget) -> Arc<LiveBackgroundImage> {
    let reserved = LiveBackgroundImage::reserve(budget, outputs()[0].size).unwrap();
    reserved
        .finish(validated(vec![255; BYTES as usize].into_boxed_slice()))
        .unwrap()
}

fn list(runtime: &LiveProductionVisualRuntime, output: OutputId) -> CompositorDisplayList {
    runtime
        .display_list_for_output(
            output,
            runtime.outputs.logical_viewport(output).unwrap(),
            &[],
            &[],
        )
        .unwrap()
}

#[test]
fn equal_pixel_counts_keep_their_distinct_reserved_dimensions() {
    let budget = ImageBudget::new(8);
    for (width, height) in [(2, 1), (1, 2)] {
        let size = Size { width, height };
        let reserved = LiveBackgroundImage::reserve(&budget, size).unwrap();
        assert_eq!(reserved.size(), size);
        assert_eq!(budget.used(), 8);
    }
    assert_eq!(budget.used(), 0);
}

#[test]
fn debit_precedes_storage_and_only_exact_opaque_images_can_finish() {
    let budget = ImageBudget::new(BYTES);
    let size = outputs()[0].size;
    for invalid in [
        Size {
            width: 0,
            height: 1,
        },
        Size {
            width: -1,
            height: 1,
        },
        Size {
            width: i32::MAX,
            height: 2,
        },
    ] {
        assert!(LiveBackgroundImage::reserve(&budget, invalid).is_err());
    }
    for (len, alpha) in [(BYTES - 4, 255), (BYTES, 254)] {
        let reserved = LiveBackgroundImage::reserve(&budget, size).unwrap();
        assert_eq!(budget.used(), BYTES);
        assert!(LiveBackgroundImage::solid(&budget, RGB).is_err());
        let mut bytes = vec![0; len as usize];
        for pixel in bytes.as_chunks_mut::<4>().0 {
            pixel[3] = 255;
        }
        *bytes.last_mut().unwrap() = alpha;
        assert!(
            reserved
                .finish(validated(bytes.into_boxed_slice()))
                .is_err()
        );
        assert_eq!(budget.used(), 0);
    }
    let mut runtime = LiveProductionVisualRuntime::new(&outputs(), None).unwrap();
    let target = runtime.background_target(outputs()[0].id).unwrap();
    // Ordinary 1x1 pixels do not implicitly request stretching.
    let tiny = LiveBackgroundImage::reserve(
        &budget,
        Size {
            width: 1,
            height: 1,
        },
    )
    .unwrap()
    .finish(validated(Box::new([0, 0, 0, 255])))
    .unwrap();
    assert!(runtime.replace_background(&target, 1, Some(tiny)).is_err());
    assert_eq!(budget.used(), 0);
}

#[test]
fn unfinished_or_rejected_images_do_not_signal_release() {
    let budget = ImageBudget::new(BYTES);
    let wake = sophia_wake::Wake::new().unwrap();
    let reserve = || {
        LiveBackgroundImage::reserve(&budget, outputs()[0].size)
            .unwrap()
            .with_release_wake(wake.notifier())
    };
    drop(reserve());
    assert!(
        reserve()
            .finish(validated(Box::new([0, 0, 0, 255])))
            .is_err()
    );
    assert_eq!(budget.used(), 0);
    assert!(!wake.wait(Some(Instant::now())).unwrap());
}

#[test]
fn a_replacement_stays_charged_until_the_last_lowered_mirror_releases_it() {
    let outputs = outputs();
    let output = outputs[0];
    let mut runtime = LiveProductionVisualRuntime::new(&outputs, None).unwrap();
    let scene = LiveProductionCpuScene::new(output.size);
    let target = MirroredTarget::new(&outputs);
    let budget = ImageBudget::new(BYTES + 4);
    let a = runtime.background_target(output.id).unwrap();
    let wake = sophia_wake::Wake::new().unwrap();
    let first = LiveBackgroundImage::reserve(&budget, output.size)
        .unwrap()
        .with_release_wake(wake.notifier())
        .finish(validated(vec![255; BYTES as usize].into_boxed_slice()))
        .unwrap();
    runtime.replace_background(&a, 1, Some(first)).unwrap();
    let all = runtime
        .retained_output_head_composition_frames(&scene, &target)
        .unwrap();
    let mut heads = all.into_iter().find(|(id, _)| *id == output.id).unwrap().1;
    assert_eq!(heads.len(), 2);
    let mut owners = Vec::new();
    for head in &heads {
        let snapshot = head.frame.output_damage_snapshot.as_ref().unwrap();
        let identity = snapshot
            .compositor_display_list
            .content_images()
            .next()
            .unwrap();
        let CompositorImageSourceIdentity::Background(version) = identity.resource else {
            panic!("wrong owner")
        };
        let buffer = head
            .frame
            .layers
            .iter()
            .find_map(|layer| match layer {
                LiveOwnedMixedCompositionLayer::Cpu { buffer, .. }
                    if matches!(buffer.bytes, LiveCpuPixelStorage::Background(_)) =>
                {
                    Some(buffer)
                }
                _ => None,
            })
            .unwrap();
        assert_eq!(buffer.bytes.pixel_version(), Some(version));
        assert_eq!(buffer.bytes.len(), BYTES as usize);
        owners.push(buffer.bytes.clone());
    }
    let history = heads.pop().unwrap().frame.output_damage_snapshot;
    drop(heads);
    runtime
        .replace_background(
            &a,
            2,
            Some(LiveBackgroundImage::solid(&budget, RGB).unwrap()),
        )
        .unwrap();
    assert_eq!(budget.used(), BYTES + 4);
    assert!(LiveBackgroundImage::reserve(&budget, output.size).is_err());
    drop(owners.pop());
    assert_eq!(budget.used(), BYTES + 4);
    assert!(!wake.wait(Some(Instant::now())).unwrap());
    drop(owners);
    assert!(wake.wait(Some(Instant::now())).unwrap());
    assert_eq!(budget.used(), 4);
    drop(LiveBackgroundImage::reserve(&budget, output.size).unwrap());
    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    {
        // A boolean readiness check alone would also pass for duplicate wakes.
        let mut count = [0; 8];
        assert_eq!(rustix::io::read(&wake, &mut count).unwrap(), 8);
        assert_eq!(u64::from_ne_bytes(count), 1);
    }
    wake.clear().unwrap();
    assert!(!wake.wait(Some(Instant::now())).unwrap());
    assert!(history.is_some(), "damage history must not own pixels");
    runtime.replace_background(&a, 3, None).unwrap();
    assert_eq!(budget.used(), 0);
}

#[test]
fn solid_is_output_local_and_lock_omits_every_background() {
    let outputs = outputs();
    let [a, b] = outputs;
    let mut runtime = LiveProductionVisualRuntime::new(&outputs, None).unwrap();
    let mut scene = LiveProductionCpuScene::new(a.size);
    let mut target = MirroredTarget::new(&outputs);
    let budget = ImageBudget::new(BYTES + 8);
    let left = runtime.background_target(a.id).unwrap();
    let right = runtime.background_target(b.id).unwrap();
    runtime
        .replace_background(&left, 1, Some(image(&budget)))
        .unwrap();
    runtime
        .replace_background(
            &right,
            1,
            Some(LiveBackgroundImage::solid(&budget, RGB).unwrap()),
        )
        .unwrap();
    let original = list(&runtime, a.id);
    let solid = list(&runtime, b.id);
    assert_eq!(
        solid
            .content_images()
            .next()
            .unwrap()
            .resource
            .cpu_bytes()
            .unwrap(),
        &[10, 20, 30, 255]
    );
    let frame = scene.compose_display_list(b, &[], &solid, None).unwrap();
    assert!(
        frame
            .frame
            .bytes
            .as_chunks::<4>()
            .0
            .iter()
            .all(|pixel| pixel[..3] == [10, 20, 30])
    );
    let snapshot = output_composition::OutputCompositionSnapshot::capture(&runtime);
    assert_eq!(snapshot.display_list(b.id, &[]).unwrap(), solid);
    assert_eq!(
        runtime
            .recovery_display_list_for_output(a.id, &[], &[], None)
            .unwrap(),
        original
    );
    // Settle both original updates before checking for work under lock.
    runtime
        .service_ordinary_repaints(&scene, &mut target)
        .unwrap();
    for output in outputs {
        target.install(output.id).unwrap();
        target.prepare(output.id);
        target.flip(output.id, 0);
        target.flip(output.id, 1);
    }
    assert!(runtime.ordinary_repaints_pending.is_empty());
    let cover = SessionLockCover::fill(SessionLockEpoch::FIRST, RGB);
    runtime
        .set_session_lock_on::<MirroredTarget>(Some(cover), &scene, None)
        .unwrap();
    runtime.replace_background(&right, 2, None).unwrap();
    assert!(runtime.ordinary_repaints_pending.is_empty());
    for (output, heads) in runtime
        .retained_output_head_composition_frames(&scene, &target)
        .unwrap()
    {
        assert_eq!(heads.len(), 2);
        for head in heads {
            let damage = head.frame.output_damage_snapshot.as_ref().unwrap();
            assert_eq!(
                presented_session_lock(output, &[Some(damage)]),
                Some(SessionLockEpoch::FIRST)
            );
            assert_eq!(damage.compositor_display_list.content_images().count(), 0);
        }
    }
    runtime
        .set_session_lock_on::<MirroredTarget>(None, &scene, None)
        .unwrap();
    assert_eq!(list(&runtime, a.id), original);
    assert_eq!(list(&runtime, b.id).content_images().count(), 0);
    target.teardown();
}

#[test]
fn revisions_coalesce_one_output_without_input_or_an_acknowledgement() {
    let outputs = outputs();
    let [a, b] = outputs;
    let mut runtime = LiveProductionVisualRuntime::new(&outputs, None).unwrap();
    let scene = LiveProductionCpuScene::new(a.size);
    let mut target = MirroredTarget::new(&outputs);
    let budget = ImageBudget::new(BYTES + 4);
    let left = runtime.background_target(a.id).unwrap();
    for output in outputs {
        runtime.outputs.mark_native_initialized(output.id).unwrap();
    }
    let first = image(&budget);
    assert!(
        runtime
            .replace_background(&left, 0, Some(first.clone()))
            .is_err()
    );
    assert!(
        runtime
            .replace_background(&left, 1, Some(first.clone()))
            .unwrap()
    );
    assert_eq!(runtime.ordinary_repaints_pending, BTreeSet::from([a.id]));
    runtime
        .service_ordinary_repaints(&scene, &mut target)
        .unwrap();
    assert!(target.queue.pending(a.id));
    assert!(!target.queue.pending(b.id));
    target.install(a.id).unwrap();
    target.prepare(a.id);
    target.flip(a.id, 0);
    target.flip(a.id, 1);
    runtime.publish_presented_input_layers(&target);
    assert!(
        runtime
            .input_projections
            .iter()
            .all(|p| p.content.is_empty() && p.layers.is_empty() && p.chrome_targets.is_empty())
    );
    assert!(runtime.retained_projection_retirements.is_empty());
    assert!(runtime.queued_shell_retirements.is_empty());
    assert!(
        !runtime
            .replace_background(&left, 1, Some(first.clone()))
            .unwrap()
    );
    assert!(!runtime.replace_background(&left, 3, Some(first)).unwrap());
    assert!(runtime.replace_background(&left, 2, None).is_err());
    assert!(
        runtime
            .replace_background(
                &left,
                3,
                Some(LiveBackgroundImage::solid(&budget, RGB).unwrap())
            )
            .is_err()
    );
    assert!(runtime.ordinary_repaints_pending.is_empty());
    runtime
        .service_ordinary_repaints(&scene, &mut target)
        .unwrap();
    assert!(!target.queue.pending(a.id));
    assert!(runtime.replace_background(&left, 4, None).unwrap());
    assert!(
        runtime
            .replace_background(
                &left,
                3,
                Some(LiveBackgroundImage::solid(&budget, RGB).unwrap())
            )
            .is_err()
    );
    assert!(
        runtime
            .replace_background(
                &left,
                4,
                Some(LiveBackgroundImage::solid(&budget, RGB).unwrap())
            )
            .is_err()
    );
    assert_eq!(list(&runtime, a.id).content_images().count(), 0);
    target.teardown();
}

#[test]
fn loss_and_return_refuse_an_old_epoch_even_with_identical_geometry() {
    let outputs = outputs();
    let [a, b] = outputs;
    let mut runtime = LiveProductionVisualRuntime::new(&outputs, None).unwrap();
    let mut initial = MirroredTarget::new(&outputs);
    topology::adopt(&mut runtime, &mut initial);
    let budget = ImageBudget::new(BYTES + 4);
    let left = runtime.background_target(a.id).unwrap();
    let right = runtime.background_target(b.id).unwrap();
    let foreign = LiveProductionVisualRuntime::new(&outputs, None)
        .unwrap()
        .background_target(b.id)
        .unwrap();
    assert!(runtime.background_target_current(&left));
    assert!(runtime.background_target_current(&right));
    assert!(!runtime.background_target_current(&foreign));
    assert!(runtime.replace_background(&foreign, 1, None).is_err());
    runtime
        .replace_background(&left, 1, Some(image(&budget)))
        .unwrap();
    runtime
        .replace_background(
            &right,
            7,
            Some(LiveBackgroundImage::solid(&budget, RGB).unwrap()),
        )
        .unwrap();
    assert!(runtime.background_target_current(&right));
    let original = list(&runtime, a.id);
    let rebind = |runtime: &mut LiveProductionVisualRuntime, outputs: &[HeadlessOutput]| {
        let mut target = MirroredTarget::new(outputs);
        target.owner = initial.owner;
        let viewports = outputs
            .iter()
            .enumerate()
            .map(|(i, o)| {
                (
                    o.id,
                    Rect {
                        x: i as i32 * 64,
                        y: 0,
                        width: o.size.width,
                        height: o.size.height,
                    },
                )
            })
            .collect::<Vec<_>>();
        runtime
            .rebind_applied_topology_on(&mut target, outputs, &viewports)
            .unwrap();
    };
    rebind(&mut runtime, &outputs[..1]);
    assert!(runtime.background_target(b.id).is_none());
    assert!(!runtime.background_target_current(&right));
    assert!(!runtime.background_target_current(&left));
    assert_eq!(budget.used(), BYTES);
    assert_eq!(list(&runtime, a.id), original);
    assert!(runtime.replace_background(&left, 2, None).is_err());
    rebind(&mut runtime, &outputs);
    assert_eq!(list(&runtime, b.id).content_images().count(), 0);
    assert!(
        runtime
            .replace_background(
                &right,
                8,
                Some(LiveBackgroundImage::solid(&budget, RGB).unwrap())
            )
            .is_err()
    );
    let fresh = runtime.background_target(b.id).unwrap();
    assert_eq!(fresh.output(), right.output());
    assert!(!runtime.background_target_current(&right));
    assert!(runtime.background_target_current(&fresh));
    runtime
        .replace_background(
            &fresh,
            1,
            Some(LiveBackgroundImage::solid(&budget, RGB).unwrap()),
        )
        .unwrap();
    let mut changed = outputs;
    changed[1].size.width /= 2;
    rebind(&mut runtime, &changed);
    assert!(!runtime.background_target_current(&fresh));
    assert_eq!(list(&runtime, a.id), original);
    assert_eq!(list(&runtime, b.id).content_images().count(), 0);
    assert_eq!(budget.used(), BYTES);
}

#[test]
fn a_real_shell_grant_cannot_submit_or_acknowledge_the_base_layer() {
    let outputs = outputs();
    let output = outputs[0];
    let mut runtime = LiveProductionVisualRuntime::new(&outputs, None).unwrap();
    let budget = ImageBudget::new(BYTES);
    let target = runtime.background_target(output.id).unwrap();
    runtime
        .replace_background(&target, 1, Some(image(&budget)))
        .unwrap();
    let installed = list(&runtime, output.id);
    let history = CompositorDamageList::from(installed.clone());
    let mut store =
        sophia_runtime::ContentResourceStore::new(ContentLimits::prototype(grant())).unwrap();
    let lease = upload(
        &mut store,
        grant(),
        ContentResourceId {
            id: 1,
            generation: 1,
        },
    );
    let mut frame = shell_frame(output, 1, lease);
    let preflight = |frame: &LiveShellContentFrame| {
        runtime.preflight_shell_component_content(frame, LiveShellContentLayer::Shell, Some(true))
    };
    assert!(preflight(&frame).is_ok());
    assert!(!projection::presented_content_list_matches(
        &history, &frame
    ));
    let mut swap = installed.content_images().next().unwrap().clone();
    swap.node = frame.images[0].node;
    frame.images[0] = swap;
    assert!(preflight(&frame).is_err());
    assert_eq!(list(&runtime, output.id), installed);
}

#[path = "background_topology.rs"]
mod topology;
