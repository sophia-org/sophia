//! KVM-style output replacement through the real runtime and CPU compositor.
//! Native devices and completion events come from the deterministic target.
use super::*;

#[path = "topology_bars.rs"]
mod bars;

fn settle(
    runtime: &mut LiveProductionVisualRuntime,
    target: &mut MirroredTarget,
    outputs: &[HeadlessOutput],
) {
    for output in outputs {
        if !target.queue.pending(output.id) {
            continue;
        }
        target.install(output.id).unwrap();
        target.prepare(output.id);
        target.flip(output.id, 0);
        target.flip(output.id, 1);
    }
    runtime.publish_presented_input_layers(target);
}

#[test]
fn resized_output_withdraws_old_shell_pixels_before_resume_repaint() {
    resized_repaint(true, true);
}

#[test]
fn resized_output_withdraws_old_shell_pixels_before_rebind_repaint() {
    resized_repaint(false, true);
}

#[test]
fn kvm_loss_keeps_the_direct_monitor_after_its_logical_output_is_renumbered() {
    resized_repaint(true, false);
}

fn resized_repaint(resume: bool, keep_neighbor: bool) {
    let mut outputs = outputs();
    if !keep_neighbor {
        // Two different monitors: the preferred KVM monitor goes away; the
        // directly connected monitor becomes the sole logical output 1.
        outputs[1].size = Size {
            width: 48,
            height: 24,
        };
    }
    let mut runtime = LiveProductionVisualRuntime::new(&outputs, None).unwrap();
    let mut scene = LiveProductionCpuScene::new(outputs[0].size);
    let mut target = MirroredTarget::new(&outputs);
    let mut store =
        sophia_runtime::ContentResourceStore::new(ContentLimits::prototype(grant())).unwrap();
    for (index, output) in outputs.iter().enumerate() {
        let source = upload(
            &mut store,
            grant(),
            ContentResourceId {
                id: index as u64 + 1,
                generation: 1,
            },
        );
        runtime
            .set_shell_content_on_target(shell_frame(*output, 1, source), &scene, Some(&mut target))
            .unwrap();
        settle(&mut runtime, &mut target, &outputs);
    }
    assert_eq!(runtime.shell_content.len(), 2);
    let mut replacement = outputs.to_vec();
    replacement[0].size = Size {
        width: 48,
        height: 24,
    };
    if !keep_neighbor {
        replacement.truncate(1);
    }
    target.teardown();
    runtime.revoke_shell_content_retirement_claims(grant());
    if resume {
        runtime.suspend_revoked_native_scanout(&outputs).unwrap();
    }
    target = MirroredTarget::new(&replacement);
    scene.reconfigure_output_descriptors(&replacement).unwrap();
    if resume {
        let prepared = runtime
            .resumed_output_set(&replacement, None, None)
            .unwrap();
        runtime
            .resume_prepared_outputs_on(&mut target, prepared, &scene)
            .unwrap();
    } else {
        let viewports = replacement
            .iter()
            .enumerate()
            .map(|(i, output)| {
                (
                    output.id,
                    Rect {
                        x: i as i32 * 64,
                        y: 0,
                        width: output.size.width,
                        height: output.size.height,
                    },
                )
            })
            .collect::<Vec<_>>();
        runtime
            .rebind_applied_topology_on(&mut target, &replacement, &viewports)
            .unwrap();
    }
    let list = runtime.display_list(&[], &[]).unwrap();
    // This is the composition that ended the installed session. Retaining
    // the old image makes the production compositor reject its old size.
    scene
        .compose_display_list(replacement[0], &[], &list, None)
        .unwrap();
    assert_eq!(list.content_images().count(), 0);
    assert!(
        !runtime
            .shell_content
            .contains_key(&(outputs[0].id, LiveShellContentLayer::Shell))
    );
    assert_eq!(
        runtime
            .shell_content
            .contains_key(&(outputs[1].id, LiveShellContentLayer::Shell)),
        keep_neighbor,
        "an unchanged neighbor retains its pixels; an absent output cannot"
    );
    assert!(
        runtime
            .input_projections
            .iter()
            .all(|projection| projection.content.is_empty())
    );
    target.teardown();
}

