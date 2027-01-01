//! Real projection and resource ownership, with supplied native completions.
use super::*;
use crate::production_visual_runtime::lifecycle_tests::popout_removal::{cover, with_popout};

fn picture(
    runtime: &mut LiveProductionVisualRuntime,
    store: &mut sophia_runtime::ContentResourceStore,
    output: HeadlessOutput,
) -> LiveShellContentFrame {
    let pixels = upload(
        store,
        grant(),
        ContentResourceId {
            id: output.id.raw(),
            generation: 1,
        },
    );
    let mut frame = shell_frame(output, 1, pixels);
    frame.targets[0].pointer.hover = true;
    frame.targets[0].pointer.press = true;
    runtime
        .register_output_bar(grant(), frame.content_output, output)
        .unwrap();
    frame
}

#[test]
fn neighbor_loss_moves_the_survivor_and_keeps_its_press_only_after_retirement() {
    for resume in [false, true] {
        let outputs = outputs();
        let [left, right] = outputs;
        let mut runtime = LiveProductionVisualRuntime::new(&outputs, None).unwrap();
        let mut scene = LiveProductionCpuScene::new(left.size);
        let mut target = MirroredTarget::new(&outputs);
        let mut store =
            sophia_runtime::ContentResourceStore::new(ContentLimits::prototype(grant())).unwrap();
        for output in outputs {
            let frame = picture(&mut runtime, &mut store, output);
            runtime
                .set_shell_content_on_target(frame, &scene, Some(&mut target))
                .unwrap();
            settle(&mut runtime, &mut target, &outputs);
        }
        let before = runtime.input_projections[1].content[0].clone();
        assert_eq!(before.transform.viewport.x, 64);
        target.teardown();
        if resume {
            runtime.suspend_revoked_native_scanout(&outputs).unwrap();
        }
        let active = [right];
        scene.reconfigure_output_descriptors(&active).unwrap();
        target = MirroredTarget::new(&active);
        let viewports = [(
            right.id,
            Rect {
                x: 0,
                y: 0,
                width: 64,
                height: 32,
            },
        )];
        if resume {
            let prepared = runtime
                .resumed_output_set(&active, None, Some(&viewports))
                .unwrap();
            runtime
                .resume_prepared_outputs_on(&mut target, prepared, &scene)
                .unwrap();
        } else {
            runtime
                .rebind_applied_topology_on(&mut target, &active, &viewports)
                .unwrap();
            assert!(runtime.retained_projection_pending);
            runtime
                .queue_retained_projection(&scene, &mut target)
                .unwrap();
            target.install(right.id).unwrap();
            target.prepare(right.id);
        }
        assert!(runtime.input_projections[0].content.is_empty());
        target.flip(right.id, 0);
        runtime.publish_presented_input_layers(&target);
        assert!(runtime.input_projections[0].content.is_empty());
        target.flip(right.id, 1);
        runtime.publish_presented_input_layers(&target);
        let after = &runtime.input_projections[0].content[0];
        assert!(after.authority_current);
        assert_eq!(after.transform.viewport.x, 0);
        assert_eq!(after.presentation_epoch, before.presentation_epoch);
        assert!(sophia_engine::content_target_continues(
            &before.targets[0],
            &after.targets[0]
        ));
        assert!(sophia_engine::content_hover_continues(
            &before.targets[0],
            &after.targets[0]
        ));
        target.teardown();
    }
}

