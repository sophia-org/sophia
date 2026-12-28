use super::*;
use sophia_protocol::{
    LayoutNodeCapabilities, LayoutNodeKind, OutputId, PolicyInteractionPhase as Phase,
    PolicyOutputProjection, PolicyPresentationState, PolicyProjectionOutcome,
    PolicyProjectionProposal, PolicyRequestCause, PolicySurfaceKind, PolicySurfacePlacement,
    PolicySurfaceSnapshot, PolicyTransform, SurfaceConstraints, SurfacePlacementPreference,
    SurfacePresentationRole,
};

pub(super) type Topology = (
    ReloadFixture,
    PersistentLiveLayout,
    [sophia_engine::HeadlessOutput; 2],
);

// Supplied committed policy and authority facts; no card, WM process or pixel
// retirement. The topology update, scene validation and outgoing cycle are real.
pub(super) fn occupied_outputs() -> Topology {
    let mut fixture = ReloadFixture::new();
    let left = sophia_engine::HeadlessOutput::deterministic();
    let right = sophia_engine::HeadlessOutput {
        id: OutputId::from_raw(2),
        ..left
    };
    let outputs = [left, right];
    let mut layout = PersistentLiveLayout::default();
    fixture
        .wm
        .update_output_work_areas_at(&layout, &outputs, &wm_output_bounds(&outputs), left)
        .unwrap();
    let public = fixture.wm.public.as_mut().unwrap();
    public.queue.clear();
    let mut scene = public.reducer.scene().clone();
    scene.generation += 1;
    for (index, output) in scene.outputs.iter_mut().enumerate() {
        let surface = SurfaceId::new(91 + index as u32, 1);
        let geometry = Rect {
            width: 100,
            height: 100,
            ..output.bounds
        };
        let constraints = SurfaceConstraints {
            min_size: None,
            max_size: None,
        };
        let client = sophia_protocol::AuthorityClientId::from_raw(index as u64 + 1);
        let mut batch = wm_update_coordinator_batch(TransactionId::from_raw(index as u64 + 1));
        batch.client = Some(client);
        batch
            .surface_routes
            .push(sophia_protocol::AuthoritySurfaceRouteObservation {
                surface,
                client,
                admission: None,
            });
        batch.surface_presentations.push(
            sophia_protocol::AuthoritySurfacePresentationObservation {
                surface,
                role: SurfacePresentationRole::PolicyManaged,
                kind: LayoutNodeKind::Toplevel,
                placement_preference: SurfacePlacementPreference::Default,
                owner: None,
                stack_rank: index as u32,
                mapped: true,
                geometry,
                constraints,
                generation: 1,
            },
        );
        assert!(!layout.observe_authority_batch(&batch).client_route_invalid);
        scene.surfaces.push(PolicySurfaceSnapshot {
            surface,
            generation: 1,
            current_output: Some(output.output),
            kind: PolicySurfaceKind::Toplevel,
            capabilities: LayoutNodeCapabilities::STANDARD_TOPLEVEL,
            constraints,
            exact_size: None,
            requested_state: PolicyPresentationState::default(),
            current_state: PolicyPresentationState::default(),
            transient_owner: None,
            geometry,
        });
        output.focus = Some(surface);
    }
    public.reducer = sophia_engine::PolicyProjectionReducer::new(scene).unwrap();
    public.reducer.connect(1).unwrap();
    (fixture, layout, outputs)
}

