//! Production policy-cycle capture/builder, actual Engine lowering and queue;
//! native device completion is supplied by Target, not KMS.
use super::*;

#[test]
fn policy_cycles_preserve_both_shell_sources_without_client_redraw() {
    let outputs = outputs();
    let mut runtime = LiveProductionVisualRuntime::new(&outputs, None).unwrap();
    let scene = LiveProductionCpuScene::new(outputs[0].size);
    let mut target = Target::new(&outputs);
    let mut store =
        sophia_runtime::ContentResourceStore::new(ContentLimits::prototype(grant())).unwrap();
    for (index, output) in outputs.iter().enumerate() {
        let lease = upload(
            &mut store,
            grant(),
            ContentResourceId {
                id: index as u64 + 1,
                generation: 1,
            },
        );
        runtime
            .set_shell_content_on_target(
                shell_frame(*output, index as u64 + 1, lease),
                &scene,
                Some(&mut target),
            )
            .unwrap();
        target.drain();
    }
    for cycle in 10..30 {
        // The exact capture and display-list builder invoked inside the CPU
        // policy callback. No new shell candidate is supplied in this loop.
        let captured = output_composition::OutputCompositionSnapshot::capture(&runtime);
        let mut frames = Vec::new();
        for output in outputs {
            let list = captured.display_list(output.id, &[]).unwrap();
            let expected = runtime.shell_content[&(output.id, LiveShellContentLayer::Shell)]
                .frame
                .images[0]
                .clone();
            let images: Vec<_> = list
                .commands
                .iter()
                .filter_map(|command| match command {
                    CompositorDisplayCommand::ContentImage(image) => Some(image),
                    _ => None,
                })
                .collect();
            assert_eq!(
                images,
                vec![&expected],
                "policy callback lost the retained bar"
            );
            let snapshot = output_scene_snapshot_from_committed_in_view(
                output.id,
                cycle,
                runtime.outputs.logical_viewport(output.id).unwrap(),
                &[],
                list,
                None,
            )
            .unwrap();
            let plans =
                build_output_head_plans(&snapshot, &target.head_targets(output.id)).unwrap();
            let heads = plans
                .iter()
                .map(|plan| LiveProductionHeadCompositionFrame {
                    head: plan.head,
                    scene_generation: plan.scene_generation,
                    target_generation: plan.target_generation,
                    mapping: plan.mapping,
                    logical_content_checksum: plan.logical_content_checksum,
                    frame: lower_cpu_head_composition_plan_with_caches(
                        plan,
                        &[],
                        &mut runtime.indicator_strip_cache.borrow_mut(),
                        &mut runtime.text_cache.borrow_mut(),
                    )
                    .unwrap(),
                })
                .collect();
            frames.push((output.id, heads));
        }
        if cycle == 10 {
            target.reject_output = Some(outputs[1].id);
            assert!(target.queue_ordinary_batch(frames).is_err());
            target.reject_output = None;
            for output in outputs {
                assert!(
                    target
                        .presented_frame(output.id)
                        .unwrap()
                        .compositor_display_list
                        .commands
                        .iter()
                        .any(|command| matches!(
                            command,
                            CompositorDisplayCommand::ContentImage(_)
                        ))
                );
            }
            continue;
        }
        target.queue_ordinary_batch(frames).unwrap();
        // Until simulated completion the preceding displayed content remains.
        for output in outputs {
            assert!(
                target
                    .presented_frame(output.id)
                    .unwrap()
                    .compositor_display_list
                    .commands
                    .iter()
                    .any(|command| matches!(command, CompositorDisplayCommand::ContentImage(_)))
            );
        }
        target.drain();
        for output in outputs {
            assert!(
                target
                    .presented_frame(output.id)
                    .unwrap()
                    .compositor_display_list
                    .commands
                    .iter()
                    .any(|command| matches!(command, CompositorDisplayCommand::ContentImage(_)))
            );
        }
    }
    target.teardown();
}