#[test]
fn lock_or_dismissal_during_rollback_cannot_restore_the_popout_or_release_the_bar() {
    for lock in [true, false] {
        let outputs = outputs();
        let [left, right] = outputs;
        let mut runtime = LiveProductionVisualRuntime::new(&outputs, None).unwrap();
        let scene = LiveProductionCpuScene::new(left.size);
        let mut target = MirroredTarget::new(&outputs);
        let mut store =
            sophia_runtime::ContentResourceStore::new(ContentLimits::prototype(grant())).unwrap();
        let ids = [1, 2].map(|id| ContentResourceId { id, generation: 1 });
        let [bar, popup] = ids.map(|id| upload(&mut store, grant(), id));
        let (frame, _, child) = with_popout(left, grant(), bar, popup);
        let output = frame.content_output;
        runtime.register_output_bar(grant(), output, left).unwrap();
        runtime
            .set_shell_content_on_target(frame, &scene, Some(&mut target))
            .unwrap();
        settle(&mut runtime, &mut target, &outputs);
        target.teardown();
        drop(target);
        runtime.suspend_revoked_native_scanout(&outputs).unwrap();
        runtime.retain_shell_content_outputs(&[right]).unwrap();
        for id in ids {
            retire(&mut store, grant(), id);
        }
        assert!(released(&mut store).is_empty());
        if lock {
            runtime
                .set_session_lock_on::<MirroredTarget>(cover(), &scene, None)
                .unwrap();
        } else {
            assert!(
                runtime
                    .withdraw_shell_popout(grant(), output, child, &scene, None)
                    .unwrap()
            );
        }
        runtime.retain_shell_content_outputs(&outputs).unwrap();
        let owned = &runtime.shell_content[&(left.id, LiveShellContentLayer::Shell)];
        assert!(owned.frame.popouts.is_empty());
        assert_eq!(owned.frame.images.len(), 1);
        assert_eq!(released(&mut store), vec![ids[1]]);
        runtime.retire_shell_bar(grant(), output);
        assert_eq!(released(&mut store), vec![ids[0]]);
    }
}

#[test]
fn pending_unplug_claim_survives_rollback_and_releases_only_on_exact_retirement() {
    let outputs = outputs();
    let [left, right] = outputs;
    let mut runtime = LiveProductionVisualRuntime::new(&outputs, None).unwrap();
    let scene = LiveProductionCpuScene::new(left.size);
    let mut target = MirroredTarget::new(&outputs);
    let mut store =
        sophia_runtime::ContentResourceStore::new(ContentLimits::prototype(grant())).unwrap();
    let frame = picture(&mut runtime, &mut store, left);
    let output = frame.content_output;
    let resource = ContentResourceId {
        id: output.id,
        generation: 1,
    };
    runtime
        .set_shell_content_on_target(frame, &scene, Some(&mut target))
        .unwrap();
    retire(&mut store, grant(), resource);
    let key = (left.id, LiveShellContentLayer::Shell);
    assert!(runtime.retain_shell_content_outputs(&[right]).is_err());
    let scaled = HeadlessOutput { scale: 2, ..left };
    assert!(
        runtime
            .retain_shell_content_outputs(&[scaled, right])
            .is_err()
    );
    target.teardown();
    runtime.suspend_revoked_native_scanout(&outputs).unwrap();
    for replacement in [vec![right], vec![scaled, right]] {
        runtime.retain_shell_content_outputs(&replacement).unwrap();
        assert!(!runtime.shell_content.contains_key(&key));
        assert!(runtime.shell_retirement_claims(key).next().is_none());
        assert!(released(&mut store).is_empty());
        runtime.retain_shell_content_outputs(&outputs).unwrap();
        assert_eq!(runtime.shell_retirement_claims(key).next(), Some(grant()));
        assert_eq!(runtime.shell_content[&key].frame.candidate_generation, 1);
    }
    runtime.retain_shell_content_outputs(&[right]).unwrap();
    runtime.begin_output_bar_retirement(grant(), output);
    runtime.retain_shell_content_outputs(&outputs).unwrap();
    assert!(!runtime.shell_content.contains_key(&key));
    runtime.retire_shell_bar(
        ContentGrant {
            connection_epoch: 8,
            ..grant()
        },
        output,
    );
    assert!(released(&mut store).is_empty());
    runtime.retire_shell_bar(grant(), output);
    assert_eq!(released(&mut store), vec![resource]);
    runtime.retain_shell_content_outputs(&outputs).unwrap();
    assert!(!runtime.shell_content.contains_key(&key));
    assert!(runtime.shell_retirement_claims(key).next().is_none());
}