#[test]
fn removing_an_occupied_output_keeps_its_window_for_a_fresh_policy_cycle() {
    for removed_was_active in [false, true] {
        let (mut fixture, mut layout, [left, right]) = occupied_outputs();
        let (worker, commands, _events) =
            policy_transport_worker::worker_capture::capturing_worker();
        let public = fixture.wm.public.as_mut().unwrap();
        public.worker = Some(worker);
        public.active_output = if removed_was_active {
            right.id
        } else {
            left.id
        };
        let before = public.reducer.scene().clone();
        // The common realization path uses the same scene publisher as this
        // ordinary row helper. The old snapshot still contains right's window.
        assert_eq!(
            fixture
                .wm
                .update_output_work_areas_at(&layout, &[left], &wm_output_bounds(&[left]), left)
                .expect("output loss must not publish a window bound to a removed output"),
            LiveWmRequestAdmission::Admitted
        );
        let public = fixture.wm.public.as_ref().unwrap();
        let scene = public.reducer.scene();
        assert!(scene.generation > before.generation);
        assert_eq!(scene.active_output, left.id);
        assert_eq!(scene.outputs.len(), 1);
        assert_eq!(scene.outputs[0].focus, Some(before.surfaces[0].surface));
        assert_eq!(
            scene.surfaces.len(),
            2,
            "output loss is not surface withdrawal"
        );
        assert_eq!(scene.surfaces[0].current_output, Some(left.id));
        assert_eq!(
            scene.surfaces[1].current_output, None,
            "policy chooses the replacement placement"
        );
        assert_eq!(scene.surfaces[1].geometry, before.surfaces[1].geometry);
        assert_eq!(scene.surfaces[1].generation, before.surfaces[1].generation);
        assert_eq!(public.reducer.committed().len(), 1);

        assert!(
            fixture
                .wm
                .poll_request(&mut layout, left, true)
                .unwrap()
                .is_none()
        );
        let policy_transport_worker::PolicyTransportCommand::Cycle { request, .. } = commands
            .try_recv()
            .expect("topology loss must issue a fresh cycle")
        else {
            panic!("expected cycle");
        };
        assert_eq!(request.affected_outputs, vec![left.id]);
        let public = fixture.wm.public.as_mut().unwrap();
        assert_eq!(request.scene_generation, public.reducer.scene().generation);
        let proposal = PolicyProjectionProposal {
            indicator_steps: vec![],
            transaction: TransactionId::from_raw(70),
            connection_epoch: request.connection_epoch,
            request_id: request.request_id,
            base_generation: request.scene_generation,
            active_output: left.id,
            outputs: vec![PolicyOutputProjection {
                output: left.id,
                placements: before
                    .surfaces
                    .iter()
                    .enumerate()
                    .map(|(i, surface)| PolicySurfacePlacement {
                        surface: surface.surface,
                        surface_generation: surface.generation,
                        geometry: Rect {
                            x: (i * 120) as i32,
                            y: 0,
                            width: 100,
                            height: 100,
                        },
                        requested_size: None,
                        crop: None,
                        transform: PolicyTransform::Identity,
                        presentation: surface.current_state,
                    })
                    .collect(),
                focus: Some(before.surfaces[1].surface),
            }],
            presentation: None,
            launch_contexts: vec![],
            output_launch_contexts: vec![],
            translation_groups: vec![],
            tab_groups: vec![],
            indicators: vec![],
            output_statuses: vec![],
        };
        assert_eq!(
            public.reducer.apply_proposal(&proposal),
            PolicyProjectionOutcome::Committed
        );
        assert!(
            public
                .reducer
                .scene()
                .surfaces
                .iter()
                .all(|s| s.current_output == Some(left.id))
        );
    }
}

#[test]
fn an_unchanged_topology_keeps_both_committed_window_assignments() {
    let (fixture, layout, [left, right]) = occupied_outputs();
    let public = fixture.wm.public.as_ref().unwrap();
    let snapshot = public
        .snapshot(&layout, fixture.wm.candidate_chrome_style())
        .unwrap();
    assert_eq!(
        snapshot
            .surfaces
            .iter()
            .map(|s| s.current_output)
            .collect::<Vec<_>>(),
        vec![Some(left.id), Some(right.id)]
    );
    assert_eq!(
        snapshot.outputs.iter().map(|o| o.focus).collect::<Vec<_>>(),
        snapshot
            .surfaces
            .iter()
            .map(|s| Some(s.surface))
            .collect::<Vec<_>>()
    );
}

