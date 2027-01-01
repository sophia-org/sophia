//! Real composition owners with supplied device completion, not physical KMS.
use super::*;

/// A bar and its popout in one admitted candidate.
pub(super) fn with_popout(
    output: HeadlessOutput,
    grant: sophia_protocol::ContentGrant,
    bar: sophia_runtime::ContentResourceLease,
    popup: sophia_runtime::ContentResourceLease,
) -> (
    LiveShellContentFrame,
    sophia_protocol::ContentAllocationId,
    sophia_protocol::ContentAllocationId,
) {
    let mut frame = shell_frame(output, 1, bar);
    let parent = frame.targets[0].allocation;
    let allocation = sophia_protocol::ContentAllocationId {
        id: 20,
        generation: 1,
    };
    let mut image = frame.images[0].clone();
    image.node = CompositorNodeId::ShellContent {
        grant,
        output: output.id,
        candidate: 1,
        surface: 1,
        placement: 1,
    };
    image.geometry_px.y = 3;
    image.resource = popup.into();
    frame.images.push(image);
    let mut popup_target = frame.targets[0].clone();
    popup_target.allocation = allocation;
    popup_target.allocation_logical.y = 3;
    popup_target.allocation_pixel.y = 3;
    frame.allocations.push((
        allocation,
        popup_target.allocation_logical,
        popup_target.allocation_pixel,
    ));
    frame.targets.push(popup_target);
    frame.popouts.push(sophia_engine::PresentedContentPopout {
        allocation,
        parent,
        surface_index: 1,
    });
    (frame, parent, allocation)
}

#[test]
fn popout_withdrawal_preserves_parent_and_retains_old_pixels_until_replacement() {
    let outputs = outputs();
    let mut runtime = LiveProductionVisualRuntime::new(&outputs, None).unwrap();
    let scene = LiveProductionCpuScene::new(outputs[0].size);
    let mut target = Target::new(&outputs);
    let grant = grant();
    let mut resources =
        sophia_runtime::ContentResourceStore::new(ContentLimits::prototype(grant)).unwrap();
    let bar = upload(
        &mut resources,
        grant,
        ContentResourceId {
            id: 1,
            generation: 1,
        },
    );
    let popup = upload(
        &mut resources,
        grant,
        ContentResourceId {
            id: 2,
            generation: 1,
        },
    );
    let (frame, parent, allocation) = with_popout(outputs[0], grant, bar, popup.clone());
    let output = frame.content_output;
    resources
        .retire(
            TransactionId::from_raw(4),
            &sophia_protocol::ContentResourceRetire {
                grant,
                resource: ContentResourceId {
                    id: 2,
                    generation: 1,
                },
            },
        )
        .unwrap();
    runtime
        .set_shell_content_on_target(frame, &scene, Some(&mut target))
        .unwrap();
    assert!(
        !runtime
            .withdraw_shell_popout_on_target(grant, output, allocation, &scene, Some(&mut target))
            .unwrap()
    );
    target.complete(outputs[0].id);
    runtime.publish_presented_input_layers(&target);
    assert!(!runtime.input_projections[0].content[0].authority_current);
    let original_epoch = runtime.input_projections[0].content[0].presentation_epoch;

    target.reject_output = Some(outputs[0].id);
    assert!(
        runtime
            .withdraw_shell_popout_on_target(grant, output, allocation, &scene, Some(&mut target))
            .is_err()
    );
    let key = (outputs[0].id, LiveShellContentLayer::Shell);
    assert_eq!(runtime.shell_content[&key].frame.images.len(), 2);
    assert_eq!(popup.cpu_bytes().unwrap().len(), 32);
    target.reject_output = None;
    assert!(
        runtime
            .withdraw_shell_popout_on_target(grant, output, allocation, &scene, Some(&mut target))
            .unwrap()
    );
    assert_eq!(runtime.shell_content[&key].frame.images.len(), 1);
    assert_eq!(runtime.shell_content[&key].frame.targets.len(), 1);
    assert_eq!(
        runtime.shell_content[&key].frame.targets[0].allocation,
        parent
    );
    assert!(!runtime.input_projections[0].content[0].authority_current);
    assert_eq!(runtime.input_projections[0].content[0].popouts.len(), 1);
    runtime.publish_presented_input_layers(&target);
    assert_eq!(
        runtime.input_projections[0].content[0].popouts.len(),
        1,
        "enqueue is not presentation"
    );
    target.complete(outputs[0].id);
    runtime.publish_presented_input_layers(&target);
    let binding = &runtime.input_projections[0].content[0];
    assert!(binding.authority_current);
    assert_eq!(
        binding.presentation_epoch, original_epoch,
        "unchanged parent actions still name the candidate's original Presented receipt"
    );
    assert!(binding.popouts.is_empty());
    assert_eq!(binding.targets.len(), 1);
    assert_eq!(
        popup.cpu_bytes().unwrap().len(),
        32,
        "an independent lease still owns the pixels"
    );
    resources.collect();
    assert_eq!(resources.usage().retiring, 32);
    drop(popup);
    resources.collect();
    assert_eq!(resources.usage().retiring, 32);
    assert_eq!(
        released(&mut resources),
        vec![ContentResourceId {
            id: 2,
            generation: 1
        }]
    );
    assert_eq!(
        resources.usage().retiring,
        0,
        "the final lease and release journal confirmation end resource credit"
    );
    let mut wrong_grant = grant;
    wrong_grant.connection_epoch += 1;
    assert!(
        runtime
            .withdraw_shell_popout_on_target(wrong_grant, output, parent, &scene, Some(&mut target))
            .unwrap()
    );
    assert_eq!(
        runtime.shell_content[&key].frame.targets[0].allocation,
        parent
    );
}