#[test]
fn policy_capture_retains_sources_and_preserves_application_shell_overlay_order() {
    let outputs = outputs();
    let mut runtime = LiveProductionVisualRuntime::new(&outputs, None).unwrap();
    let scene = LiveProductionCpuScene::new(outputs[0].size);
    let mut target = Target::new(&outputs);
    let mut store =
        sophia_runtime::ContentResourceStore::new(ContentLimits::prototype(grant())).unwrap();
    let resource = ContentResourceId {
        id: 1,
        generation: 1,
    };
    let lease = upload(&mut store, grant(), resource);
    runtime
        .set_shell_content_on_target(shell_frame(outputs[0], 1, lease), &scene, Some(&mut target))
        .unwrap();
    target.drain();
    let surface = SurfaceId::new(1, 1);
    let overlay_surface = SurfaceId::new(2, 1);
    runtime.presentation_order = vec![surface];
    runtime.surface_outputs.insert(surface, outputs[0].id);
    let overlay = CompositorDisplayCommand::Border(
        compositor_floating_outline(
            overlay_surface,
            Rect {
                x: 2,
                y: 2,
                width: 8,
                height: 8,
            },
            1,
            runtime.surface_chrome_style.focus_ring.color,
        )
        .unwrap(),
    );
    runtime.descriptor_overlay = Some(DescriptorOverlayProjection {
        output: outputs[0].id,
        generation: 1,
        geometry: Rect {
            x: 0,
            y: 0,
            width: 16,
            height: 16,
        },
        commands: vec![overlay.clone()],
        targets: vec![],
    });
    let captured = output_composition::OutputCompositionSnapshot::capture(&runtime);
    let committed = [CommittedSurfaceState::with_source(
        surface,
        1,
        Rect {
            x: 0,
            y: 0,
            width: 8,
            height: 8,
        },
        BufferSource::CpuBuffer { handle: 42 },
        Size {
            width: 8,
            height: 8,
        },
        Region::empty(),
    )];
    let actual = captured.display_list(outputs[0].id, &committed).unwrap();
    assert_eq!(
        actual,
        runtime
            .display_list_for_output(outputs[0].id, Rect::default(), &committed, &[surface])
            .unwrap()
    );
    assert!(
        matches!(actual.commands[0], CompositorDisplayCommand::Surface { surface: id } if id == surface)
    );
    assert!(matches!(
        actual.commands[1],
        CompositorDisplayCommand::ContentImage(_)
    ));
    assert_eq!(actual.commands[2], overlay);
    assert!(
        captured
            .display_list(outputs[1].id, &committed)
            .unwrap()
            .commands
            .is_empty()
    );
    // The captured cycle owns actual sources independently of the live map.
    runtime.shell_content.clear();
    drop(actual);
    target.teardown();
    retire(&mut store, grant(), resource);
    store.collect();
    assert!(store.take_event().is_none());
    assert!(matches!(
        captured
            .display_list(outputs[0].id, &committed)
            .unwrap()
            .commands[1],
        CompositorDisplayCommand::ContentImage(_)
    ));
    drop(captured);
    store.collect();
    assert!(store.take_event().is_some());
    assert!(store.take_event().is_none());
}

