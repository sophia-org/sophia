// Clicks on tabs a window partly covers (t018). Included by
// application_lease_routing.rs, whose fixtures it uses.

/// Clicks once at `x` on two tabs, 0..150 and 150..300, with a window over
/// 0..100. The first tab is partly covered, so only the second has a target.
fn click_partly_covered_tabs(
    x: f64,
) -> (
    PhysicalInputRouteReport,
    Vec<sophia_protocol::RoutedInputRequest>,
) {
    let mut layout = PersistentLiveLayout::default();
    let window = SurfaceId::new(201, 1);
    let layer = add_surface(&mut layout, window, admission(1, 4), 0);
    layout.presentation_roles.insert(
        window,
        sophia_protocol::SurfacePresentationRole::PolicyManaged,
    );
    let tab = |x| Rect {
        x,
        y: 50,
        width: 150,
        height: 24,
    };
    let mut scene = projection(vec![layer]);
    scene.tab_occlusions = vec![tab(0), tab(150)];
    scene.descriptor_targets = vec![sophia_engine::PresentedChromeTarget {
        id: sophia_engine::PresentedChromeTargetId {
            authority_session_epoch: 5,
            slot: 2,
            generation: 8,
            tab_generation: Some(7),
        },
        output: scene.output,
        geometry: tab(150),
        action: sophia_protocol::ToplevelActionCapabilityRef {
            token: 2,
            issuer_epoch: 3,
            issuer_revocation_epoch: 4,
            recipient_epoch: 5,
            target_slot: 2,
            target_generation: 8,
        },
    }];
    let outputs = [sophia_engine::HeadlessOutput {
        id: scene.output,
        size: Size {
            width: 300,
            height: 100,
        },
        scale: 1,
    }];
    let mut pointer = SessionPointerPlacement::default();
    let centre = pointer.center_on_primary_output(outputs[0].size);
    let click = [(1, true), (2, false)].map(|(serial, pressed)| {
        event(
            serial,
            InputEventKind::PointerButton {
                button: sophia_engine::CHROME_PRIMARY_BUTTON,
                pressed,
            },
            x - centre.x,
        )
    });
    let (sender, receiver) = sync_channel(8);
    let (release_sender, _release_receiver) = sync_channel(8);
    let (mut repeat, keymap) = super::test_key_repeat_parts();
    let report = route_input_events_with_launcher(
        click.to_vec(),
        &InputFocusState::new(),
        &[],
        &scene.layers,
        &layout.presentation_roles,
        &layout.client_routes,
        &sender,
        &mut FrontendKeyMapper::new(),
        &mut repeat,
        &keymap,
        &mut SessionClientKeyState::default(),
        &mut EmergencyChordState::awaiting_arm(),
        &mut VirtualTerminalChordState::default(),
        &mut PhysicalKeyboardCoverage::default(),
        None,
        &mut pointer,
        true,
        false,
        false,
        PhysicalInputRoutingMode::Full,
        &mut 1,
        10,
        None,
        None,
        None,
        Some(window),
        None,
        None,
        None,
        Some(&mut sophia_engine::PresentedChromeCaptureState::default()),
        None,
        Some(&release_sender),
        Some(scene.output),
        scene.epoch,
        Some(std::slice::from_ref(&scene)),
        Some(&outputs),
        None,
        None,
        None,
        &mut sophia_engine::RoutedInputCoalescer::new(),
        true,
        &mut None,
        std::time::Duration::ZERO,
        None,
    )
    .unwrap();
    let delivered = receiver
        .try_iter()
        .map(|routed: AuthorityRoutedInput| routed.request)
        .collect();
    (report, delivered)
}

/// The exposed part of a partly covered tab takes the click, activates
/// nothing and lets no application see it (t018). The window and the open tab
/// beside it are the controls: the same click reaches each of them.
#[test]
fn a_click_on_the_exposed_part_of_a_covered_tab_goes_nowhere() {
    let (report, delivered) = click_partly_covered_tabs(120.0);
    assert_eq!(report.chrome_events_consumed, 2);
    assert_eq!(report.chrome_captures_started, 0);
    assert!(report.descriptor_activations.is_empty());
    assert_eq!(report.pointer_buttons_routed, 0);
    assert!(report.pointer_focus_targets.is_empty());
    assert!(report.policy_inputs.is_empty());
    assert!(delivered.is_empty());

    let (report, delivered) = click_partly_covered_tabs(50.0);
    assert_eq!(report.chrome_events_consumed, 0);
    assert!(report.descriptor_activations.is_empty());
    assert_eq!(delivered.len(), 2);
    assert!(
        delivered
            .iter()
            .all(|request| request.target_surface == SurfaceId::new(201, 1))
    );

    let (report, delivered) = click_partly_covered_tabs(200.0);
    assert_eq!(report.chrome_captures_started, 1);
    assert_eq!(report.descriptor_activations.len(), 1);
    assert_eq!(report.descriptor_activations[0].0.target_slot, 2);
    assert!(delivered.is_empty());
}