#[test]
fn output_return_does_not_restore_a_stale_placement_or_focus() {
    let (mut fixture, layout, [left, right]) = occupied_outputs();
    let public = fixture.wm.public.as_mut().unwrap();
    let request = public
        .reducer
        .issue_request(vec![left.id, right.id])
        .unwrap();
    let proposal = PolicyProjectionProposal {
        indicator_steps: vec![],
        transaction: TransactionId::from_raw(71),
        connection_epoch: request.connection_epoch,
        request_id: request.request_id,
        base_generation: request.scene_generation,
        active_output: right.id,
        outputs: public.reducer.committed(),
        presentation: None,
        launch_contexts: vec![],
        output_launch_contexts: vec![],
        translation_groups: vec![],
        tab_groups: vec![],
        indicators: vec![],
        output_statuses: vec![],
    };
    let staged = public.reducer.stage_proposal(&proposal).unwrap();
    fixture
        .wm
        .update_output_work_areas_at(&layout, &[left], &wm_output_bounds(&[left]), left)
        .unwrap();
    assert_eq!(
        fixture
            .wm
            .public
            .as_mut()
            .unwrap()
            .reducer
            .commit_staged(staged),
        PolicyProjectionOutcome::RejectedStale
    );
    fixture
        .wm
        .update_output_work_areas_at(
            &layout,
            &[left, right],
            &wm_output_bounds(&[left, right]),
            left,
        )
        .unwrap();
    let scene = fixture.wm.public.as_ref().unwrap().reducer.scene();
    assert_eq!(scene.active_output, left.id);
    assert_eq!(scene.outputs[1].generation, 2);
    assert_eq!(scene.outputs[1].focus, None);
    assert_eq!(scene.surfaces[1].current_output, None);
    assert_eq!(
        scene.surfaces.len(),
        2,
        "the next policy chooses the returned placement"
    );
}

fn queue_drag(
    wm: &mut LiveWmSession,
    layout: &PersistentLiveLayout,
    output: OutputId,
    end: Phase,
) -> SurfaceId {
    let public = wm.public.as_ref().unwrap();
    let surface = public
        .reducer
        .scene()
        .surfaces
        .iter()
        .find(|s| s.current_output == Some(output))
        .unwrap()
        .surface;
    let bounds = public.output_bounds[&output];
    let start = sophia_protocol::WmPointerPosition {
        x: bounds.x + 20,
        y: bounds.y + 20,
    };
    for phase in [Phase::Begin, Phase::Update, end] {
        let interaction = FloatingPointerPolicyInteraction {
            surface,
            mode: sophia_protocol::WmPointerGestureMode::Move,
            phase,
            start,
            current: start,
            geometry: Rect {
                x: bounds.x + 10,
                y: bounds.y + 10,
                width: 80,
                height: 80,
            },
        };
        assert_eq!(
            wm.enqueue_pointer_interaction(interaction, layout).unwrap(),
            LiveWmRequestAdmission::Admitted
        );
    }
    surface
}

#[test]
fn a_finished_drag_cannot_replay_geometry_from_a_removed_output() {
    let (mut fixture, mut layout, [left, right]) = occupied_outputs();
    let (worker, commands, _events) = policy_transport_worker::worker_capture::capturing_worker();
    let wm = &mut fixture.wm;
    wm.public.as_mut().unwrap().worker = Some(worker);
    let surface = queue_drag(wm, &layout, right.id, Phase::End);
    assert_eq!(wm.public.as_ref().unwrap().queue.len(), 3);
    wm.update_output_work_areas_at(&layout, &[left], &wm_output_bounds(&[left]), left)
        .unwrap();
    wm.poll_request(&mut layout, left, true).unwrap();
    let policy_transport_worker::PolicyTransportCommand::Cycle { request, .. } =
        commands.try_recv().unwrap()
    else {
        panic!("expected a policy cycle");
    };
    let public = wm.public.as_ref().unwrap();
    let scene = public.reducer.scene();
    assert_eq!(scene.surfaces[1].surface, surface);
    assert_eq!(scene.surfaces[1].current_output, None);
    assert_eq!(request.scene_generation, scene.generation);
    assert_eq!(request.affected_outputs, vec![left.id]);
    assert!(
        matches!(request.cause, PolicyRequestCause::Interaction { phase: Phase::Cancel, target, .. } if target == surface),
        "unexpected cause {:?}",
        request.cause
    );
    assert_eq!(public.queue.len(), 1);
    assert_eq!(public.queue[0].cause, PolicyRequestCause::SceneChanged);
}

