use sophia_protocol::{DeviceId, DeviceOrigin, InputEventKind, InputEventPacket, SeatId};
use sophia_session::agent_chord::{AgentChord, Pressed};

const SUPER: u32 = 125;
const F12: u32 = 88;
const PAUSE: u32 = 119;
const KEYBOARD: u64 = 100;
const SECOND: u64 = 101;
const VIRTUAL: u64 = 102;
const UNKNOWN: u64 = 104;

fn event(device: u64, kind: InputEventKind) -> InputEventPacket {
    InputEventPacket {
        serial: 1,
        seat: SeatId::from_raw(1),
        device: DeviceId::from_raw(device),
        time_msec: 0,
        kind,
        global_position: None,
        target_surface: None,
        local_position: None,
    }
}

fn key(device: u64, keycode: u32, pressed: bool) -> InputEventPacket {
    event(device, InputEventKind::Key { keycode, pressed })
}

fn added(device: u64, origin: DeviceOrigin) -> InputEventPacket {
    event(
        device,
        InputEventKind::DeviceAdded {
            keyboard: true,
            pointer: false,
            touch: false,
            origin,
        },
    )
}

struct Seat {
    chord: AgentChord,
    on: bool,
    locked: bool,
}

impl Seat {
    /// Super+F12, as `DesktopShortcutModifiers` counts.
    fn new() -> Self {
        let mut seat = Self {
            chord: AgentChord::new(1 << 3, F12),
            on: false,
            locked: false,
        };
        seat.see([
            added(KEYBOARD, DeviceOrigin::Hardware),
            added(SECOND, DeviceOrigin::Hardware),
            added(VIRTUAL, DeviceOrigin::Virtual),
            added(UNKNOWN, DeviceOrigin::Unknown),
        ]);
        seat
    }

    /// What was pressed, and how many events went on.
    fn see<const N: usize>(&mut self, events: [InputEventPacket; N]) -> (Vec<Pressed>, usize) {
        let mut events = events.to_vec();
        let mut seen = Vec::new();
        let on = &mut self.on;
        self.chord.take(&mut events, *on, self.locked, |what| {
            seen.push(what);
            *on = what == Pressed::Chord && !*on;
            *on
        });
        (seen, events.len())
    }
}

#[test]
fn the_chord_on_a_real_keyboard_switches_once_for_each_press() {
    let mut seat = Seat::new();
    // The key, its repeat and its release are taken. The modifier goes on.
    let down = [
        key(KEYBOARD, SUPER, true),
        key(KEYBOARD, F12, true),
        key(KEYBOARD, F12, true),
    ];
    assert_eq!(seat.see(down), (vec![Pressed::Chord], 1));
    assert!(seat.on);
    let up = [key(KEYBOARD, SUPER, false), key(KEYBOARD, F12, false)];
    assert_eq!(seat.see(up), (vec![], 1));
    // The modifier may be on another real keyboard, and both in one batch.
    let again = [
        key(SECOND, SUPER, true),
        key(KEYBOARD, F12, true),
        key(KEYBOARD, F12, false),
        key(KEYBOARD, F12, true),
    ];
    assert_eq!(seat.see(again), (vec![Pressed::Chord; 2], 1));
    assert!(seat.on);
}

#[test]
fn nothing_else_switches_it() {
    let mut seat = Seat::new();
    for events in [
        // F12 alone, and with another or one more modifier, as Ctrl+Alt+F12.
        vec![key(KEYBOARD, F12, true), key(KEYBOARD, F12, false)],
        vec![
            key(KEYBOARD, 29, true),
            key(KEYBOARD, 56, true),
            key(KEYBOARD, F12, true),
            key(KEYBOARD, F12, false),
            key(KEYBOARD, 29, false),
            key(KEYBOARD, 56, false),
        ],
        vec![
            key(KEYBOARD, SUPER, true),
            key(KEYBOARD, 42, true),
            key(KEYBOARD, F12, true),
            key(KEYBOARD, F12, false),
            key(KEYBOARD, 42, false),
            key(KEYBOARD, SUPER, false),
        ],
        // One that the host cannot describe has all of it.
        vec![
            key(UNKNOWN, SUPER, true),
            key(UNKNOWN, F12, true),
            key(UNKNOWN, F12, false),
            key(UNKNOWN, SUPER, false),
        ],
        // A virtual device has the key or only the modifier.
        vec![
            key(KEYBOARD, SUPER, true),
            key(VIRTUAL, F12, true),
            key(VIRTUAL, F12, false),
            key(KEYBOARD, SUPER, false),
        ],
        vec![
            key(VIRTUAL, SUPER, true),
            key(KEYBOARD, F12, true),
            key(KEYBOARD, F12, false),
            key(VIRTUAL, SUPER, false),
        ],
        // A device that nobody announced.
        vec![
            key(7, SUPER, true),
            key(7, F12, true),
            key(7, F12, false),
            key(7, SUPER, false),
        ],
        // Pause has its usual meaning while access is off.
        vec![key(KEYBOARD, PAUSE, true), key(KEYBOARD, PAUSE, false)],
    ] {
        let mut left = events.clone();
        seat.chord.take(&mut left, false, false, |what| {
            panic!("{what:?}: {events:?}")
        });
        assert_eq!(left, events);
    }
}

#[test]
fn a_lock_and_a_removed_keyboard_leave_nothing_behind() {
    let mut seat = Seat::new();
    seat.locked = true;
    let press = [key(KEYBOARD, SUPER, true), key(KEYBOARD, F12, true)];
    assert_eq!(seat.see(press.clone()), (vec![], 2));
    seat.locked = false;
    // The modifier was held on a keyboard that has gone.
    seat.see([event(KEYBOARD, InputEventKind::DeviceRemoved)]);
    assert_eq!(seat.see([key(SECOND, F12, true)]), (vec![], 1));
    assert_eq!(seat.see(press), (vec![], 2));
    seat.see([added(103, DeviceOrigin::Hardware)]);
    let returned = [key(103, SUPER, true), key(103, F12, true)];
    assert_eq!(seat.see(returned), (vec![Pressed::Chord], 1));
}

#[test]
fn pause_ends_access_from_any_device_and_is_not_passed_on() {
    let mut seat = Seat::new();
    seat.on = true;
    let pause = [key(VIRTUAL, PAUSE, true), key(VIRTUAL, PAUSE, false)];
    assert_eq!(seat.see(pause.clone()), (vec![Pressed::Pause], 0));
    assert!(!seat.on);
    assert_eq!(seat.see(pause), (vec![], 2));
}

/// Switching to another terminal closes the input while Ctrl and Alt are down.
/// Neither their release nor the removal of the keyboard is ever seen.
#[test]
fn reopened_input_starts_without_the_old_devices() {
    let mut seat = Seat::new();
    seat.see([key(KEYBOARD, 29, true), key(KEYBOARD, 56, true)]);
    seat.chord.forget_devices();
    const REOPENED: u64 = 105;
    seat.see([added(REOPENED, DeviceOrigin::Hardware)]);
    seat.see([key(KEYBOARD, SUPER, true), key(KEYBOARD, F12, true)]);
    assert!(!seat.on, "the old keyboard is no longer known");
    seat.see([key(REOPENED, SUPER, true), key(REOPENED, F12, true)]);
    assert!(seat.on);
}
