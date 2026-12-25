// Physical pointer routing with a window hanging over the next output (t400).
// Included by application_lease_routing.rs, whose fixtures it uses.

const OVERHANGING: SurfaceId = SurfaceId::new(201, 1);
const NEIGHBOUR: SurfaceId = SurfaceId::new(202, 1);

/// What one batch delivered, and how many lease releases it asked for.
type TwoOutputBatch = (
    PhysicalInputRouteReport,
    Vec<sophia_protocol::RoutedInputRequest>,
    usize,
);

/// Routes `events` on two 100-wide outputs side by side. The first presents a
/// 120-wide window at x 20..140, so 40 of it lie over the second. The second
/// presents the neighbour, filling it, or nothing. The overhanging window is
/// stacked above the neighbour, so only the choice of list can favour the
/// neighbour. An event's x is a desktop position: the pointer has no offset.
fn route_on_two_outputs(
    events: Vec<InputEventPacket>,
    neighbour: bool,
    state: &mut ApplicationRouteLeaseState,
    pointer: &mut SessionPointerPlacement,
) -> TwoOutputBatch {
    let size = Size {
        width: 100,
        height: 100,
    };
    let outputs = [1, 2].map(|id| sophia_engine::HeadlessOutput {
        id: OutputId::from_raw(id),
        size,
        scale: 1,
    });
    pointer.set_output_bounds(
        wm_output_bounds(&outputs)
            .into_iter()
            .map(|(_, bounds)| bounds)
            .collect(),
    );
    let mut layout = PersistentLiveLayout::default();
    let mut wide = add_surface(&mut layout, OVERHANGING, admission(1, 4), 20);
    wide.geometry.width = 120;
    wide.source_size.width = 120;
    wide.stack_rank = 300;
    // The same namespace, so a drag is not refused for leaving its scope.
    let beside = add_surface(&mut layout, NEIGHBOUR, admission(2, 4), 100);
    for surface in [OVERHANGING, NEIGHBOUR] {
        layout.presentation_roles.insert(
            surface,
            sophia_protocol::SurfacePresentationRole::PolicyManaged,
        );
    }
    let first = projection(vec![wide]);
    let mut second = projection(neighbour.then_some(beside).into_iter().collect());
    second.output = outputs[1].id;
    second.epoch = 9;
    let projections = [first, second];
    let (sender, receiver) = sync_channel(32);
    let (release_sender, release_receiver) = sync_channel(8);
    let (mut repeat, keymap) = super::test_key_repeat_parts();
    let report = route_input_events_with_launcher(
        events,
        &InputFocusState::new(),
        &[],
        // As the owner loop passes them: the first output's own.
        &projections[0].layers,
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
        pointer,
        true,
        false,
        false,
        PhysicalInputRoutingMode::Full,
        &mut 1,
        10,
        None,
        None,
        None,
        None,
        None,
        Some(state),
        None,
        None,
        None,
        Some(&release_sender),
        Some(projections[0].output),
        projections[0].epoch,
        Some(&projections),
        Some(&outputs),
        None,
        None,
        Some(&mut PendingLeaseInput::default()),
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
    (report, delivered, release_receiver.try_iter().count())
}

/// Motion to `x`, then a press there.
fn click_at(x: f64) -> Vec<InputEventPacket> {
    let press = InputEventKind::PointerButton {
        button: 272,
        pressed: true,
    };
    vec![
        event(1, InputEventKind::PointerMotion, x),
        event(2, press, x),
    ]
}

/// The window takes the pointer up to its own output's last column. One column
/// further its rectangle still covers the point, but that output does not show
/// it: the click goes to the window presented there, or to nobody.
#[test]
fn an_overhanging_window_takes_the_pointer_only_on_its_own_output() {
    for (x, neighbour, output, revision, target) in [
        (99.0, false, 1, 5, Some((OVERHANGING, 79.0))),
        (99.0, true, 1, 5, Some((OVERHANGING, 79.0))),
        (100.0, false, 2, 9, None),
        (100.0, true, 2, 9, Some((NEIGHBOUR, 0.0))),
    ] {
        let output = OutputId::from_raw(output);
        let mut state = ApplicationRouteLeaseState::default();
        let mut pointer = SessionPointerPlacement::default();
        let (report, delivered, _) =
            route_on_two_outputs(click_at(x), neighbour, &mut state, &mut pointer);
        let case = format!("x={x} neighbour={neighbour}");
        assert_eq!(
            delivered
                .iter()
                .map(|request| (request.target_surface, request.local_position))
                .collect::<Vec<_>>(),
            target.map_or_else(Vec::new, |(surface, x)| vec![
                (surface, Point { x, y: 10.0 });
                2
            ]),
            "{case}"
        );
        assert_eq!(
            report.pointer_buttons_suppressed_no_target,
            usize::from(target.is_none()),
            "{case}"
        );
        assert_eq!(
            report.policy_inputs,
            vec![PhysicalPolicyInput::Hover(PresentedPointerFocus {
                output,
                target: target.map(|(surface, _)| surface),
            })],
            "{case}"
        );
        // A press binds its lease to the output it was made on.
        assert_eq!(
            state
                .lease(SeatId::from_raw(1))
                .map(|lease| (lease.target_surface, lease.binding())),
            target.map(|(surface, _)| (
                surface,
                ApplicationRouteLeaseBinding::Bound { output, revision }
            )),
            "{case}"
        );
    }
}

/// A press is pinned to its output. Dragging along the window is delivered up
/// to the edge; past it the lease is released, though the window's rectangle
/// runs on, and neither window receives the rest of the drag.
#[test]
fn a_drag_along_an_overhanging_window_ends_at_its_outputs_edge() {
    for neighbour in [false, true] {
        let mut state = ApplicationRouteLeaseState::default();
        let mut pointer = SessionPointerPlacement::default();
        let mut events = click_at(50.0);
        events.push(event(3, InputEventKind::PointerMotion, 99.0));
        let (report, delivered, releases) =
            route_on_two_outputs(events, neighbour, &mut state, &mut pointer);
        assert_eq!(
            delivered
                .iter()
                .map(|request| (request.target_surface, request.local_position.x))
                .collect::<Vec<_>>(),
            [30.0, 30.0, 79.0].map(|x| (OVERHANGING, x))
        );
        assert_eq!((report.pointer_lease_rejections, releases), (0, 0));

        let release = InputEventKind::PointerButton {
            button: 272,
            pressed: false,
        };
        let (report, delivered, releases) = route_on_two_outputs(
            vec![
                event(4, InputEventKind::PointerMotion, 100.0),
                event(5, release, 100.0),
            ],
            neighbour,
            &mut state,
            &mut pointer,
        );
        assert!(delivered.is_empty(), "neighbour={neighbour}: {delivered:?}");
        assert_eq!((report.pointer_lease_rejections, releases), (1, 1));
        assert_eq!(
            state.routing_readiness(SeatId::from_raw(1)),
            Some(ApplicationRouteLeaseReadiness::Releasing)
        );
    }
}