pub(super) fn cover() -> Option<sophia_engine::SessionLockCover> {
    Some(sophia_engine::SessionLockCover::fill(
        sophia_engine::SessionLockEpoch::from_raw(7).unwrap(),
        sophia_engine::CompositorRgb8 {
            red: 0,
            green: 0,
            blue: 0,
        },
    ))
}

/// Withdraw at each moment of a lock. Unlock must show the bar alone, with
/// its receipt, and the candidate must always reach a presentation.
#[test]
fn a_popout_withdrawn_under_the_lock_cover_does_not_return_at_unlock() {
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Moment {
        CoverQueued,
        CoverShown,
        NeverPresented,
    }
    for moment in [
        Moment::CoverQueued,
        Moment::CoverShown,
        Moment::NeverPresented,
    ] {
        let outputs = outputs();
        let id = outputs[0].id;
        let mut runtime = LiveProductionVisualRuntime::new(&outputs, None).unwrap();
        let scene = LiveProductionCpuScene::new(outputs[0].size);
        let mut target = Target::new(&outputs);
        let grant = grant();
        let mut resources =
            sophia_runtime::ContentResourceStore::new(ContentLimits::prototype(grant)).unwrap();
        let [bar, popup] = [1, 2].map(|id| {
            upload(
                &mut resources,
                grant,
                ContentResourceId { id, generation: 1 },
            )
        });
        let (frame, parent, allocation) = with_popout(outputs[0], grant, bar, popup);
        let output = frame.content_output;
        runtime
            .set_shell_content_on_target(frame, &scene, Some(&mut target))
            .unwrap();
        let mut receipt = None;
        if moment != Moment::NeverPresented {
            target.complete(id);
            runtime.publish_presented_input_layers(&target);
            receipt = runtime.shell_content_presentation_epoch(id, grant, 1);
            assert!(receipt.is_some());
        }
        runtime
            .set_session_lock_on(cover(), &scene, Some(&mut target))
            .unwrap();
        if moment == Moment::NeverPresented {
            assert!(
                !runtime
                    .withdraw_shell_popout_on_target::<Target>(
                        grant, output, allocation, &scene, None
                    )
                    .unwrap(),
                "an earlier frame can still present this candidate"
            );
        }
        if moment != Moment::CoverQueued {
            target.complete(id);
            runtime.publish_presented_input_layers(&target);
        }
        if moment == Moment::CoverShown {
            assert!(runtime.input_projections[0].content.is_empty());
        }
        if moment == Moment::NeverPresented {
            // The submitted frame goes first, so its candidate gets its result.
            receipt = runtime.shell_content_presentation_epoch(id, grant, 1);
            assert!(receipt.is_some());
        }
        assert!(
            runtime
                .withdraw_shell_popout_on_target::<Target>(grant, output, allocation, &scene, None)
                .unwrap(),
            "{moment:?}: no repaint is needed under the cover"
        );
        if moment == Moment::NeverPresented {
            assert!(
                runtime
                    .queue_retained_projection(&scene, &mut target)
                    .unwrap()
            );
        }
        if moment != Moment::CoverShown {
            target.complete(id);
            runtime.publish_presented_input_layers(&target);
            assert!(runtime.input_projections[0].content.is_empty());
        }
        runtime
            .set_session_lock_on(None, &scene, Some(&mut target))
            .unwrap();
        target.complete(id);
        runtime.publish_presented_input_layers(&target);
        let binding = &runtime.input_projections[0].content[0];
        assert!(binding.authority_current, "{moment:?}");
        assert!(binding.popouts.is_empty(), "{moment:?}");
        assert_eq!(binding.targets.len(), 1);
        assert_eq!(binding.targets[0].allocation, parent);
        assert_eq!(
            runtime.shell_content_presentation_epoch(id, grant, 1),
            receipt,
            "{moment:?}: the bar keeps its receipt"
        );
        assert_eq!(runtime.tab_frames[&id].content_images().count(), 1);
    }
}

