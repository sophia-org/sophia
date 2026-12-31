//! Actual intake/queue/projection with supplied device completion, not KMS.
use super::*;

#[test]
fn exact_component_removal_retains_bar_and_waits_for_actual_replacement() {
    let outputs = outputs();
    let mut runtime = LiveProductionVisualRuntime::new(&outputs, None).unwrap();
    let scene = LiveProductionCpuScene::new(outputs[0].size);
    let mut target = Target::new(&outputs);
    let bar = grant();
    let menu = ContentGrant {
        connection_epoch: 20,
        content_grant_epoch: 21,
    };
    let mut bar_store =
        sophia_runtime::ContentResourceStore::new(ContentLimits::prototype(bar)).unwrap();
    let mut menu_store =
        sophia_runtime::ContentResourceStore::new(ContentLimits::prototype(menu)).unwrap();
    let id = ContentResourceId {
        id: 1,
        generation: 1,
    };
    runtime
        .set_shell_component_content_on_target(
            shell_frame(outputs[0], 1, upload(&mut bar_store, bar, id)),
            LiveShellContentLayer::Shell,
            &scene,
            Some(&mut target),
        )
        .unwrap();
    target.complete(outputs[0].id);
    runtime.publish_presented_input_layers(&target);
    let bar_epoch = runtime
        .shell_content_presentation_epoch(outputs[0].id, bar, 1)
        .unwrap();
    let held = upload(&mut menu_store, menu, id);
    let mut menu_frame = shell_frame(outputs[0], 1, held.clone());
    menu_frame.allocations.push((
        menu_frame.targets[0].allocation,
        menu_frame.targets[0].allocation_logical,
        menu_frame.targets[0].allocation_pixel,
    ));
    runtime
        .set_shell_component_content_on_target(
            menu_frame,
            LiveShellContentLayer::Launcher,
            &scene,
            Some(&mut target),
        )
        .unwrap();
    // Prepared is not enough to discard the original candidate obligation.
    assert_eq!(
        runtime
            .remove_shell_component_content_on_target(
                outputs[0].id,
                LiveShellContentLayer::Launcher,
                menu,
                1,
                &scene,
                Some(&mut target)
            )
            .unwrap(),
        None
    );
    assert!(
        runtime.shell_content[&(outputs[0].id, LiveShellContentLayer::Launcher)]
            .interaction_revoked
    );
    target.complete(outputs[0].id);
    runtime.publish_presented_input_layers(&target);
    let binding = runtime.input_projections[0]
        .content
        .iter()
        .find(|v| v.grant == menu)
        .unwrap();
    assert!(!binding.authority_current);
    assert!(!binding.allocations.is_empty()); // old pixels remain occluding
    let mut capture = sophia_engine::ContentCaptureState::default();
    for pressed in [true, false] {
        let result = sophia_engine::resolve_content_pointer_stack(
            &mut capture,
            sophia_protocol::SeatId::from_raw(1),
            sophia_protocol::DeviceId::from_raw(1),
            sophia_protocol::InputEventKind::PointerButton {
                button: 0x110,
                pressed,
            },
            Some(sophia_protocol::Point { x: 1.0, y: 1.0 }),
            &runtime.input_projections[0].content,
            None,
            false,
        );
        assert!(!matches!(
            result,
            sophia_engine::ContentPointerDisposition::Pass
                | sophia_engine::ContentPointerDisposition::Activated(_)
        ));
    }
    let old_menu = runtime.shell_content[&(outputs[0].id, LiveShellContentLayer::Launcher)].clone();
    let old_bar = runtime.shell_content[&(outputs[0].id, LiveShellContentLayer::Shell)].clone();
    target.reject_output = Some(outputs[0].id);
    assert!(
        runtime
            .remove_shell_component_content_on_target(
                outputs[0].id,
                LiveShellContentLayer::Launcher,
                menu,
                1,
                &scene,
                Some(&mut target)
            )
            .is_err()
    );
    assert_eq!(
        runtime.shell_content[&(outputs[0].id, LiveShellContentLayer::Launcher)],
        old_menu
    );
    assert_eq!(
        runtime.shell_content[&(outputs[0].id, LiveShellContentLayer::Shell)],
        old_bar
    );
    assert!(runtime.retained_projection_retirements.is_empty());
    assert_eq!(held.cpu_bytes().unwrap().len(), 32);
    target.reject_output = None;
    assert!(
        runtime
            .set_shell_component_content_on_target(
                shell_frame(outputs[0], 2, held.clone()),
                LiveShellContentLayer::Launcher,
                &scene,
                Some(&mut target)
            )
            .is_err()
    );
    assert_eq!(
        runtime.shell_content[&(outputs[0].id, LiveShellContentLayer::Launcher)],
        old_menu
    );
    target.reject_output = None;
    let removal = runtime
        .remove_shell_component_content_on_target(
            outputs[0].id,
            LiveShellContentLayer::Launcher,
            menu,
            1,
            &scene,
            Some(&mut target),
        )
        .unwrap()
        .unwrap();
    assert!(!runtime.shell_component_removal_presented(removal));
    runtime.publish_presented_input_layers(&target);
    assert!(!runtime.shell_component_removal_presented(removal));
    assert_eq!(runtime.input_projections[0].content.len(), 2);
    target.complete(outputs[0].id);
    runtime.publish_presented_input_layers(&target);
    assert!(runtime.shell_component_removal_presented(removal));
    assert_eq!(runtime.input_projections[0].content.len(), 1);
    assert_eq!(runtime.input_projections[0].content[0].grant, bar);
    assert_eq!(
        runtime.shell_content_presentation_epoch(outputs[0].id, bar, 1),
        Some(bar_epoch)
    );
    assert_eq!(held.cpu_bytes().unwrap().len(), 32); // receipt does not claim consumer release
    // A stale close cannot revoke/remove a successor, even in the same grant.
    runtime
        .set_shell_component_content_on_target(
            shell_frame(outputs[0], 2, held),
            LiveShellContentLayer::Launcher,
            &scene,
            Some(&mut target),
        )
        .unwrap();
    assert!(
        runtime
            .remove_shell_component_content_on_target(
                outputs[0].id,
                LiveShellContentLayer::Launcher,
                menu,
                1,
                &scene,
                Some(&mut target)
            )
            .is_err()
    );
    assert!(!runtime.shell_component_removal_presented(removal));
    assert!(
        !runtime.shell_content[&(outputs[0].id, LiveShellContentLayer::Launcher)]
            .interaction_revoked
    );
}