#[test]
fn thousand_presented_refreshes_keep_capture_on_both_outputs() {
    use sophia_engine::{
        ContentCaptureState, ContentPointerDisposition, resolve_content_pointer_event,
    };
    use sophia_protocol::{DeviceId, InputEventKind, Point, SeatId};
    let outputs = outputs();
    let mut runtime = LiveProductionVisualRuntime::new(&outputs, None).unwrap();
    let scene = LiveProductionCpuScene::new(outputs[0].size);
    let mut native = Target::new(&outputs);
    let mut store =
        sophia_runtime::ContentResourceStore::new(ContentLimits::prototype(grant())).unwrap();
    let leases: Vec<_> = outputs
        .iter()
        .enumerate()
        .map(|(i, _)| {
            upload(
                &mut store,
                grant(),
                ContentResourceId {
                    id: i as u64 + 1,
                    generation: 1,
                },
            )
        })
        .collect();
    for (i, output) in outputs.iter().enumerate() {
        runtime
            .set_shell_content_on_target(
                shell_frame(*output, i as u64 + 1, leases[i].clone()),
                &scene,
                Some(&mut native),
            )
            .unwrap();
        native.drain();
        runtime.publish_presented_input_layers(&native);
    }
    let mut capture = ContentCaptureState::default();
    for cycle in 0..1000 {
        let index = cycle % 2;
        let original = runtime.input_projections[index]
            .content
            .first()
            .unwrap()
            .clone();
        let target = &original.targets[0];
        let point = Point {
            x: f64::from(original.transform.viewport.x + target.allocation_logical.x) + 1.0,
            y: f64::from(original.transform.viewport.y + target.allocation_logical.y) + 1.0,
        };
        let press = resolve_content_pointer_event(
            &mut capture,
            SeatId::from_raw(1),
            DeviceId::from_raw(1),
            InputEventKind::PointerButton {
                button: 0x110,
                pressed: true,
            },
            Some(point),
            Some(&original),
            false,
        );
        assert_eq!(press, ContentPointerDisposition::Captured);
        let generation = cycle as u64 + 3;
        let mut frame = shell_frame(outputs[index], generation, leases[index].clone());
        // Raster identity changes; the target's client authority does not.
        frame.interaction_generation = original.interaction_generation;
        frame.targets[0] = original.targets[0].clone();
        frame.targets[0].candidate_generation = generation;
        frame.targets[0].presentation_epoch = 0;
        frame.targets[0].continuity = None;
        runtime
            .set_shell_content_on_target(frame, &scene, Some(&mut native))
            .unwrap();
        native.drain();
        runtime.publish_presented_input_layers(&native);
        let current = runtime.input_projections[index].content.first().unwrap();
        assert_eq!(
            current.targets[0].continuity,
            original.targets[0].continuity
        );
        assert_eq!(current.candidate_generation, generation);
        let release = resolve_content_pointer_event(
            &mut capture,
            SeatId::from_raw(1),
            DeviceId::from_raw(1),
            InputEventKind::PointerButton {
                button: 0x110,
                pressed: false,
            },
            Some(point),
            Some(current),
            false,
        );
        assert_eq!(
            release,
            ContentPointerDisposition::Activated(current.targets[0].clone())
        );
        let repeated = current.clone();
        runtime.publish_presented_input_layers(&native);
        assert_eq!(
            runtime.input_projections[index].content.first(),
            Some(&repeated),
            "observing the same displayed frame must not mint another presentation or token"
        );
        assert_eq!(runtime.input_projections.len(), 2);
        assert_eq!(store.usage().resident, 64);
        assert_eq!(store.usage().retiring, 0);
        assert!(
            runtime
                .input_projections
                .iter()
                .all(|p| p.content.first().unwrap().targets.len() == 1)
        );
    }
}

