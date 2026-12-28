use super::output_loss_policy::{Topology, occupied_outputs};
use super::output_realization_policy::capability;
use super::*;
use sophia_protocol::{
    OutputId, PolicyOutputProjection, PolicyPresentationState, PolicyProjectionOutcome,
    PolicyProjectionProposal, PolicySurfacePlacement, PolicyTransform, SurfaceId,
};

/// Two monitors with a window each. DP-1 is active.
fn two_monitors() -> Topology {
    let (mut fixture, layout, numbers) = occupied_outputs();
    let public = fixture.wm.public.as_mut().unwrap();
    public.output_capabilities = vec![
        capability(numbers[0], "DP-1"),
        capability(numbers[1], "DP-2"),
    ];
    public.output_policy_keys = [("DP-1".into(), 1), ("DP-2".into(), 2)].into();
    (fixture, layout, numbers)
}

/// The monitors in the order of their output numbers. Returns the active one.
fn change(
    (fixture, layout, numbers): &mut Topology,
    connectors: &[&'static str],
) -> &'static str {
    let wm = &mut fixture.wm;
    let outputs = &numbers[..connectors.len()];
    let capabilities = connectors
        .iter()
        .zip(outputs)
        .map(|(connector, output)| capability(*output, connector))
        .collect::<Vec<_>>();
    let policy = output_realization::OutputPolicyLayout {
        bounds: wm_output_bounds(outputs),
        primary: outputs[0].id,
        keys: [("DP-1", 1), ("DP-2", 2), ("DP-3", 3)]
            .into_iter()
            .filter(|(connector, _)| connectors.contains(connector))
            .map(|(connector, key)| (connector.into(), key))
            .collect(),
        capabilities: capabilities.clone(),
        timings: BTreeMap::new(),
    };
    wm.update_output_work_areas_for_realization(layout, outputs, &policy)
        .unwrap();
    let public = wm.public.as_mut().unwrap();
    // What the owner takes over with the publication.
    public.output_capabilities = capabilities;
    public.output_policy_capabilities = None;
    public.output_policy_keys = policy.keys.clone();
    public.queue.clear();
    assert_eq!(
        public.reducer.scene().active_output,
        public.active_output
    );
    let number = outputs
        .iter()
        .position(|output| output.id == public.active_output)
        .unwrap();
    connectors[number]
}

/// The window manager answers with these windows on each output.
fn answer(
    (fixture, _, _): &mut Topology,
    active: OutputId,
    windows: &[(OutputId, &[SurfaceId])],
) -> PolicyProjectionOutcome {
    let public = fixture.wm.public.as_mut().unwrap();
    let request = public
        .reducer
        .issue_request(windows.iter().map(|(output, _)| *output).collect())
        .unwrap();
    let outputs = windows
        .iter()
        .map(|(output, surfaces)| PolicyOutputProjection {
            output: *output,
            placements: surfaces
                .iter()
                .enumerate()
                .map(|(index, surface)| PolicySurfacePlacement {
                    surface: *surface,
                    surface_generation: 1,
                    geometry: Rect {
                        x: public.output_bounds[output].x + index as i32 * 120,
                        y: public.output_bounds[output].y,
                        width: 100,
                        height: 100,
                    },
                    requested_size: None,
                    crop: None,
                    transform: PolicyTransform::Identity,
                    presentation: PolicyPresentationState::default(),
                })
                .collect(),
            focus: surfaces.first().copied(),
        })
        .collect();
    public.reducer.apply_proposal(&PolicyProjectionProposal {
        indicator_steps: vec![],
        transaction: TransactionId::from_raw(request.request_id + 100),
        connection_epoch: request.connection_epoch,
        request_id: request.request_id,
        base_generation: request.scene_generation,
        active_output: active,
        outputs,
        presentation: None,
        launch_contexts: vec![],
        output_launch_contexts: vec![],
        translation_groups: vec![],
        tab_groups: vec![],
        indicators: vec![],
        output_statuses: vec![],
    })
}

#[test]
fn the_active_monitor_stays_active_when_another_returns() {
    let mut topology = two_monitors();
    assert_eq!(change(&mut topology, &["DP-2"]), "DP-2");
    assert_eq!(change(&mut topology, &["DP-1", "DP-2"]), "DP-2");
}

#[test]
fn a_monitor_that_only_gets_another_number_stays_active() {
    let mut topology = two_monitors();
    assert_eq!(change(&mut topology, &["DP-2", "DP-1"]), "DP-1");
}

#[test]
fn a_monitor_that_remains_becomes_active_and_no_earlier_one_takes_over() {
    let mut topology = two_monitors();
    assert_eq!(change(&mut topology, &["DP-2"]), "DP-2");
    assert_eq!(change(&mut topology, &["DP-3"]), "DP-3");
    assert_eq!(change(&mut topology, &["DP-3", "DP-1"]), "DP-3");
    assert_eq!(change(&mut topology, &["DP-2", "DP-3"]), "DP-3");
}

#[test]
fn the_window_manager_chooses_whether_a_returned_monitor_is_restored() {
    for restores in [true, false] {
        let mut topology = two_monitors();
        let public = topology.0.wm.public.as_ref().unwrap();
        let [first, second] = [0, 1].map(|index| public.reducer.scene().surfaces[index].surface);
        let [left, right] = topology.2.map(|output| output.id);
        change(&mut topology, &["DP-2"]);
        assert_eq!(
            answer(&mut topology, left, &[(left, &[second, first])]),
            PolicyProjectionOutcome::Committed
        );
        // DP-1 has its number again, and DP-2 is the second one.
        change(&mut topology, &["DP-1", "DP-2"]);
        let (active, windows): (_, [(_, &[SurfaceId]); 2]) = if restores {
            (left, [(left, &[first]), (right, &[second])])
        } else {
            (right, [(left, &[]), (right, &[second, first])])
        };
        assert_eq!(
            answer(&mut topology, active, &windows),
            PolicyProjectionOutcome::Committed
        );
        let scene = topology.0.wm.public.as_ref().unwrap().reducer.scene();
        assert_eq!(scene.active_output, active);
        for (output, surfaces) in windows {
            for surface in surfaces {
                let placed = scene.surfaces.iter().find(|s| s.surface == *surface);
                assert_eq!(placed.unwrap().current_output, Some(output));
            }
        }
    }
}