#[test]
fn resized_output_cannot_discard_an_unrevoked_shell_claim() {
    let outputs = outputs();
    let mut runtime = LiveProductionVisualRuntime::new(&outputs, None).unwrap();
    let scene = LiveProductionCpuScene::new(outputs[0].size);
    let mut target = MirroredTarget::new(&outputs);
    let mut store =
        sophia_runtime::ContentResourceStore::new(ContentLimits::prototype(grant())).unwrap();
    let source = upload(
        &mut store,
        grant(),
        ContentResourceId {
            id: 1,
            generation: 1,
        },
    );
    runtime
        .set_shell_content_on_target(
            shell_frame(outputs[0], 1, source),
            &scene,
            Some(&mut target),
        )
        .unwrap();
    let mut replacement = outputs;
    replacement[0].size.width = 48;
    assert!(runtime.retain_shell_content_outputs(&replacement).is_err());
    assert_eq!(runtime.shell_content.len(), 1);
    runtime.revoke_shell_content_retirement_claims(grant());
    assert_eq!(
        runtime.retain_shell_content_outputs(&replacement).unwrap(),
        1
    );
    // The queued native frames still own their sources until explicit teardown.
    assert!(target.queue.pending(outputs[0].id));
    target.teardown();
}

#[test]
fn returning_output_accepts_a_fresh_grant_while_its_neighbor_advances() {
    let outputs = outputs();
    let [neighbor, panel] = outputs;
    let mut runtime = LiveProductionVisualRuntime::new(&outputs, None).unwrap();
    let mut scene = LiveProductionCpuScene::new(neighbor.size);
    let mut target = MirroredTarget::new(&outputs);
    let old = grant();
    let other = ContentGrant {
        connection_epoch: 8,
        content_grant_epoch: 10,
    };
    let fresh = ContentGrant {
        connection_epoch: 9,
        content_grant_epoch: 11,
    };
    let pixels = |grant| {
        let mut store =
            sophia_runtime::ContentResourceStore::new(ContentLimits::prototype(grant)).unwrap();
        upload(
            &mut store,
            grant,
            ContentResourceId {
                id: 1,
                generation: 1,
            },
        )
    };
    let surviving = pixels(other);
    for (output, source) in [(neighbor, surviving.clone()), (panel, pixels(old))] {
        runtime
            .set_shell_content_on_target(shell_frame(output, 1, source), &scene, Some(&mut target))
            .unwrap();
        settle(&mut runtime, &mut target, &outputs);
    }
    let neighbor_epoch = runtime
        .shell_content_presentation_epoch(neighbor.id, other, 1)
        .unwrap();
    runtime.revoke_shell_content_retirement_claims(old);
    for active in [&outputs[..1], &outputs[..]] {
        target.teardown();
        target = MirroredTarget::new(active);
        scene.reconfigure_output_descriptors(active).unwrap();
        let viewports = active
            .iter()
            .enumerate()
            .map(|(i, o)| {
                (
                    o.id,
                    Rect {
                        x: 64 * i as i32,
                        y: 0,
                        width: o.size.width,
                        height: o.size.height,
                    },
                )
            })
            .collect::<Vec<_>>();
        runtime
            .rebind_applied_topology_on(&mut target, active, &viewports)
            .unwrap();
        assert!(
            runtime
                .shell_content_presentation_epoch(panel.id, old, 1)
                .is_none()
        );
        let generation = if active.len() == 1 { 2 } else { 3 };
        runtime
            .set_shell_content_on_target(
                shell_frame(neighbor, generation, surviving.clone()),
                &scene,
                Some(&mut target),
            )
            .unwrap();
        settle(&mut runtime, &mut target, active);
        assert!(
            runtime
                .shell_content_presentation_epoch(neighbor.id, other, generation)
                .unwrap()
                > neighbor_epoch
        );
    }
    runtime
        .set_shell_content_on_target(
            shell_frame(panel, 1, pixels(fresh)),
            &scene,
            Some(&mut target),
        )
        .unwrap();
    settle(&mut runtime, &mut target, &outputs);
    assert!(
        runtime
            .shell_content_presentation_epoch(panel.id, fresh, 1)
            .is_some()
    );
    assert!(
        runtime
            .shell_content_presentation_epoch(panel.id, old, 1)
            .is_none()
    );
    assert!(
        runtime
            .shell_content_presentation_epoch(neighbor.id, other, 3)
            .is_some()
    );
}

