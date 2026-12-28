// Session ends a lease while a button is down (t488): the pointer went to the
// bar, the empty desktop, a native window or another namespace.

const LEASE_PRESS: u16 = 4;
const LEASE_RELEASE: u16 = 5;
const LEASE_LEAVE: u16 = 8;

/// How the client came to hold the pointer.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Holder {
    /// By a press that it selected through core.
    Core,
    /// By XGrabPointer during the press.
    Grab,
    /// By XIGrabDevice during the press, as GTK and Qt drag.
    XiGrab,
    /// By XGrabButton, which the press activated.
    Passive,
    /// By a press that it selected through XI2.
    Xi,
}

/// One button or crossing event: its type, button or detail, window, and point
/// in the root and in the window.
#[derive(Debug, PartialEq)]
struct Heard(u16, u32, u32, [i32; 4]);

/// The events of this kind that the client heard until now.
fn heard(client: &mut Client) -> Vec<Heard> {
    let mut request = vec![43, 0];
    push_u16(&mut request, client.order, 1);
    client.stream.write_all(&request).unwrap();
    let order = client.order;
    let mut heard = Vec::new();
    loop {
        let mut record = read_x_record(&mut client.stream).to_vec();
        match record[0] {
            1 => return heard,
            4..=6 | 8 => heard.push(Heard(
                record[0].into(),
                if record[0] == 8 { 0 } else { record[1].into() },
                read_u32(order, &record[12..16]),
                [20, 22, 24, 26].map(|i| i32::from(read_u16(order, &record[i..i + 2]) as i16)),
            )),
            35 => {
                let more = read_u32(order, &record[4..8]) as usize * 4;
                record.resize(32 + more, 0);
                client.stream.read_exact(&mut record[32..]).unwrap();
                heard.push(Heard(
                    read_u16(order, &record[8..10]),
                    read_u32(order, &record[16..20]),
                    read_u32(order, &record[24..28]),
                    [32, 36, 40, 44].map(|i| read_u32(order, &record[i..i + 4]) as i32 >> 16),
                ));
            }
            _ => {}
        }
    }
}

/// Returns when all that was sent before has been written to the client.
fn written(f: &mut Fixture, surface: SurfaceId) {
    for pressed in [true, false] {
        f.route(
            surface,
            InputEventKind::Key {
                keycode: 38,
                pressed,
            },
        );
    }
}

/// A window of 320x240 at (100, 200) that heard two presses under a lease. The
/// pointer is then ten pixels from its right edge.
fn dragging(
    f: &mut Fixture,
    client: &mut Client,
    holder: Holder,
) -> (u32, SurfaceId, sophia_protocol::AuthorityRouteLeaseRelease) {
    use sophia_protocol::{ApplicationRouteLeaseId, ApplicationRouteLeaseIdentity};
    let window = client.window(X_SETUP_DEFAULT_ROOT, (100, 200, 320, 240));
    let surface = f.surface(client, window);
    // Keys and LeaveWindow, and the buttons through core or XI2.
    let buttons = if holder == Holder::Xi { 0 } else { 4 | 8 };
    client
        .stream
        .write_all(&change_window_event_mask_request(
            client.order,
            window,
            3 | buttons | (1 << 5),
        ))
        .unwrap();
    if holder == Holder::Xi {
        let mut select = vec![X_INPUT_MAJOR_OPCODE, 46];
        push_u16(&mut select, client.order, 5);
        push_u32(&mut select, client.order, window);
        for half in [1, 0, 2, 1] {
            push_u16(&mut select, client.order, half);
        }
        push_u32(&mut select, client.order, (1 << 4) | (1 << 5));
        client.stream.write_all(&select).unwrap();
    }
    if holder == Holder::Passive {
        let mut grab = vec![28, 0];
        push_u16(&mut grab, client.order, 6);
        push_u32(&mut grab, client.order, window);
        push_u16(&mut grab, client.order, 4 | 8 | (1 << 6));
        grab.extend_from_slice(&[1, 1]);
        push_u32(&mut grab, client.order, 0);
        push_u32(&mut grab, client.order, 0);
        grab.extend_from_slice(&[0, 0]);
        push_u16(&mut grab, client.order, 0x8000);
        client.stream.write_all(&grab).unwrap();
    }
    client.barrier();
    let identity = ApplicationRouteLeaseIdentity {
        id: ApplicationRouteLeaseId::from_raw(8),
        seat: SeatId::from_raw(1),
        frontend_sequence: 1,
        control_epoch: 1,
    };
    f.lease = Some(identity);
    for button in [0x110, 0x111] {
        f.route(
            surface,
            InputEventKind::PointerButton {
                button,
                pressed: true,
            },
        );
    }
    let confirmed = f
        .lease_updates
        .recv_timeout(Duration::from_secs(2))
        .unwrap();
    assert_eq!(confirmed.kind, AuthorityRouteLeaseUpdateKind::Confirmed);
    let pressed: Vec<_> = heard(client)
        .iter()
        .map(|event| (event.0, event.1))
        .collect();
    assert_eq!(pressed, [(LEASE_PRESS, 1), (LEASE_PRESS, 3)], "{holder:?}");
    if holder == Holder::Grab {
        client.grab(window, false);
    }
    if holder == Holder::XiGrab {
        let mut grab = vec![X_INPUT_MAJOR_OPCODE, X_INPUT_GRAB_DEVICE_MINOR_OPCODE];
        push_u16(&mut grab, client.order, 7);
        for word in [window, 0, 0] {
            push_u32(&mut grab, client.order, word);
        }
        push_u16(&mut grab, client.order, 2);
        grab.extend_from_slice(&[1, 1, 0, 0]);
        push_u16(&mut grab, client.order, 1);
        push_u32(&mut grab, client.order, (1 << 4) | (1 << 5) | (1 << 6));
        client.stream.write_all(&grab).unwrap();
        assert_eq!(client.reply()[8], 0, "granted");
    }
    f.route_at(
        surface,
        InputEventKind::PointerMotion,
        (410.0, 260.0),
        (310.0, 60.0),
    );
    heard(client);
    let release = sophia_protocol::AuthorityRouteLeaseRelease {
        identity,
        run_start: identity.frontend_sequence,
        admission: confirmed.admission,
    };
    (window, surface, release)
}

