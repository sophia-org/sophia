//! Provisional heads use the currently adopted native mapping as the control.
use super::*;

// The CPU fixture supplies device facts for the same capture used at native setup.
fn adopt(runtime: &mut LiveProductionVisualRuntime, target: &mut MirroredTarget) {
    let viewports = runtime.outputs.logical_viewports().collect::<Vec<_>>();
    runtime
        .rebind_applied_topology_on(target, &outputs(), &viewports)
        .unwrap();
    for (&output, group) in &target.groups {
        runtime.outputs.set_native_heads_for_test(
            output,
            target.owner,
            group.primary_head(),
            target
                .head_targets(output)
                .into_iter()
                .map(|head| head.head),
        );
    }
}

fn desktop() -> (
    LiveProductionVisualRuntime,
    LiveProductionCpuScene,
    LiveResolvedOutputTopology,
) {
    let outputs = outputs();
    let mut runtime = LiveProductionVisualRuntime::new(&outputs, None).unwrap();
    let mut target = MirroredTarget::new(&outputs);
    let viewports = runtime.outputs.logical_viewports().collect::<Vec<_>>();
    adopt(&mut runtime, &mut target);

    let budget = ImageBudget::new(BYTES * 2);
    for output in outputs {
        let binding = runtime.background_target(output.id).unwrap();
        runtime
            .replace_background(&binding, 1, Some(image(&budget)))
            .unwrap();
    }
    let topology = LiveResolvedOutputTopology {
        primary_output: outputs[0].id,
        primary_heads: target
            .groups
            .iter()
            .map(|(id, group)| (*id, group.primary_head()))
            .collect(),
        outputs: outputs.to_vec(),
        logical_viewports: viewports
            .into_iter()
            .map(|(output, logical)| LiveOutputAuthorityLogicalViewport { output, logical })
            .collect(),
        targets: target
            .heads
            .iter()
            .map(|head| LiveOutputAuthorityHeadTarget {
                head: head.target.head,
                output: head.target.output,
                target_generation: head.target.target_generation + 1,
                timing: LibdrmNativeOutputTiming::new(64, 32, 60_000),
                native_size: head.target.native_size,
                mapping: head.target.mapping,
                transform: head.target.transform,
                vrr: OutputVrrPolicy::Disabled,
            })
            .collect(),
        disabled_heads: Vec::new(),
        mirror_grouping: NativeMirrorGrouping::none(),
    };
    (
        runtime,
        LiveProductionCpuScene::new(outputs[0].size),
        topology,
    )
}

fn assert_staged(
    runtime: &LiveProductionVisualRuntime,
    scene: &LiveProductionCpuScene,
    topology: &LiveResolvedOutputTopology,
    retained: &[HeadlessOutput],
) {
    let frames = runtime
        .compose_output_topology_head_frames(scene, topology, 9)
        .unwrap();
    assert_eq!(frames.len(), topology.targets.len());
    for frame in frames {
        let output = topology
            .targets
            .iter()
            .find(|t| t.head == frame.head)
            .unwrap()
            .output;
        let wanted = retained.iter().any(|o| o.id == output);
        let original = list(runtime, output);
        let version = original
            .content_images()
            .next()
            .unwrap()
            .resource
            .identity();
        let damage = frame.frame.output_damage_snapshot.as_ref().unwrap();
        let shown = damage
            .compositor_display_list
            .content_images()
            .next()
            .map(|i| &i.resource);
        assert_eq!(
            shown,
            wanted.then_some(&version),
            "head {:?} on {:?}",
            frame.head,
            output
        );
        let lowered = frame.frame.layers.iter().find_map(|layer| {
            let LiveOwnedMixedCompositionLayer::Cpu { buffer, .. } = layer else {
                return None;
            };
            let LiveCpuPixelStorage::Background(image) = &buffer.bytes else {
                return None;
            };
            Some(CompositorImageSourceIdentity::Background(
                image.pixel_version(),
            ))
        });
        assert_eq!(lowered.as_ref(), shown);
    }
}