#[test]
fn revoked_bar_resource_and_displayed_copy_have_independent_owners() {
    let head = outputs()[0];
    let mut runtime = LiveProductionVisualRuntime::new(&[head], None).unwrap();
    let scene = LiveProductionCpuScene::new(head.size);
    let mut target = Target::new(&[head]);
    let grant = grant();
    let mut limits = ContentLimits::prototype(grant);
    limits.max_resource_bytes = 32;
    limits.max_resident_bytes = 32;
    let mut store = sophia_runtime::ContentResourceStore::new(limits).unwrap();
    let resource = ContentResourceId {
        id: 1,
        generation: 1,
    };
    let lease = upload(&mut store, grant, resource);
    let mut extra = lease.description().clone();
    extra.resource.id += 1;
    assert_eq!(
        store.begin_isb(TransactionId::from_raw(2), extra, 0),
        Err(sophia_runtime::ContentStoreError::Budget)
    );
    assert_eq!(store.usage().backing, 32);
    runtime
        .set_shell_component_content_on_target(
            shell_frame(head, 1, lease),
            LiveShellContentLayer::Shell,
            &scene,
            Some(&mut target),
        )
        .unwrap();
    target.complete(head.id);
    runtime.publish_presented_input_layers(&target);
    store.revoke();
    store.collect();
    assert_eq!(store.usage().backing, 32, "displayed at revocation");
    runtime.revoke_shell_content_retirement_claims(grant);
    let successor = ContentGrant {
        connection_epoch: 8,
        content_grant_epoch: 10,
    };
    let mut fresh =
        sophia_runtime::ContentResourceStore::new(ContentLimits::prototype(successor)).unwrap();
    runtime
        .set_shell_component_content_on_target(
            shell_frame(head, 1, upload(&mut fresh, successor, resource)),
            LiveShellContentLayer::Shell,
            &scene,
            Some(&mut target),
        )
        .unwrap();
    store.collect();
    assert_eq!(
        store.usage().backing,
        0,
        "accepted pixels have no remaining reader"
    );
    assert_eq!(
        target.backing_owners.get(),
        1,
        "predecessor still displayed"
    );
    target.begin_render(head.id);
    target.finish_render(head.id);
    let wrong = crate::NativeFrameOwner::new().frame(head.id, RenderHeadId::from_raw(1), 1, 1);
    assert!(!target.flip(head.id, Some(wrong)));
    runtime.publish_presented_input_layers(&target);
    assert!(
        runtime
            .shell_content_presentation_epoch(head.id, successor, 1)
            .is_none()
    );
    store.collect();
    assert_eq!(
        target.backing_owners.get(),
        2,
        "wrong flip releases neither copy"
    );
    assert!(target.flip(head.id, None));
    runtime.publish_presented_input_layers(&target);
    assert!(
        runtime
            .shell_content_presentation_epoch(head.id, successor, 1)
            .is_some()
    );
    assert_eq!(target.backing_owners.get(), 1, "only the successor remains");
    assert!(
        !target.flip(head.id, None),
        "duplicate replacement callback"
    );
    runtime.publish_presented_input_layers(&target);
    assert_eq!(target.backing_owners.get(), 1);
    assert_eq!(fresh.usage().backing, 32);
}