fn end_lease(f: &mut Fixture, release: sophia_protocol::AuthorityRouteLeaseRelease) {
    f.lease_releases.send(release).unwrap();
    let ended = f
        .lease_updates
        .recv_timeout(Duration::from_secs(2))
        .unwrap();
    assert_eq!(ended.kind, AuthorityRouteLeaseUpdateKind::Released);
    assert_eq!(ended.identity, release.identity);
    f.lease = None;
}

#[test]
fn a_client_hears_the_release_of_each_button_just_outside_when_its_lease_ends() {
    for holder in [Holder::Core, Holder::Xi] {
        let mut f = Fixture::new(true);
        let mut client = f.connect(XByteOrder::LittleEndian);
        let mut other = f.connect(XByteOrder::LittleEndian);
        let (window, surface, release) = dragging(&mut f, &mut client, holder);
        let other_window = other.window(X_SETUP_DEFAULT_ROOT, (500, 200, 320, 240));
        other
            .stream
            .write_all(&change_window_event_mask_request(
                other.order,
                other_window,
                4 | 8 | (1 << 5),
            ))
            .unwrap();
        other.barrier();

        end_lease(&mut f, release);
        written(&mut f, surface);
        // The leave comes first: a client that arms a button by crossings
        // would take a release before it for a click.
        let at = [420, 260, 320, 60];
        assert_eq!(
            heard(&mut client),
            [
                Heard(LEASE_LEAVE, 0, window, at),
                Heard(LEASE_RELEASE, 1, window, at),
                Heard(LEASE_RELEASE, 3, window, at),
            ],
            "{holder:?}"
        );
        assert_eq!(client.query(X_SETUP_DEFAULT_ROOT).2, 0, "no button is down");

        // What Session says next, the same end again and the real release are
        // nothing new.
        assert!(f.input.pointer_left(SeatId::from_raw(1)));
        end_lease(&mut f, release);
        let late = InputEventKind::PointerButton {
            button: 0x110,
            pressed: false,
        };
        f.route_at(surface, late, (410.0, 260.0), (310.0, 60.0));
        written(&mut f, surface);
        assert_eq!(heard(&mut client), [], "{holder:?}");
        assert_eq!(heard(&mut other), [], "{holder:?}");

        // The next click is whole.
        for pressed in [true, false] {
            f.route(
                surface,
                InputEventKind::PointerButton {
                    button: 0x110,
                    pressed,
                },
            );
        }
        let click: Vec<_> = heard(&mut client)
            .iter()
            .map(|event| (event.0, event.1))
            .collect();
        assert_eq!(click, [(LEASE_PRESS, 1), (LEASE_RELEASE, 1)], "{holder:?}");
    }
}

/// The end of a lease that another one replaced takes no button from its grab.
#[test]
fn the_end_of_an_older_lease_releases_no_button() {
    let mut f = Fixture::new(true);
    let mut client = f.connect(XByteOrder::LittleEndian);
    let (_, surface, release) = dragging(&mut f, &mut client, Holder::Core);
    let mut older = release;
    older.identity.id = sophia_protocol::ApplicationRouteLeaseId::from_raw(7);
    end_lease(&mut f, older);
    written(&mut f, surface);
    assert_eq!(heard(&mut client), []);
}

fn button(pressed: bool) -> InputEventKind {
    InputEventKind::PointerButton {
        button: 0x110,
        pressed,
    }
}

fn buttons_down(client: &mut Client) -> u16 {
    client.query(X_SETUP_DEFAULT_ROOT).2 & 0x1f00
}

