// What an X client reads when the device that pressed a button goes away
// with the button down (t390).
//
// Session now sends the press's client the release it is owed, inside the
// press's lease, at the pointer's last position, as it already does for a
// departed keyboard's keys (sophia-session live_session/input/
// device_lifecycle.rs, release_held_pointer_button). This file plays the
// authority's side of that sequence on the Xdnd fixture, which routes
// physical input and holds a real route lease.

/// The client reads the ButtonRelease, and the next motion it receives no
/// longer reports button 1 down. Before t390 Session routed nothing for the
/// departed device and the lease ended silently on another pointer's event:
/// no release, and Button1Mask on every later motion.
#[test]
fn a_press_released_for_its_departed_device_reaches_its_client_and_clears_the_button() {
    const BUTTON1_MASK: u16 = 1 << 8;
    let mut s = Scene::new(Duration::from_secs(30));
    let (w, sw) = (s.w, s.sw);
    s.src.select(w, POINTER_SELECTION);

    let lease = s.f.press_with_lease(sw, (10, 10));
    // The mouse leaves: Session's release, in the lease, where the pointer is.
    assert_eq!(
        s.f.route_physical(sw, RELEASE, (10, 10), (10, 10), Some(lease.identity)),
        AuthorityInputDeliveryOutcome::Flushed
    );
    assert_eq!(s.src.pointer_events(2), vec![(4, 10, 10), (5, 10, 10)]);

    // Another pointer moves inside the same window.
    assert_eq!(
        s.f.route_physical(sw, InputEventKind::PointerMotion, (20, 10), (20, 10), None),
        AuthorityInputDeliveryOutcome::Flushed
    );
    let motion = s.src.event(6);
    let state = read_u16(s.src.order, &motion[28..30]);
    assert_eq!(state & BUTTON1_MASK, 0, "button 1 still reported down (state {state:#06x})");
}

/// Why Session must drop the physical release that follows its own: the
/// authority does not pair releases with presses. Once the lease has ended, a
/// second release is delivered to whatever window it is routed to, the
/// press's own client or another.
#[test]
fn a_second_release_after_the_lease_ended_is_delivered_wherever_it_is_routed() {
    let mut s = Scene::new(Duration::from_secs(30));
    let (w, sw, t1, s1) = (s.w, s.sw, s.t1, s.s1);
    s.src.select(w, POINTER_SELECTION);
    s.dst.select(t1, POINTER_SELECTION);

    let lease = s.f.press_with_lease(sw, (10, 10));
    s.f.route_physical(sw, RELEASE, (10, 10), (10, 10), Some(lease.identity));
    assert_eq!(s.src.pointer_events(2), vec![(4, 10, 10), (5, 10, 10)]);

    s.f.route_physical(sw, RELEASE, (10, 10), (10, 10), None);
    assert_eq!(s.src.pointer_events(1), vec![(5, 10, 10)]);
    s.f.route_physical(s1, RELEASE, (10, 10), (10, 10), None);
    assert_eq!(s.dst.pointer_events(1), vec![(5, 10, 10)]);
}

/// A drag that ended for its client where its lease did is over: the button
/// goes up over another namespace's window, which never heard the press (t488).
#[test]
fn the_release_after_a_drag_that_ended_with_its_lease_is_nobodys() {
    let mut s = Scene::new(Duration::from_secs(30));
    let (w, sw, t1, s1) = (s.w, s.sw, s.t1, s.s1);
    s.src.select(w, POINTER_SELECTION);
    s.dst.select(t1, POINTER_SELECTION);
    let lease = s.f.press_with_lease(sw, (10, 10));
    s.f.release_lease(&lease);
    assert_eq!(s.src.pointer_events(2), vec![(4, 10, 10), (5, -1, 10)]);

    s.f.route_physical(s1, RELEASE, (310, 10), (10, 10), None);
    assert_eq!(s.dst.pointer_events(0), vec![]);
    // The next click there is whole.
    for kind in [PRESS, RELEASE] {
        s.f.route_physical(s1, kind, (310, 10), (10, 10), None);
    }
    assert_eq!(s.dst.pointer_events(2), vec![(4, 310, 10), (5, 310, 10)]);
    assert_eq!(s.src.pointer_events(0), vec![]);
}