#[test]
fn replacing_one_mirror_at_the_same_size_withholds_only_its_outputs_background() {
    let (runtime, scene, mut candidate) = desktop();
    let rollback = candidate.clone();
    candidate.targets[3].head = RenderHeadId::from_raw(5);
    assert_staged(&runtime, &scene, &candidate, &outputs()[..1]);
    assert_staged(&runtime, &scene, &rollback, &outputs());
}

#[test]
fn mirror_order_is_irrelevant_but_changing_the_primary_matters() {
    let (runtime, scene, mut candidate) = desktop();
    candidate.targets.reverse();
    assert_staged(&runtime, &scene, &candidate, &outputs());
    candidate
        .primary_heads
        .insert(outputs()[1].id, RenderHeadId::from_raw(4));
    assert_staged(&runtime, &scene, &candidate, &outputs()[..1]);
}

#[test]
fn failed_preparation_cannot_remove_the_live_image_or_spoil_rollback() {
    let (runtime, scene, rollback) = desktop();
    let prior = outputs().map(|o| list(&runtime, o.id));
    let mut candidate = rollback.clone();
    candidate.outputs[1].scale = 2;
    assert_staged(&runtime, &scene, &candidate, &outputs()[..1]);
    candidate.targets[3].head = candidate.targets[2].head;
    assert!(
        runtime
            .compose_output_topology_head_frames(&scene, &candidate, 10)
            .is_err()
    );
    assert_eq!(outputs().map(|o| list(&runtime, o.id)), prior);
    assert_staged(&runtime, &scene, &rollback, &outputs());
}

#[test]
fn missing_or_conflicting_head_evidence_never_inherits_a_background() {
    let (runtime, scene, original) = desktop();
    let right = outputs()[1].id;
    let mut candidate = original.clone();
    candidate.primary_heads.remove(&right);
    assert_staged(&runtime, &scene, &candidate, &outputs()[..1]);

    // An ID claimed as primary on two outputs cannot establish continuity.
    let mut candidate = original.clone();
    candidate
        .primary_heads
        .insert(right, original.primary_heads[&outputs()[0].id]);
    assert_staged(&runtime, &scene, &candidate, &[]);

    let mut candidate = original.clone();
    let disabled = candidate.targets.pop().unwrap();
    assert_staged(&runtime, &scene, &candidate, &outputs()[..1]);
    candidate.targets.push(disabled);
    candidate
        .disabled_heads
        .push(LiveOutputAuthorityDisabledHead {
            head: disabled.head,
            target_generation: disabled.target_generation,
        });
    assert_staged(&runtime, &scene, &candidate, &outputs()[..1]);

    let mut candidate = original.clone();
    candidate.targets[3].head = RenderHeadId::INVALID;
    assert!(
        runtime
            .compose_output_topology_head_frames(&scene, &candidate, 10)
            .is_err()
    );
    assert_staged(&runtime, &scene, &original, &outputs());
}

#[test]
fn head_numbers_reused_by_another_native_owner_do_not_identify_the_old_connectors() {
    let (mut runtime, scene, candidate) = desktop();
    let mut replacement = MirroredTarget::new(&outputs());
    adopt(&mut runtime, &mut replacement);
    assert_staged(&runtime, &scene, &candidate, &[]);
    // A fresh binding on one output restores only that output.
    let left = runtime.background_target(outputs()[0].id).unwrap();
    runtime
        .replace_background(&left, 2, Some(image(&ImageBudget::new(BYTES))))
        .unwrap();
    assert_staged(&runtime, &scene, &candidate, &outputs()[..1]);

    runtime.suspend_revoked_native_scanout(&outputs()).unwrap();
    assert_staged(&runtime, &scene, &candidate, &[]);
}
