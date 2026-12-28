// Which lease the automatic grab holds, and which one Session hears of, when
// several buttons share a grab or a press follows at once (t516).

use AuthorityExplicitPointerGrabRequestKind as GrabRequest;
use AuthorityExplicitPointerGrabResponse as GrabResponse;
use sophia_protocol::{ApplicationRouteLeaseId, ApplicationRouteLeaseIdentity};

const LEFT: u32 = 0x110;
const RIGHT: u32 = 0x111;

fn press_lease(sequence: u64) -> ApplicationRouteLeaseIdentity {
    ApplicationRouteLeaseIdentity {
        id: ApplicationRouteLeaseId::from_raw(7 + sequence),
        seat: SeatId::from_raw(1),
        frontend_sequence: sequence,
        control_epoch: 1,
    }
}

/// Sends a button event under `lease`, without waiting for its delivery: the
/// client may be waiting for the answer to a request of its own.
fn send_button(
    f: &mut Fixture,
    surface: SurfaceId,
    button: u32,
    pressed: bool,
    lease: Option<ApplicationRouteLeaseIdentity>,
) {
    f.lease = lease;
    let kind = InputEventKind::PointerButton { button, pressed };
    f.send(surface, kind, (143.0, 259.0), (43.0, 59.0));
}

fn hears(
    f: &Fixture,
    lease: ApplicationRouteLeaseIdentity,
    kind: AuthorityRouteLeaseUpdateKind,
) -> AuthorityRouteLeaseUpdate {
    let update = f
        .lease_updates
        .recv_timeout(Duration::from_secs(2))
        .unwrap_or_else(|_| panic!("Session heard no {kind:?} of {lease:?}"));
    assert_eq!((update.identity, update.kind), (lease, kind));
    update
}

/// Session names a lease only with the button that began it. The grab ends with
/// the last button, whichever that is, and Session must hear of it.
#[test]
fn a_click_lease_ends_when_another_button_is_released_last() {
    let mut f = Fixture::new(true);
    let mut client = f.connect(XByteOrder::LittleEndian);
    let top = client.window(X_SETUP_DEFAULT_ROOT, (100, 200, 320, 240));
    let surface = f.surface(&mut client, top);
    let click = press_lease(1);
    for (button, pressed, lease) in [
        (LEFT, true, Some(click)),
        (RIGHT, true, None),
        (LEFT, false, Some(click)),
        (RIGHT, false, None),
    ] {
        send_button(&mut f, surface, button, pressed, lease);
    }
    hears(&f, click, AuthorityRouteLeaseUpdateKind::Confirmed);
    hears(&f, click, AuthorityRouteLeaseUpdateKind::Released);
}

/// The right button keeps the grab of the first click, which then takes over
/// the lease of the second press and ends that one.
#[test]
fn a_held_grab_takes_over_the_lease_of_the_next_press() {
    let mut f = Fixture::new(true);
    let mut client = f.connect(XByteOrder::LittleEndian);
    let top = client.window(X_SETUP_DEFAULT_ROOT, (100, 200, 320, 240));
    let surface = f.surface(&mut client, top);
    let [first, second] = [1, 2].map(press_lease);
    for (button, pressed, lease) in [
        (LEFT, true, Some(first)),
        (RIGHT, true, None),
        (LEFT, false, Some(first)),
        (LEFT, true, Some(second)),
        (LEFT, false, Some(second)),
        (RIGHT, false, None),
    ] {
        send_button(&mut f, surface, button, pressed, lease);
    }
    hears(&f, first, AuthorityRouteLeaseUpdateKind::Confirmed);
    hears(&f, second, AuthorityRouteLeaseUpdateKind::Confirmed);
    hears(&f, second, AuthorityRouteLeaseUpdateKind::Released);
    f.route_barrier(surface);
    assert!(f.lease_updates.try_recv().is_err(), "each notice once");
}

/// Session ends the second press's lease before that press was read here, so
/// the grab still holds the first one's. Its buttons are released all the same.
#[test]
fn the_end_of_a_run_releases_the_buttons_of_an_earlier_press() {
    let mut f = Fixture::new(true);
    let mut client = f.connect(XByteOrder::LittleEndian);
    let (window, surface, mut release) = dragging(&mut f, &mut client, Holder::Core);
    release.identity = press_lease(2);
    end_lease(&mut f, release);
    written(&mut f, surface);
    let released: Vec<_> = heard(&mut client)
        .iter()
        .filter(|event| event.0 == LEASE_RELEASE)
        .map(|event| (event.1, event.2))
        .collect();
    assert_eq!(released, [(1, window), (3, window)]);
}

/// What happens while Session prepares the grab that a client asked for.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Meanwhile {
    ClickEnds,
    NextPress,
    WindowGone,
    EpochChanges,
    OtherClientPresses,
}

