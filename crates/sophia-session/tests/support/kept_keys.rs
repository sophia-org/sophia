#![cfg(test)]
use super::*;
use sophia_protocol::{Point, RoutedInputRequest, SeatId};

const HERE: SurfaceId = SurfaceId::new(1, 1);

fn route(
    surface: SurfaceId,
    kind: InputEventKind,
    mode: AuthorityRoutedInputMode,
) -> AuthorityRoutedInput {
    AuthorityRoutedInput {
        request: RoutedInputRequest {
            serial: 1,
            seat: SeatId::from_raw(1),
            device: DeviceId::from_raw(2),
            time_msec: 1,
            target_surface: surface,
            global_position: Point::default(),
            local_position: Point::default(),
            kind,
        },
        route_lease: None,
        delivery: None,
        mode,
        origin: AuthorityRoutedInputOrigin::Physical,
        seat_layout: None,
    }
}

fn kept(
    keys: &KeptKeys,
    surface: SurfaceId,
    pressed: bool,
    mode: AuthorityRoutedInputMode,
) -> bool {
    let mut route = route(
        surface,
        InputEventKind::Key {
            keycode: 30,
            pressed,
        },
        mode,
    );
    keys.mark(&mut route);
    route.origin == AuthorityRoutedInputOrigin::PhysicalKept
}

#[test]
fn a_key_is_until_its_release_what_it_was_at_its_press() {
    use AuthorityRoutedInputMode::{Deliver, Repeat};
    let keys = KeptKeys::default();
    assert!(!kept(&keys, HERE, true, Deliver));
    keys.keep(true);
    assert!(!kept(&keys, HERE, true, Repeat) && !kept(&keys, HERE, false, Deliver));

    assert!(kept(&keys, HERE, true, Deliver));
    keys.keep(false);
    assert!(kept(&keys, HERE, true, Repeat) && kept(&keys, HERE, false, Deliver));
    assert!(!kept(&keys, HERE, false, Deliver), "only one release");
    assert!(!kept(&keys, HERE, true, Deliver));
}

#[test]
fn only_keys_of_a_seat_device_are_kept() {
    let keys = KeptKeys::default();
    keys.keep(true);
    let mut motion = route(
        HERE,
        InputEventKind::PointerMotion,
        AuthorityRoutedInputMode::Deliver,
    );
    keys.mark(&mut motion);
    assert_eq!(motion.origin, AuthorityRoutedInputOrigin::Physical);
    let press = InputEventKind::Key {
        keycode: 30,
        pressed: true,
    };
    let mut synthetic = route(HERE, press, AuthorityRoutedInputMode::Deliver);
    synthetic.origin = AuthorityRoutedInputOrigin::Synthetic;
    keys.mark(&mut synthetic);
    assert_eq!(synthetic.origin, AuthorityRoutedInputOrigin::Synthetic);
}

#[test]
fn a_window_that_goes_and_a_new_epoch_empty_the_record() {
    use AuthorityRoutedInputMode::Deliver;
    let keys = KeptKeys::default();
    let other = SurfaceId::new(2, 1);
    keys.keep(true);
    assert!(kept(&keys, HERE, true, Deliver) && kept(&keys, other, true, Deliver));
    keys.forget(HERE);
    assert_eq!(keys.pressed.borrow().len(), 1);
    keys.clear();
    assert!(!kept(&keys, other, false, Deliver));
    for keycode in 0..SESSION_CLIENT_PRESSED_KEY_CAPACITY as u32 + 1 {
        let press = InputEventKind::Key {
            keycode,
            pressed: true,
        };
        keys.mark(&mut route(HERE, press, Deliver));
    }
    assert_eq!(
        keys.pressed.borrow().len(),
        SESSION_CLIENT_PRESSED_KEY_CAPACITY
    );
}