/// The cover is shown before an accepted candidate could be. Unlock restores
/// what that candidate replaced, but never a popout.
#[test]
fn a_candidate_the_cover_overtook_leaves_only_the_bar_it_replaced() {
    for replaces_a_bar in [true, false] {
        let outputs = outputs();
        let id = outputs[0].id;
        let mut runtime = LiveProductionVisualRuntime::new(&outputs, None).unwrap();
        let scene = LiveProductionCpuScene::new(outputs[0].size);
        let mut target = Target::new(&outputs);
        let grant = grant();
        let mut resources =
            sophia_runtime::ContentResourceStore::new(ContentLimits::prototype(grant)).unwrap();
        let [bar, popup, next] = [1, 2, 3].map(|id| {
            upload(
                &mut resources,
                grant,
                ContentResourceId { id, generation: 1 },
            )
        });
        let mut receipt = None;
        if replaces_a_bar {
            let (frame, ..) = with_popout(outputs[0], grant, bar, popup);
            runtime
                .set_shell_content_on_target(frame, &scene, Some(&mut target))
                .unwrap();
            target.complete(id);
            runtime.publish_presented_input_layers(&target);
            receipt = runtime.shell_content_presentation_epoch(id, grant, 1);
            assert!(receipt.is_some());
        }
        // Someone else's repaint is in flight, so this candidate's is owed.
        let frames = runtime
            .retained_output_head_composition_frames(&scene, &target)
            .unwrap();
        target
            .queue_retained_batch(frames, &BTreeSet::from([id]))
            .unwrap();
        target.begin_render(id);
        target.finish_render(id);
        runtime
            .set_shell_content_on_target(
                shell_frame(outputs[0], 2, next),
                &scene,
                Some(&mut target),
            )
            .unwrap();
        assert!(!target.queue.pending(id), "the repaint is still owed");
        runtime
            .set_session_lock_on(cover(), &scene, Some(&mut target))
            .unwrap();
        assert!(target.flip(id, None));
        runtime.publish_presented_input_layers(&target);
        let output = sophia_protocol::ContentOutputId {
            id: id.raw(),
            generation: 1,
        };
        assert!(!runtime.shell_candidate_covered(output, grant, 2));
        runtime
            .queue_retained_projection(&scene, &mut target)
            .unwrap();
        target.complete(id);
        runtime.publish_presented_input_layers(&target);
        assert!(runtime.shell_candidate_covered(output, grant, 2));
        assert!(!runtime.shell_candidate_covered(output, grant, 1));
        let later = sophia_protocol::ContentOutputId {
            generation: 2,
            ..output
        };
        assert!(!runtime.shell_candidate_covered(later, grant, 2));

        runtime
            .set_session_lock_on(None, &scene, Some(&mut target))
            .unwrap();
        target.complete(id);
        runtime.publish_presented_input_layers(&target);
        assert_eq!(
            runtime.shell_content_presentation_epoch(id, grant, 1),
            receipt
        );
        assert_eq!(
            runtime.tab_frames[&id].content_images().count(),
            usize::from(replaces_a_bar)
        );
        assert!(
            runtime.input_projections[0]
                .content
                .iter()
                .all(|binding| binding.popouts.is_empty())
        );
        assert!(runtime.shell_candidate_covered(output, grant, 2));
        runtime.revoke_shell_content_retirement_claims(grant);
        assert!(!runtime.shell_candidate_covered(output, grant, 2));
    }
}