#[test]
fn retained_and_shell_admission_defer_a_recovering_nonrequired_output() {
    let outputs = outputs();
    let a = outputs[0].id;
    let b = outputs[1].id;
    let mut runtime = LiveProductionVisualRuntime::new(&outputs, None).unwrap();
    let scene = LiveProductionCpuScene::new(outputs[0].size);
    let mut target = Target::new(&outputs);
    target.recovering.insert(b); // Withdrawal still waits for worker completion.
    target.preview_withdraw_ready = false;
    let failure = crate::LivePreviewFrameFailure::test_failure(
        b,
        crate::LiveProductionNativeFrameId::from_raw(900),
        41,
        1,
        SurfaceId::new(1, 1),
    );
    target.preview_failures.insert(b, failure);
    runtime
        .recover_policy_preview_frames(&scene, &mut target)
        .unwrap();
    runtime
        .retained_projection_retirements
        .insert((a, LiveShellContentLayer::Shell), grant());
    assert!(
        runtime
            .queue_retained_projection(&scene, &mut target)
            .unwrap()
    );
    assert!(target.queue.pending(a));
    assert!(!target.queue.pending(b));
    assert!(runtime.retained_projection_pending);
    target.complete(a);
    runtime.publish_presented_input_layers(&target);
    let mut store =
        sophia_runtime::ContentResourceStore::new(ContentLimits::prototype(grant())).unwrap();
    let lease = upload(
        &mut store,
        grant(),
        ContentResourceId {
            id: 901,
            generation: 1,
        },
    );
    runtime
        .set_shell_content_on_target(shell_frame(outputs[0], 2, lease), &scene, Some(&mut target))
        .unwrap();
    assert!(target.queue.pending(a));
    assert!(!target.queue.pending(b));
    assert!(runtime.retained_projection_pending);
    target.complete(a);
    runtime.publish_presented_input_layers(&target);
    target.preview_withdraw_ready = true;
    runtime
        .recover_policy_preview_frames(&scene, &mut target)
        .unwrap();
    assert!(target.preview_failures.is_empty());
    assert!(
        runtime
            .queue_retained_projection(&scene, &mut target)
            .unwrap()
    );
    assert!(
        target.queue.pending(b),
        "the deferred output resumes after recovery"
    );
    target.drain();
    runtime.publish_presented_input_layers(&target);
    target.teardown();
}

#[test]
fn tab_candidate_waits_for_both_heads_and_keeps_root_coordinates() {
    use sophia_protocol::{
        PolicyTabGroup, ShellTabGroup, ShellV1Descriptor, ToplevelActionCapabilityRef,
    };
    let outputs = outputs();
    let mut runtime = LiveProductionVisualRuntime::new(&outputs, None).unwrap();
    let scene = LiveProductionCpuScene::new(outputs[0].size);
    let mut target = Target::new(&outputs);
    let groups = outputs.map(|output| PolicyTabGroup {
        output: output.id,
        group: output.id.raw(),
        geometry: Rect {
            height: 24,
            ..runtime.outputs.logical_viewport(output.id).unwrap()
        },
        focused: true,
        selected: Some(SurfaceId::new(1, 1)),
        members: vec![SurfaceId::new(1, 1)],
    });
    assert_ne!(groups[1].geometry.x, 0);
    let bars = groups
        .iter()
        .enumerate()
        .map(|(i, group)| {
            let slot = i as u16 + 1;
            let entries = ShellTabGroup {
                slot: slot.into(),
                output: group.output,
                focused: true,
                selected_slot: Some(slot),
                entries: vec![ShellV1Descriptor {
                    slot,
                    generation: 8,
                    label: None,
                    trust_level: sophia_protocol::TrustLevel::Trusted,
                    attention: sophia_protocol::AttentionState::None,
                    action: ToplevelActionCapabilityRef {
                        token: slot.into(),
                        issuer_epoch: 3,
                        issuer_revocation_epoch: 4,
                        recipient_epoch: 5,
                        target_slot: slot,
                        target_generation: 8,
                    },
                }],
            };
            sophia_engine::tab_bar_projection(group, (1 << 63) | 7, Some(&entries))
        })
        .collect::<Vec<_>>();
    runtime.indicator_publication = Some(sophia_engine::PolicyIndicatorPublication {
        tab_groups: groups.to_vec(),
        generation: 1,
        connection_epoch: Some(1),
        indicators: Vec::new(),
        output_statuses: Vec::new(),
    });
    runtime.tab_bars = bars.clone();
    runtime
        .queue_retained_projection(&scene, &mut target)
        .unwrap();
    target.complete(outputs[0].id);
    runtime.publish_presented_input_layers(&target);
    assert!(!runtime.tab_bars_presented(&bars));
    assert!(runtime.input_projections[0].descriptor_targets.is_empty());
    target.complete(outputs[1].id);
    runtime.publish_presented_input_layers(&target);
    assert!(runtime.tab_bars_presented(&bars));
    for (projection, bar) in runtime.input_projections.iter().zip(&bars) {
        assert_eq!(projection.descriptor_targets, bar.targets);
        assert_eq!(projection.tab_occlusions, [bar.geometry]);
    }
    target.teardown();
}