/// Session gives up the client's click, and any later press of it, when it
/// prepares the client's grab. So the grab is installed whichever of them the
/// frontend holds by then, and refused only for what Session cannot know: the
/// window is gone, the epoch changed, or another client holds the pointer.
#[test]
fn a_prepared_grab_is_installed_over_the_clients_own_presses_only() {
    for (meanwhile, status) in [
        (Meanwhile::ClickEnds, 0),
        (Meanwhile::NextPress, 0),
        (Meanwhile::WindowGone, 3),
        (Meanwhile::EpochChanges, 1),
        (Meanwhile::OtherClientPresses, 1),
    ] {
        let (grabs, engine) =
            x_authority_explicit_pointer_grab_bridge(NonZeroUsize::new(8).unwrap());
        let mut f = Fixture::with_grabs(true, Some(grabs));
        let mut client = f.connect(XByteOrder::LittleEndian);
        let _elsewhere = f.connect(XByteOrder::LittleEndian);
        let mut other = f.connect(XByteOrder::LittleEndian);
        let top = client.window(X_SETUP_DEFAULT_ROOT, (100, 200, 320, 240));
        let surface = f.surface(&mut client, top);
        let other_top = other.window(X_SETUP_DEFAULT_ROOT, (500, 200, 320, 240));
        let other_surface = f.surface(&mut other, other_top);
        let [first, second, explicit] = [1, 2, 3].map(press_lease);
        send_button(&mut f, surface, LEFT, true, Some(first));
        hears(&f, first, AuthorityRouteLeaseUpdateKind::Confirmed);

        let structure = change_window_event_mask_request(client.order, top, 1 << 17);
        client.stream.write_all(&structure).unwrap();
        client.start_grab(top, false);
        let prepare = grab_control(&engine);
        assert!(matches!(
            prepare.kind,
            GrabRequest::Prepare { replaces: Some(replaced), .. } if replaced == first
        ));
        if meanwhile != Meanwhile::WindowGone && meanwhile != Meanwhile::EpochChanges {
            send_button(&mut f, surface, LEFT, false, Some(first));
            hears(&f, first, AuthorityRouteLeaseUpdateKind::Released);
        }
        match meanwhile {
            Meanwhile::ClickEnds => {}
            Meanwhile::NextPress => {
                send_button(&mut f, surface, LEFT, true, Some(second));
                hears(&f, second, AuthorityRouteLeaseUpdateKind::Confirmed);
            }
            Meanwhile::WindowGone => {
                // The owner's DestroyNotify says that the window is gone.
                other.window_request(4, top);
                while read_x_record(&mut client.stream)[0] & 0x7f != 17 {}
            }
            Meanwhile::EpochChanges => {
                assert!(f.input.advance_control_epoch(2));
                f.route_barrier(other_surface);
            }
            Meanwhile::OtherClientPresses => {
                send_button(&mut f, other_surface, LEFT, true, Some(second));
                hears(&f, second, AuthorityRouteLeaseUpdateKind::Confirmed);
            }
        }
        engine
            .respond(prepare.id, GrabResponse::Prepared(explicit))
            .unwrap();
        let mut next = grab_control(&engine);
        if next.kind == (GrabRequest::Activate { identity: explicit }) {
            engine.respond(next.id, GrabResponse::Activated).unwrap();
            if status != 0 {
                next = grab_control(&engine);
            }
        }
        if status != 0 {
            let abort = GrabRequest::Abort { identity: explicit };
            assert_eq!(next.kind, abort, "{meanwhile:?}");
            engine.respond(next.id, GrabResponse::Aborted).unwrap();
        }
        assert_eq!(&client.reply()[..2], &[1, status], "{meanwhile:?}");
        client.barrier();
    }
}

/// Session prepares the grab after the frontend has stopped waiting. The client
/// is refused, and after Session's release the frontend holds no lease either.
#[test]
fn a_grab_prepared_too_late_leaves_no_lease() {
    let (grabs, engine) = x_authority_explicit_pointer_grab_bridge(NonZeroUsize::new(8).unwrap());
    let mut f = Fixture::with_grabs(true, Some(grabs));
    let mut client = f.connect(XByteOrder::LittleEndian);
    let top = client.window(X_SETUP_DEFAULT_ROOT, (100, 200, 320, 240));
    let surface = f.surface(&mut client, top);
    let [click, late] = [1, 2].map(press_lease);
    send_button(&mut f, surface, LEFT, true, Some(click));
    hears(&f, click, AuthorityRouteLeaseUpdateKind::Confirmed);

    client.start_grab(top, false);
    let prepare = grab_control(&engine);
    assert_eq!(&client.reply()[..2], &[1, 1]);
    assert_eq!(
        engine
            .respond(prepare.id, GrabResponse::Prepared(late))
            .unwrap(),
        XAuthorityExplicitPointerGrabResponseDisposition::Cancelled
    );
    client.barrier();
    assert!(engine.try_recv().is_err(), "nothing to abort");
    end_lease(
        &mut f,
        sophia_protocol::AuthorityRouteLeaseRelease {
            identity: late,
            run_start: late.frontend_sequence,
            admission: prepare.admission,
        },
    );

    client.start_grab(top, false);
    let next = grab_control(&engine);
    assert!(matches!(
        next.kind,
        GrabRequest::Prepare { replaces: None, .. }
    ));
}