#[test]
fn moving_or_replacing_an_output_only_cancels_its_own_geometry() {
    for (end, replace) in [
        (Phase::End, false),
        (Phase::Cancel, false),
        (Phase::End, true),
    ] {
        let (mut fixture, layout, outputs @ [left, right]) = occupied_outputs();
        let wm = &mut fixture.wm;
        wm.public.as_mut().unwrap().active_output = right.id;
        let a = queue_drag(wm, &layout, left.id, Phase::End);
        let b = queue_drag(wm, &layout, right.id, end);
        let mut bounds = wm_output_bounds(&outputs);
        if replace {
            let mut policy = super::output_realization_policy::moved_policy(right);
            policy.bounds = bounds;
            wm.update_output_work_areas_for_realization(&layout, &outputs, &policy)
                .unwrap();
            assert_eq!(wm.public.as_ref().unwrap().output_generations[&right.id], 2);
        } else {
            bounds[1].1.y += 20;
            wm.update_output_work_areas_at(&layout, &outputs, &bounds, left)
                .unwrap();
        }
        let public = wm.public.as_ref().unwrap();
        let phases = |surface| {
            public
                .queue
                .iter()
                .filter_map(|item| match item.cause {
                    PolicyRequestCause::Interaction { target, phase, .. } if target == surface => {
                        Some(phase)
                    }
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(phases(a), [Phase::Begin, Phase::Update, Phase::End]);
        assert_eq!(phases(b), [Phase::Cancel]);
    }
}

/// The WM-policy road onto the common update (t031): an output that only
/// moves keeps its generation and its window, so nothing but the scene
/// generation can refuse the reply policy computed for the old position.
#[test]
fn a_policy_reply_in_flight_is_refused_after_its_output_only_moves() {
    // The same reply with the bounds left alone is the positive control.
    for moves in [true, false] {
        reply_to_a_drag_in_flight(moves);
    }
}

/// An output change that is rolled back returns the areas policy already has,
/// so no policy commit follows that could repaint the desktop.
#[test]
fn unchanged_work_areas_ask_policy_for_nothing() {
    let (mut fixture, layout, outputs @ [left, _]) = occupied_outputs();
    let wm = &mut fixture.wm;
    assert_eq!(
        wm.update_output_work_areas_at(&layout, &outputs, &wm_output_bounds(&outputs), left)
            .unwrap(),
        LiveWmRequestAdmission::Duplicate
    );
    assert!(wm.public.as_ref().unwrap().queue.is_empty());
}

fn reply_to_a_drag_in_flight(moves: bool) {
    let (mut fixture, mut layout, outputs @ [left, right]) = occupied_outputs();
    let (worker, commands, events) = policy_transport_worker::worker_capture::capturing_worker();
    let wm = &mut fixture.wm;
    wm.public.as_mut().unwrap().worker = Some(worker);
    let surface = queue_drag(wm, &layout, right.id, Phase::End);
    assert!(wm.poll_request(&mut layout, left, true).unwrap().is_none());
    let policy_transport_worker::PolicyTransportCommand::Cycle { request, .. } =
        commands.try_recv().expect("the drag's Begin goes out")
    else {
        panic!("expected a policy cycle");
    };
    assert!(
        matches!(request.cause, PolicyRequestCause::Interaction { phase: Phase::Begin, target, .. } if target == surface)
    );
    let before = wm.public.as_ref().unwrap().reducer.scene().clone();
    let mut bounds = wm_output_bounds(&outputs);
    if moves {
        bounds[1].1.y += 20;
    }
    assert_eq!(
        wm.update_output_work_areas_at(&layout, &outputs, &bounds, left)
            .unwrap(),
        if moves {
            LiveWmRequestAdmission::Admitted
        } else {
            LiveWmRequestAdmission::Duplicate
        }
    );
    let public = wm.public.as_ref().unwrap();
    assert_eq!(public.output_generations[&right.id], 1);
    // The update advances the scene itself, before any reply is received.
    // The receive path would refresh it too, so only this line depends on
    // the update doing so.
    assert_eq!(
        public.reducer.scene().generation > before.generation,
        moves,
        "scene generation right after the update"
    );
    // Policy answers the Begin it was sent, from the scene it was sent.
    let placed = |s: &PolicySurfaceSnapshot| PolicySurfacePlacement {
        surface: s.surface,
        surface_generation: s.generation,
        geometry: Rect {
            x: s.geometry.x + 10,
            ..s.geometry
        },
        requested_size: None,
        crop: None,
        transform: PolicyTransform::Identity,
        presentation: s.current_state,
    };
    let reply = PolicyProjectionProposal {
        indicator_steps: vec![],
        transaction: TransactionId::from_raw(71),
        connection_epoch: request.connection_epoch,
        request_id: request.request_id,
        base_generation: request.scene_generation,
        active_output: before.active_output,
        outputs: outputs
            .iter()
            .map(|output| PolicyOutputProjection {
                output: output.id,
                placements: before
                    .surfaces
                    .iter()
                    .filter(|s| s.current_output == Some(output.id))
                    .map(placed)
                    .collect(),
                focus: None,
            })
            .collect(),
        presentation: None,
        launch_contexts: vec![],
        output_launch_contexts: vec![],
        translation_groups: vec![],
        tab_groups: vec![],
        indicators: vec![],
        output_statuses: vec![],
    };
    events
        .send(policy_transport_worker::PolicyTransportEvent::Projection(
            Box::new(reply),
        ))
        .unwrap();
    let stale = wm.stale_responses;
    let staged = wm.poll_request(&mut layout, left, true).unwrap();
    if !moves {
        // Nothing changed: the identical reply is current and stages.
        assert_eq!(
            wm.stale_responses, stale,
            "an unchanged scene refused its reply"
        );
        assert!(staged.is_some(), "the reply did not stage");
        return;
    }
    assert!(staged.is_none());
    assert_eq!(wm.stale_responses, stale + 1);
    let scene = wm.public.as_ref().unwrap().reducer.scene();
    for (now, then) in scene.surfaces.iter().zip(&before.surfaces) {
        assert_eq!(now.geometry, then.geometry, "{:?}", now.surface);
    }
    // What is left of the gesture ends it without geometry.
    let queued = wm
        .public
        .as_ref()
        .unwrap()
        .queue
        .iter()
        .filter_map(|item| match item.cause {
            PolicyRequestCause::Interaction { target, phase, .. } if target == surface => {
                Some(phase)
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(queued, [Phase::Cancel]);
}

/// What the policy rollback relies on when it discards this result (t031):
/// an update the full queue refuses changes none of the WM's output facts,
/// and the same update is admitted once there is room.
#[test]
fn a_refused_topology_update_keeps_the_old_outputs_until_a_retry_has_room() {
    let (mut fixture, layout, outputs @ [left, right]) = occupied_outputs();
    let wm = &mut fixture.wm;
    let surface = surface_on(wm, left.id);
    let filled = fill_queue(wm, &layout, left, surface);
    let facts = |wm: &LiveWmSession| {
        let public = wm.public.as_ref().unwrap();
        (
            public.outputs.clone(),
            public.live_output_ids.clone(),
            public.output_bounds.clone(),
            public.work_areas.clone(),
            public.output_generations.clone(),
            public.active_output,
            public.reducer.scene().clone(),
            public.queue.len(),
        )
    };
    let before = facts(wm);
    assert_eq!(before.7, filled);
    let mut moved = wm_output_bounds(&outputs);
    moved[1].1.y += 20;
    assert_eq!(
        wm.update_output_work_areas_at(&layout, &outputs, &moved, left)
            .unwrap(),
        LiveWmRequestAdmission::RejectedCapacity
    );
    assert!(
        facts(wm) == before,
        "a refused update changed the WM's view"
    );
    // Rollback has restored the owner's bounds. The shell claim is unchanged.
    assert_eq!(
        wm.refresh_shell_work_areas(false, &layout, &outputs, &moved, left)
            .unwrap(),
        LiveWmRequestAdmission::RejectedCapacity
    );
    wm.public.as_mut().unwrap().queue.pop_back();
    assert_eq!(
        wm.refresh_shell_work_areas(false, &layout, &outputs, &moved, left)
            .unwrap(),
        LiveWmRequestAdmission::Admitted
    );
    let public = wm.public.as_ref().unwrap();
    assert_eq!(public.output_bounds[&right.id], moved[1].1);
    assert_eq!(public.output_bounds[&left.id], before.2[&left.id]);
    assert!(public.outputs == before.0 && public.output_generations == before.4);
    assert!(public.reducer.scene().generation > before.6.generation);
    assert_eq!(public.queue.len(), filled);
    assert_eq!(
        public.queue.back().unwrap().cause,
        PolicyRequestCause::SceneChanged
    );
}

fn surface_on(wm: &LiveWmSession, output: OutputId) -> SurfaceId {
    wm.public
        .as_ref()
        .unwrap()
        .reducer
        .scene()
        .surfaces
        .iter()
        .find(|s| s.current_output == Some(output))
        .unwrap()
        .surface
}

/// Fills the request queue through the ordinary admission, with gestures on
/// one output, and returns how many were admitted.
fn fill_queue(
    wm: &mut LiveWmSession,
    layout: &PersistentLiveLayout,
    output: sophia_engine::HeadlessOutput,
    surface: SurfaceId,
) -> usize {
    let bounds = wm.public.as_ref().unwrap().output_bounds[&output.id];
    let start = sophia_protocol::WmPointerPosition {
        x: bounds.x + 20,
        y: bounds.y + 20,
    };
    let mut filled = 0;
    loop {
        let interaction = FloatingPointerPolicyInteraction {
            surface,
            mode: sophia_protocol::WmPointerGestureMode::Move,
            phase: if filled % 2 == 0 {
                Phase::Begin
            } else {
                Phase::End
            },
            start,
            current: start,
            geometry: Rect {
                x: bounds.x + 10,
                y: bounds.y + 10,
                width: 80,
                height: 80,
            },
        };
        match wm.enqueue_pointer_interaction(interaction, layout).unwrap() {
            LiveWmRequestAdmission::Admitted => filled += 1,
            LiveWmRequestAdmission::RejectedCapacity => return filled,
            other => panic!("unexpected admission {other:?} after {filled}"),
        }
        assert!(filled < 4096, "the queue never filled");
    }
}

/// The owner reduces a shell claim only when the claim changes, and the
/// claim is stored before the reduction is tried. A full queue must leave
/// the reduction owed rather than lost (t031).
#[test]
fn a_reservation_refused_by_a_full_queue_stays_owed_until_there_is_room() {
    let (mut fixture, layout, outputs @ [left, _]) = occupied_outputs();
    let wm = &mut fixture.wm;
    let surface = surface_on(wm, left.id);
    let filled = fill_queue(wm, &layout, left, surface);
    let before = wm.public.as_ref().unwrap().work_areas[&left.id];
    let claim = [sophia_engine::ShellReservationBand {
        output: left.id,
        band: sophia_protocol::OutputReservation {
            edge: sophia_protocol::OutputEdge::Top,
            depth: 24,
            span: sophia_protocol::AxisSpan {
                start: before.x,
                end: before.x + before.width,
            },
        },
    }];
    let bounds = wm_output_bounds(&outputs);
    assert!(wm.set_shell_reservation_bands(&claim));
    assert_eq!(
        wm.refresh_shell_work_areas(true, &layout, &outputs, &bounds, left)
            .unwrap(),
        LiveWmRequestAdmission::RejectedCapacity
    );
    assert_eq!(wm.public.as_ref().unwrap().work_areas[&left.id], before);
    // The owner's own test for "changed" is now false for good.
    assert!(!wm.set_shell_reservation_bands(&claim));
    assert!(
        wm.work_area_refresh_refused,
        "nothing records that the reduction is still owed"
    );
    wm.public.as_mut().unwrap().queue.pop_back();
    assert_eq!(
        wm.refresh_shell_work_areas(false, &layout, &outputs, &bounds, left)
            .unwrap(),
        LiveWmRequestAdmission::Admitted
    );
    assert!(!wm.work_area_refresh_refused);
    assert_eq!(
        wm.public.as_ref().unwrap().work_areas[&left.id],
        Rect {
            y: before.y + 24,
            height: before.height - 24,
            ..before
        }
    );
    assert_eq!(wm.public.as_ref().unwrap().queue.len(), filled);
}

/// Two connected outputs with a full request queue, and the policy that a
/// hotplug resolves once the right one is unplugged.
fn unplugged_behind_a_full_queue() -> (
    ReloadFixture,
    PersistentLiveLayout,
    sophia_engine::HeadlessOutput,
    output_realization::OutputPolicyLayout,
) {
    use super::output_realization_policy::capability;
    let (mut fixture, layout, [left, right]) = occupied_outputs();
    let public = fixture.wm.public.as_mut().unwrap();
    public.output_capabilities = vec![capability(left, "DP-1"), capability(right, "DP-2")];
    public.output_policy_keys = [("DP-1".into(), 1), ("DP-2".into(), 2)].into();
    let surface = surface_on(&fixture.wm, left.id);
    let filled = fill_queue(&mut fixture.wm, &layout, left, surface);
    assert_eq!(filled, WM_OWNER_REQUEST_CAPACITY);
    let policy = output_realization::OutputPolicyLayout {
        bounds: wm_output_bounds(&[left]),
        primary: left.id,
        keys: [("DP-1".into(), 1)].into(),
        capabilities: vec![capability(left, "DP-1")],
        timings: BTreeMap::new(),
    };
    (fixture, layout, left, policy)
}

/// Both monitors go and the second returns alone, under the number of the
/// first. Its window was never on that monitor, and a mirror that only lost a
/// member keeps its own.
#[test]
fn a_reused_output_number_does_not_inherit_the_windows_of_another_monitor() {
    use super::output_realization_policy::capability;
    for (connector, key, stays) in [("DP-2", 2, false), ("DP-1", 1, true), ("DP-1", 2, false)] {
        let (mut fixture, layout, [left, right]) = occupied_outputs();
        let public = fixture.wm.public.as_mut().unwrap();
        public.output_capabilities = vec![
            capability(left, "DP-1"),
            capability(left, "DP-3"),
            capability(right, "DP-2"),
        ];
        public.output_policy_keys =
            [("DP-1".into(), 1), ("DP-3".into(), 1), ("DP-2".into(), 2)].into();
        let first = public.reducer.scene().surfaces[0].surface;
        let policy = output_realization::OutputPolicyLayout {
            bounds: wm_output_bounds(&[left]),
            primary: left.id,
            keys: [(connector.into(), key)].into(),
            capabilities: vec![capability(left, connector)],
            timings: BTreeMap::new(),
        };
        assert_eq!(
            fixture
                .wm
                .update_output_work_areas_for_realization(&layout, &[left], &policy)
                .unwrap(),
            LiveWmRequestAdmission::Admitted
        );
        let public = fixture.wm.public.as_ref().unwrap();
        // What the next request says, not only the scene of the change itself.
        let next = public
            .snapshot(&layout, fixture.wm.candidate_chrome_style())
            .unwrap();
        for scene in [public.reducer.scene(), &next] {
            assert_eq!(scene.outputs[0].policy_key, Some(key), "{connector}");
            assert_eq!(scene.outputs[0].focus, stays.then_some(first), "{connector} {key}");
            assert_eq!(scene.surfaces[0].current_output, stays.then_some(left.id));
            assert_eq!(scene.surfaces[1].current_output, None);
            assert_eq!(scene.surfaces.len(), 2, "no window is lost");
        }
        assert_eq!(public.reducer.committed()[0].placements.len(), usize::from(stays));
    }
}

/// The call the topology phase makes after an unplug (t031). A full queue
/// refuses it without changing the WM's outputs, and the same call is admitted
/// once there is room. So the refusal is an ordinary, recoverable result.
#[test]
fn an_unplug_refused_by_a_full_queue_is_admitted_once_there_is_room() {
    let (mut fixture, layout, left, policy) = unplugged_behind_a_full_queue();
    let wm = &mut fixture.wm;
    let live = wm.public.as_ref().unwrap().live_output_ids.clone();
    assert_eq!(live.len(), 2);
    assert_eq!(
        wm.update_output_work_areas_for_realization(&layout, &[left], &policy)
            .unwrap(),
        LiveWmRequestAdmission::RejectedCapacity
    );
    assert_eq!(wm.public.as_ref().unwrap().live_output_ids, live);
    assert!(wm.work_area_refresh_refused);

    wm.public.as_mut().unwrap().queue.pop_back();
    assert_eq!(
        wm.update_output_work_areas_for_realization(&layout, &[left], &policy)
            .unwrap(),
        LiveWmRequestAdmission::Admitted
    );
    let public = wm.public.as_ref().unwrap();
    assert_eq!(public.live_output_ids, [left.id].into());
    assert_eq!(public.output_policy_keys, policy.keys);
}

/// The owner loop has no device-free driver, so its answer to that refusal is
/// checked in the source, as `native_replacement_seam.rs` does. Returning the
/// error here ends the whole session because a monitor was unplugged while the
/// WM was busy.
#[test]
fn the_topology_phase_does_not_end_the_session_when_the_queue_is_full() {
    let phase = include_str!("../../src/live_session/owner_loop/topology_phase.rs");
    let update = "wm.update_output_work_areas_for_realization(&layout, &outputs, &policy_layout)?;";
    assert_eq!(phase.matches(update).count(), 1);
    let answer = phase.split(update).nth(1).unwrap();
    let answer = &answer[..answer.find("policy_required =").unwrap()];
    assert!(
        !answer.contains("return Err("),
        "a full WM queue ends the session on an unplug:{answer}"
    );
    assert!(
        phase.contains("policy_required = admission != LiveWmRequestAdmission::Duplicate"),
        "a refused update must still hold input until the WM answers it"
    );
}

/// The owner's ordinary per-pass retry carries no resolved output policy. Used
/// for an owed unplug, it must still leave the WM with that unplug's policy.
#[test]
fn the_owed_unplug_keeps_its_output_policy_through_the_owners_retry() {
    let (mut fixture, layout, left, policy) = unplugged_behind_a_full_queue();
    let wm = &mut fixture.wm;
    assert_eq!(
        wm.update_output_work_areas_for_realization(&layout, &[left], &policy)
            .unwrap(),
        LiveWmRequestAdmission::RejectedCapacity
    );
    wm.public.as_mut().unwrap().queue.pop_back();
    assert_eq!(
        wm.refresh_shell_work_areas(false, &layout, &[left], &policy.bounds, left)
            .unwrap(),
        LiveWmRequestAdmission::Admitted
    );
    let public = wm.public.as_ref().unwrap();
    assert_eq!(public.live_output_ids, [left.id].into());
    assert_eq!(
        public.output_policy_keys, policy.keys,
        "the retry kept the policy of the unplugged output"
    );
}

/// A dock that changes its reservation while the unplug is owed. The WM still
/// has the old output bounds then, which no longer fit the owner's outputs.
#[test]
fn a_dock_change_while_an_unplug_is_owed_waits_for_the_same_retry() {
    let (mut fixture, mut layout, left, policy) = unplugged_behind_a_full_queue();
    let wm = &mut fixture.wm;
    assert_eq!(
        wm.update_output_work_areas_for_realization(&layout, &[left], &policy)
            .unwrap(),
        LiveWmRequestAdmission::RejectedCapacity
    );
    let full = policy.bounds[0].1;
    let dock = surface_on(wm, left.id);
    layout.output_reservations.observe_presentation(
        dock,
        sophia_protocol::SurfacePresentationRole::ClientPositioned,
        true,
    );
    layout
        .output_reservations
        .observe_reservations(sophia_protocol::SurfaceOutputReservations {
            surface: dock,
            reservations: vec![sophia_protocol::OutputReservation {
                edge: sophia_protocol::OutputEdge::Top,
                depth: 24,
                span: sophia_protocol::AxisSpan {
                    start: full.x,
                    end: full.x + full.width,
                },
            }],
        });
    assert_eq!(
        wm.refresh_reserved_work_areas(&layout, &[left], left)
            .map_err(|error| error.to_string()),
        Ok(LiveWmRequestAdmission::Duplicate),
        "the owed update already covers this change"
    );
    wm.public.as_mut().unwrap().queue.pop_back();
    assert_eq!(
        wm.refresh_shell_work_areas(false, &layout, &[left], &policy.bounds, left)
            .unwrap(),
        LiveWmRequestAdmission::Admitted
    );
    assert_eq!(
        wm.public.as_ref().unwrap().work_areas[&left.id],
        Rect {
            y: full.y + 24,
            height: full.height - 24,
            ..full
        }
    );
}

/// The WM keeps answering for the old outputs until the owed update is in, and
/// those answers are what makes room. Input may resume only on an answer for
/// the new ones, so each retry moves the commit the topology phase waits past.
#[test]
fn answers_for_the_old_outputs_do_not_settle_an_owed_unplug() {
    let pass = include_str!("../../src/live_session/owner_loop/physical_input_loop.rs");
    let retry = pass.split("wm.refresh_shell_work_areas(").nth(1).unwrap();
    let rebase = retry
        .find("output_topology_policy_commit_baseline = wm.topology_policy_commit_serial();")
        .expect("an answer for the old outputs would release the input quarantine");
    assert!(rebase < retry.find("include!(\"topology_phase.rs\")").unwrap());
}
