use super::output_loss_policy::occupied_outputs;
use super::*;

/// The active monitor goes, another stands in for it, and the first returns.
/// Each step names the connectors in the order of their output numbers, whether
/// a press reached the desktop before it, the one
/// that is active after it, and whether one is still remembered.
#[test]
fn the_active_monitor_is_active_again_when_it_returns() {
    use super::output_realization_policy::capability;
    type Step = (&'static [&'static str], bool, &'static str, bool);
    let cases: [&[Step]; 5] = [
        // Back, and nothing is remembered after that.
        &[
            (&["DP-2"], false, "DP-2", true),
            (&["DP-1", "DP-2"], false, "DP-1", false),
        ],
        // The person went on at the other one.
        &[
            (&["DP-2"], false, "DP-2", true),
            (&["DP-1", "DP-2"], true, "DP-2", false),
        ],
        // It stays away while the one in its place goes as well.
        &[
            (&["DP-2"], false, "DP-2", true),
            (&["DP-3"], false, "DP-3", true),
            (&["DP-3", "DP-1"], false, "DP-1", false),
        ],
        // It never returns; another monitor under its number means nothing.
        &[
            (&["DP-2"], false, "DP-2", true),
            (&["DP-3", "DP-2"], false, "DP-2", true),
        ],
        // It is only given another number.
        &[(&["DP-2", "DP-1"], false, "DP-1", false)],
    ];
    for (case, steps) in cases.into_iter().enumerate() {
        let (mut fixture, layout, numbers) = occupied_outputs();
        let wm = &mut fixture.wm;
        let public = wm.public.as_mut().unwrap();
        public.output_capabilities = vec![
            capability(numbers[0], "DP-1"),
            capability(numbers[1], "DP-2"),
        ];
        public.output_policy_keys = [("DP-1".into(), 1), ("DP-2".into(), 2)].into();
        for (step, (connectors, pressed, active, away)) in steps.iter().enumerate() {
            if *pressed {
                wm.desktop_used();
            }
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
            wm.update_output_work_areas_for_realization(&layout, outputs, &policy)
                .unwrap();
            let public = wm.public.as_mut().unwrap();
            // What the owner takes over with the publication.
            public.output_capabilities = capabilities;
            public.output_policy_capabilities = None;
            public.output_policy_keys = policy.keys.clone();
            public.queue.clear();
            let number = connectors.iter().position(|name| name == active).unwrap();
            assert_eq!(public.active_output, outputs[number].id, "case {case} step {step}");
            assert_eq!(public.reducer.scene().active_output, public.active_output);
            assert_eq!(public.active_connectors_away.is_some(), *away, "case {case} step {step}");
        }
    }
}
