// A press on an application window while a popout is open elsewhere (t538).
// Included by application_lease_routing.rs, whose fixtures it uses.

#[test]
fn a_press_on_an_application_window_closes_the_popout_and_never_reaches_it() {
    let window = SurfaceId::new(201, 1);
    let mut layout = PersistentLiveLayout::default();
    let layer = add_surface(&mut layout, window, admission(1 << 62, 4), 0);
    let role = sophia_protocol::SurfacePresentationRole::PolicyManaged;
    layout.presentation_roles.insert(window, role);
    // The popout covers the right edge. The click lands in the middle.
    let mut popout = super::transient_dismissal::popout();
    popout.allocations[0].1.x = 80;
    popout.allocations[0].1.width = 20;
    for open in [false, true] {
        let mut scene = projection(vec![layer.clone()]);
        if open {
            scene.content.push(popout.clone());
        }
        let mut pointer = SessionPointerPlacement::default();
        pointer.center_on_primary_output(Size {
            width: 100,
            height: 100,
        });
        let click = [(1, true), (2, false)].map(|(serial, pressed)| {
            let button = sophia_engine::CHROME_PRIMARY_BUTTON;
            event(serial, InputEventKind::PointerButton { button, pressed }, 0.0)
        });
        let (sender, receiver) = sync_channel(8);
        let (releases, _releases) = sync_channel(8);
        let report = route_on_scene(
            click.to_vec(),
            &mut ApplicationRouteLeaseState::default(),
            &mut pointer,
            &mut 1,
            &sender,
            &releases,
            None,
            Some(window),
            PhysicalInputRoutingMode::Full,
            (&layout, &scene),
        );
        let delivered = receiver.try_iter().count();
        if open {
            assert_eq!(delivered, 0, "neither the press nor its release");
            assert_eq!(report.content_dismissals.len(), 1);
            let closed = &report.content_dismissals[0];
            assert_eq!(closed.allocation, popout.popouts[0].allocation);
        } else {
            assert_eq!(delivered, 2, "without a popout the window gets the click");
            assert!(report.content_dismissals.is_empty());
        }
    }
}