/// The client gave up its grab, so it is owed no release, but no button may
/// stay down in what it hears and asks for later.
#[test]
fn no_button_stays_down_when_the_client_ungrabbed_during_the_drag() {
    let mut f = Fixture::new(true);
    let mut client = f.connect(XByteOrder::LittleEndian);
    let (_, surface, release) = dragging(&mut f, &mut client, Holder::Core);
    let mut ungrab = vec![27, 0];
    push_u16(&mut ungrab, client.order, 2);
    push_u32(&mut ungrab, client.order, 0);
    client.stream.write_all(&ungrab).unwrap();
    client.barrier();
    end_lease(&mut f, release);
    written(&mut f, surface);
    assert_eq!(heard(&mut client), []);
    assert_eq!(buttons_down(&mut client), 0);
    f.route(surface, InputEventKind::PointerMotion);
    assert_eq!(buttons_down(&mut client), 0, "nor with the next motion");

    for pressed in [true, false] {
        f.route(surface, button(pressed));
    }
    assert_eq!(buttons_down(&mut client), 0);
    let mut other = f.connect(XByteOrder::LittleEndian);
    let window = other.window(X_SETUP_DEFAULT_ROOT, (10, 10, 20, 20));
    other.grab(window, false);
}

#[test]
fn no_button_stays_down_when_the_window_was_destroyed_during_the_drag() {
    let mut f = Fixture::new(true);
    let mut client = f.connect(XByteOrder::LittleEndian);
    let second = client.window(X_SETUP_DEFAULT_ROOT, (500, 200, 320, 240));
    let other = f.surface(&mut client, second);
    let (window, _, release) = dragging(&mut f, &mut client, Holder::Core);
    client.window_request(4, window);
    client.barrier();
    end_lease(&mut f, release);
    assert_eq!(buttons_down(&mut client), 0);
    f.route(other, InputEventKind::PointerMotion);
    assert_eq!(buttons_down(&mut client), 0, "nor with the next motion");
}

/// The same after the pointer has gone on into another namespace, or the bar:
/// then the place that it was in is no longer known.
#[test]
fn no_button_stays_down_when_the_pointer_had_left_an_ungrabbed_client() {
    let mut f = Fixture::new(true);
    let mut client = f.connect(XByteOrder::LittleEndian);
    let (_, _, release) = dragging(&mut f, &mut client, Holder::Core);
    let mut ungrab = vec![27, 0];
    push_u16(&mut ungrab, client.order, 2);
    push_u32(&mut ungrab, client.order, 0);
    client.stream.write_all(&ungrab).unwrap();
    client.barrier();
    assert!(f.input.pointer_left(SeatId::from_raw(1)));
    end_lease(&mut f, release);
    assert_eq!(buttons_down(&mut client), 0);
}

/// The holder of an explicit grab may be the source of a drag. It would drop
/// on the last window that accepted, so it hears nothing of the end of the
/// lease, and the release that comes later is one (t490).
#[test]
fn an_explicit_grab_hears_nothing_of_the_end_of_its_lease() {
    for holder in [Holder::Grab, Holder::XiGrab, Holder::Passive] {
        let mut f = Fixture::new(true);
        let mut client = f.connect(XByteOrder::LittleEndian);
        let second = client.window(X_SETUP_DEFAULT_ROOT, (500, 200, 320, 240));
        let site = f.surface(&mut client, second);
        let (window, surface, release) = dragging(&mut f, &mut client, holder);
        f.route_at(
            site,
            InputEventKind::PointerMotion,
            (510.0, 260.0),
            (10.0, 60.0),
        );
        written(&mut f, surface);
        heard(&mut client);
        let before = client.query(X_SETUP_DEFAULT_ROOT);
        assert_ne!(before.2 & 0x1f00, 0, "{holder:?}");
        end_lease(&mut f, release);
        written(&mut f, surface);
        assert_eq!(heard(&mut client), [], "{holder:?}");
        assert_eq!(client.query(X_SETUP_DEFAULT_ROOT), before, "{holder:?}");
        // The grab is gone, as ever.
        let mut other = f.connect(XByteOrder::LittleEndian);
        let other_window = other.window(X_SETUP_DEFAULT_ROOT, (10, 10, 20, 20));
        other.grab(other_window, false);
        let mut ungrab = vec![27, 0];
        push_u16(&mut ungrab, other.order, 2);
        push_u32(&mut ungrab, other.order, 0);
        other.stream.write_all(&ungrab).unwrap();
        other.barrier();

        f.route_at(surface, button(false), (410.0, 260.0), (310.0, 60.0));
        written(&mut f, surface);
        let released: Vec<_> = heard(&mut client)
            .iter()
            .filter(|event| event.0 == LEASE_RELEASE)
            .map(|event| (event.1, event.2))
            .collect();
        assert_eq!(released, [(1, window)], "{holder:?}");
    }
}