/// A window over part of a tab takes that tab's target away. A move gives it
/// back only when the repainted frame completes, and a removal by itself gives
/// nothing back (t018).
#[test]
fn a_partly_covered_tab_regains_its_target_after_the_window_leaves() {
    use sophia_protocol::{
        PolicyTabGroup, ShellTabGroup, ShellV1Descriptor, ToplevelActionCapabilityRef,
    };
    let outputs = outputs();
    let output = outputs[1].id;
    let mut runtime = LiveProductionVisualRuntime::new(&outputs, None).unwrap();
    let mut scene = LiveProductionCpuScene::new(outputs[0].size);
    let mut target = Target::new(&outputs);
    let viewport = runtime.outputs.logical_viewport(output).unwrap();
    assert_ne!(viewport.x, 0);

    let members = vec![SurfaceId::new(1, 1), SurfaceId::new(2, 1)];
    let group = PolicyTabGroup {
        output,
        group: 2,
        geometry: Rect {
            height: 24,
            ..viewport
        },
        focused: true,
        selected: Some(members[0]),
        members,
    };
    let entries = ShellTabGroup {
        slot: 1,
        output,
        focused: true,
        selected_slot: Some(1),
        entries: [1_u16, 2]
            .map(|slot| ShellV1Descriptor {
                slot,
                generation: 8,
                label: None,
                trust_level: sophia_protocol::TrustLevel::Trusted,
                attention: sophia_protocol::AttentionState::None,
                action: ToplevelActionCapabilityRef {
                    token: slot.into(),
                    issuer_epoch: 3,
                    issuer_revocation_epoch: 4,
                    recipient_epoch: 5,
                    target_slot: slot,
                    target_generation: 8,
                },
            })
            .to_vec(),
    };
    let bar = sophia_engine::tab_bar_projection(&group, (1 << 63) | 7, Some(&entries));
    let [first, second] = <[_; 2]>::try_from(bar.targets.clone()).unwrap();
    let bar_rects = [first.geometry, second.geometry];
    runtime.indicator_publication = Some(sophia_engine::PolicyIndicatorPublication {
        tab_groups: vec![group],
        generation: 1,
        connection_epoch: Some(1),
        indicators: Vec::new(),
        output_statuses: Vec::new(),
    });
    runtime.tab_bars = vec![bar];

    // Smaller than either tab, so part of the covered tab stays exposed.
    let window = SurfaceId::new(5, 1);
    let size = Size {
        width: 16,
        height: 16,
    };
    let over = |tab: Rect| Rect {
        x: tab.x + 8,
        y: tab.y + 4,
        width: size.width,
        height: size.height,
    };
    let source = BufferSource::CpuBuffer { handle: 55 };
    scene
        .apply_updates([LiveCpuBufferUpdate::Replace(LiveCpuBufferSource {
            pixel_version: None,
            handle: 55,
            generation: 1,
            size,
            stride: 64,
            format: LIVE_RENDERER_SCANOUT_FORMAT_XRGB8888,
            bytes: std::sync::Arc::new(vec![40; 16 * 16 * 4]).into(),
        })])
        .unwrap();
    let transaction = SurfaceTransaction {
        transaction: TransactionId::from_raw(55),
        authority: AuthorityKind::SophiaX,
        surface: window,
        namespace: None,
        target_geometry: over(first.geometry),
        presentation_extent: size,
        content: SurfaceContentSet::singleton(source, size),
        damage: Region::single(Rect {
            x: 0,
            y: 0,
            width: size.width,
            height: size.height,
        }),
        readiness: SurfaceTransactionReadiness::Ready,
        timeout_msec: 250,
        previous_committed_generation: 0,
        input_region: None,
    };
    runtime
        .prepare_authority_transactions(transaction.transaction, &[transaction], &[])
        .unwrap();
    let mut layer = LayerSnapshot {
        translation: None,
        surface: window,
        authority_local_id: None,
        namespace: None,
        stack_rank: 0,
        geometry: over(first.geometry),
        source,
        source_size: size,
        damage: Region::empty(),
        opacity: 1.0,
        crop: None,
        transform: Transform::IDENTITY,
        generation: 1,
        resize_sync: ResizeSyncCapability::ImplicitOnly,
        output: Some(output),
        input_region: None,
    };
    runtime.apply_presentation_layout(std::slice::from_ref(&layer), &[]);
    assert!(
        runtime
            .queue_retained_projection(&scene, &mut target)
            .unwrap()
    );
    target.drain();
    runtime.publish_presented_input_layers(&target);
    let shown = &runtime.input_projections[1];
    assert_eq!(shown.layers.len(), 1);
    assert_eq!(shown.layers[0].geometry, over(first.geometry));
    assert_eq!(shown.descriptor_targets, std::slice::from_ref(&second));
    assert_eq!(
        shown.tab_occlusions, bar_rects,
        "the covered tab still keeps its exposed part from applications"
    );
    let epoch = shown.epoch;

    // The window moves to the other tab. Committed and queued is not shown.
    layer.geometry = over(second.geometry);
    assert!(runtime.apply_presentation_layout(std::slice::from_ref(&layer), &[]));
    assert_eq!(
        runtime.committed_surfaces()[0].geometry,
        over(second.geometry)
    );
    assert!(
        runtime
            .queue_retained_projection(&scene, &mut target)
            .unwrap()
    );
    assert!(target.queue.pending(output));
    runtime.publish_presented_input_layers(&target);
    let shown = &runtime.input_projections[1];
    assert_eq!(shown.layers[0].geometry, over(first.geometry));
    assert_eq!(shown.descriptor_targets, std::slice::from_ref(&second));
    assert_eq!(shown.epoch, epoch);
    target.drain();
    runtime.publish_presented_input_layers(&target);
    let shown = &runtime.input_projections[1];
    assert_eq!(shown.layers[0].geometry, over(second.geometry));
    assert_eq!(shown.descriptor_targets, std::slice::from_ref(&first));
    assert_eq!(shown.tab_occlusions, bar_rects);
    assert!(shown.epoch > epoch);
    let epoch = shown.epoch;

    // Removal stops the window's input at once, but the tab under it waits.
    assert!(runtime.apply_presentation_layout(&[], &[]));
    assert!(
        runtime
            .queue_retained_projection(&scene, &mut target)
            .unwrap()
    );
    assert!(target.queue.pending(output));
    let shown = &runtime.input_projections[1];
    assert!(shown.layers.is_empty());
    assert_eq!(shown.descriptor_targets, std::slice::from_ref(&first));
    assert_eq!(shown.tab_occlusions, bar_rects);
    assert!(shown.epoch > epoch);

    // Republish while the old pixels still cover tab two, as on another head’s flip.
    runtime.publish_presented_input_layers(&target);
    let shown = &runtime.input_projections[1];
    assert!(shown.layers.is_empty());
    assert_eq!(
        shown.descriptor_targets,
        std::slice::from_ref(&first),
        "republishing the old frame made a covered tab clickable"
    );
    assert!(target.queue.pending(output));
    target.drain();
    runtime.publish_presented_input_layers(&target);
    let shown = &runtime.input_projections[1];
    assert!(shown.layers.is_empty());
    assert_eq!(shown.descriptor_targets, [first, second]);
    assert_eq!(shown.tab_occlusions, bar_rects);
    target.teardown();
}