#[test]
fn disconnected_launcher_stops_repainting_but_occludes_until_replaced() {
    let head = outputs()[0];
    for presented in [false, true] {
        let mut runtime = LiveProductionVisualRuntime::new(&[head], None).unwrap();
        let scene = LiveProductionCpuScene::new(head.size);
        let mut target = Target::new(&[head]);
        let menu = grant();
        let mut store =
            sophia_runtime::ContentResourceStore::new(ContentLimits::prototype(menu)).unwrap();
        let source = upload(
            &mut store,
            menu,
            ContentResourceId {
                id: 1,
                generation: 1,
            },
        );
        runtime
            .set_shell_component_content_on_target(
                shell_frame(head, 1, source),
                LiveShellContentLayer::Launcher,
                &scene,
                Some(&mut target),
            )
            .unwrap();
        if presented {
            target.complete(head.id);
            runtime.publish_presented_input_layers(&target);
            assert!(runtime.input_projections[0].content[0].authority_current);
        }
        let stale = ContentGrant {
            connection_epoch: 1,
            content_grant_epoch: 1,
        };
        assert_eq!(runtime.revoke_shell_content_retirement_claims(stale), 0);
        assert!(
            runtime
                .shell_content
                .contains_key(&(head.id, LiveShellContentLayer::Launcher))
        );
        store.revoke();
        runtime.revoke_shell_content_retirement_claims(menu);
        assert!(runtime.retained_projection_pending);
        assert_eq!(
            runtime
                .display_list(&[], &[])
                .unwrap()
                .content_images()
                .count(),
            0
        );
        if !presented {
            store.collect();
            assert_eq!(
                store.usage().backing,
                32,
                "the queued reader still owns its source"
            );
            target.complete(head.id);
            runtime.publish_presented_input_layers(&target);
        }
        let bindings = &runtime.input_projections[0].content;
        assert_eq!(bindings[0].grant, menu);
        assert!(!bindings[0].authority_current);
        assert!(
            sophia_engine::content_binding_at_point(
                bindings,
                Some(sophia_protocol::Point { x: 1.0, y: 1.0 })
            )
            .is_some()
        );
        assert!(
            runtime
                .queue_retained_projection(&scene, &mut target)
                .unwrap()
        );
        assert_eq!(runtime.input_projections[0].content.len(), 1);
        target.complete(head.id);
        runtime.publish_presented_input_layers(&target);
        assert!(runtime.input_projections[0].content.is_empty());
        store.collect();
        assert_eq!(store.usage().backing, 0);
        assert_eq!(runtime.revoke_shell_content_retirement_claims(menu), 0);
        assert!(!runtime.retained_projection_pending);
    }
}