#[test]
fn steady_panel_updates_leave_the_other_output_idle() {
    let outputs = outputs();
    let mut runtime = LiveProductionVisualRuntime::new(&outputs, None).unwrap();
    let scene = LiveProductionCpuScene::new(outputs[0].size);
    let mut target = MirroredTarget::new(&outputs);
    let leases = outputs.map(|o| {
        let grant = ContentGrant {
            connection_epoch: o.id.raw(),
            content_grant_epoch: 1,
        };
        let mut store =
            sophia_runtime::ContentResourceStore::new(ContentLimits::prototype(grant)).unwrap();
        upload(
            &mut store,
            grant,
            ContentResourceId {
                id: 1,
                generation: 1,
            },
        )
    });
    for (output, lease) in outputs.iter().zip(&leases) {
        runtime
            .set_shell_content_on_target(
                shell_frame(*output, 1, lease.clone()),
                &scene,
                Some(&mut target),
            )
            .unwrap();
        settle(&mut runtime, &mut target, &outputs);
    }
    // Drain any global repaint owed by startup before counting panel updates.
    if runtime.retained_projection_pending {
        runtime
            .queue_retained_projection(&scene, &mut target)
            .unwrap();
        settle(&mut runtime, &mut target, &outputs);
    }
    let mut batches = Vec::new();
    for i in 0..2 {
        let active = outputs[i];
        let idle = outputs[1 - i].id;
        let idle_frame = target.presented_frame_id(idle).unwrap();
        let start = target.queued_batches;
        let mut idle_flips = 0;
        for generation in 2..=301 {
            let frame = shell_frame(active, generation, leases[i].clone());
            let grant = frame.grant;
            runtime
                .set_shell_content_on_target(frame, &scene, Some(&mut target))
                .unwrap();
            assert!(target.queue.pending(active.id));
            idle_flips += usize::from(target.queue.pending(idle));
            settle(&mut runtime, &mut target, &outputs);
            assert!(
                runtime
                    .shell_content_presentation_epoch(active.id, grant, generation)
                    .is_some()
            );
        }
        assert_eq!(idle_flips, 0);
        assert_eq!(target.presented_frame_id(idle), Some(idle_frame));
        batches.push(target.queued_batches - start);
    }
    assert_eq!(batches, [300, 300], "one retained batch per updated output");

    // A panel replacement must still service independently owed global work.
    runtime.retained_projection_pending = true;
    let start = target.queued_batches;
    runtime
        .set_shell_content_on_target(
            shell_frame(outputs[0], 302, leases[0].clone()),
            &scene,
            Some(&mut target),
        )
        .unwrap();
    assert_eq!(target.queued_batches - start, 2);

    // Both grants must get exact presentation credit when their updates overlap.
    let next = shell_frame(outputs[1], 302, leases[1].clone());
    let other_grant = next.grant;
    runtime
        .set_shell_content_on_target(next, &scene, Some(&mut target))
        .unwrap();
    settle(&mut runtime, &mut target, &outputs);
    assert!(
        runtime
            .shell_content_presentation_epoch(outputs[1].id, other_grant, 302)
            .is_some()
    );
    assert!(
        runtime
            .shell_content_presentation_epoch(outputs[0].id, leases[0].description().grant, 302)
            .is_some()
    );
}
