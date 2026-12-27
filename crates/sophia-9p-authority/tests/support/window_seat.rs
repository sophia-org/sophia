//! The order between windows, from routed events to what applications read.
use super::*;
use WindowCommand::{CancelPointer, Focus, Input, Layout, Unfocus};
use sophia_protocol::{
    AuthorityRoutedInputMode as Mode, DeviceId, InputEventKind as Kind, Point, RoutedInputRequest,
    SeatId, SurfaceId,
};

const A: u8 = 1;
const B: u8 = 2;
const C: u8 = 3;
const NONE: WindowModifiers = WindowModifiers::NONE;
const START: WindowCommand = Focus {
    modifiers: NONE,
    group: 0,
};

fn event(kind: Kind, x: f64) -> RoutedInputRequest {
    RoutedInputRequest {
        serial: 1,
        seat: SeatId::from_raw(1),
        device: DeviceId::from_raw(1),
        time_msec: 0,
        target_surface: SurfaceId::new(1, 1),
        global_position: Point { x: 900.0, y: 900.0 },
        local_position: Point { x, y: 2.0 },
        kind,
    }
}

fn typed(code: u32, pressed: bool, repeat: bool) -> WindowCommand {
    Input(WindowInput::Key {
        code,
        pressed,
        repeat,
        modifiers: NONE,
    })
}

const fn click(pressed: bool, x: i32) -> WindowCommand {
    Input(WindowInput::Button {
        code: 272,
        pressed,
        modifiers: NONE,
        x,
        y: 2,
    })
}

const fn enter(x: i32) -> WindowCommand {
    Input(WindowInput::Enter { x, y: 2 })
}

const LEAVE: WindowCommand = Input(WindowInput::Leave);

impl WindowSeat<u8> {
    fn stroke(&mut self, window: u8, keycode: u32, pressed: bool, mode: Mode) {
        self.route(window, &event(Kind::Key { keycode, pressed }, 0.0), mode);
    }

    fn down(&mut self, window: u8, code: u32) {
        self.stroke(window, code, true, Mode::Deliver);
    }

    fn up(&mut self, window: u8, code: u32) {
        self.stroke(window, code, false, Mode::Deliver);
    }

    fn motion(&mut self, window: u8, x: f64) {
        self.route(window, &event(Kind::PointerMotion, x), Mode::Deliver);
    }

    fn button(&mut self, window: u8, pressed: bool, x: f64) {
        let kind = Kind::PointerButton {
            button: 272,
            pressed,
        };
        self.route(window, &event(kind, x), Mode::Deliver);
    }
}

#[test]
fn keys_typed_during_a_focus_change_wait_for_the_old_window() {
    let mut seat = WindowSeat::default();
    seat.focus(Some(A));
    seat.down(A, 30);
    assert_eq!(seat.take(), [(A, START), (A, typed(30, true, false))]);

    seat.focus(Some(B));
    assert_eq!(seat.take(), [(A, Unfocus)]);
    // The release belongs to a press that B never had.
    seat.up(B, 30);
    seat.down(B, 31);
    seat.up(B, 31);
    seat.settled(C);
    assert_eq!(seat.take(), [], "A has not finished");
    seat.settled(A);
    let due = [START, typed(31, true, false), typed(31, false, false)];
    assert_eq!(seat.take(), due.map(|command| (B, command)));
}

#[test]
fn a_window_that_was_passed_over_hears_nothing() {
    let mut seat = WindowSeat::default();
    seat.focus(Some(A));
    seat.take();
    seat.focus(Some(B));
    seat.down(B, 30);
    seat.focus(Some(C));
    seat.down(C, 31);
    assert_eq!(seat.take(), [(A, Unfocus)]);
    seat.settled(A);
    assert_eq!(seat.take(), [(C, START), (C, typed(31, true, false))]);

    // Back to the window that is still finishing: a new lease, after it.
    seat.focus(None);
    seat.focus(Some(C));
    assert_eq!(seat.take(), [(C, Unfocus)]);
    seat.settled(C);
    assert_eq!(seat.take(), [(C, START)]);
}

/// A has the focus and gives it up for B, where the pointer already is.
fn moving_to_b() -> WindowSeat<u8> {
    let mut seat = WindowSeat::default();
    seat.focus(Some(A));
    seat.focus(Some(B));
    seat.motion(B, 1.0);
    let due = [(A, START), (A, Unfocus), (B, enter(1))];
    assert_eq!(seat.take(), due, "hovering waits for nobody");
    seat
}

#[test]
fn a_press_never_overtakes_the_focus_of_its_window() {
    let mut seat = moving_to_b();
    seat.button(B, true, 1.0);
    seat.motion(B, 2.0);
    seat.motion(B, 3.0);
    seat.button(B, false, 3.0);
    seat.down(B, 30);
    // On to the next window: its Enter still follows the Leave.
    seat.motion(C, 4.0);
    assert_eq!(seat.take(), []);
    seat.settled(A);
    let moved = Input(WindowInput::Motion { x: 3, y: 2 });
    let due = [
        (B, START),
        (B, click(true, 1)),
        (B, moved),
        (B, click(false, 3)),
        (B, typed(30, true, false)),
        (B, LEAVE),
        (C, enter(4)),
    ];
    assert_eq!(seat.take(), due);
    seat.button(C, true, 4.0);
    assert_eq!(seat.take(), [(C, click(true, 4))], "and nothing waits now");
}

#[test]
fn a_press_that_waited_in_vain_takes_its_release_with_it() {
    // The focus goes on before B had it.
    let mut seat = moving_to_b();
    seat.button(B, true, 1.0);
    seat.focus(Some(C));
    assert_eq!(seat.take(), [(B, CancelPointer)]);
    seat.settled(A);
    seat.button(B, false, 1.0);
    assert_eq!(seat.take(), [(C, START), (B, enter(1))]);

    // More waits than there is room for.
    let mut seat = moving_to_b();
    for _ in 0..MAX_WAITING_INPUT / 2 {
        seat.button(B, true, 1.0);
        seat.button(B, false, 1.0);
    }
    assert_eq!(seat.take(), [(B, CancelPointer)]);
    seat.settled(A);
    assert_eq!(seat.take(), [(B, START)]);

    // Focus, press, release and Leave fit beside the keys. The next Enter does not.
    let mut seat = moving_to_b();
    for code in 0..MAX_WAITING_INPUT as u32 - 4 {
        seat.down(B, 30 + code);
    }
    seat.button(B, true, 1.0);
    seat.button(B, false, 1.0);
    seat.button(C, true, 4.0);
    seat.settled(A);
    seat.button(C, false, 4.0);
    let due = [(B, CancelPointer), (B, START), (C, enter(4))];
    assert_eq!(seat.take(), due);

    // B ends, and A is told nothing of it.
    let mut seat = moving_to_b();
    seat.button(B, true, 1.0);
    seat.gone(B);
    seat.settled(A);
    seat.motion(C, 4.0);
    assert_eq!(seat.take(), [(C, enter(4))]);
}

#[test]
fn what_waits_for_the_old_window_is_bounded_and_never_half_a_key() {
    let mut seat = WindowSeat::default();
    seat.focus(Some(A));
    seat.focus(Some(B));
    seat.take();
    for code in 1..=15 {
        seat.down(B, code);
    }
    seat.keyboard(WindowModifiers::new(1), 0);
    seat.down(B, 16);
    seat.up(B, 15);
    seat.settled(A);
    let anew = Focus {
        modifiers: WindowModifiers::new(1),
        group: 0,
    };
    assert_eq!(seat.take(), [(B, anew)]);
}

#[test]
fn only_a_key_that_went_down_here_repeats_and_comes_up() {
    let mut seat = WindowSeat::default();
    seat.down(A, 30);
    seat.focus(Some(A));
    seat.stroke(A, 30, true, Mode::Repeat);
    seat.up(A, 30);
    assert_eq!(seat.take(), [(A, START)]);
    seat.down(A, 30);
    seat.down(A, 30);
    seat.stroke(A, 30, true, Mode::Repeat);
    seat.stroke(A, 31, true, Mode::StateOnly);
    seat.stroke(B, 31, true, Mode::Deliver);
    seat.up(A, 30);
    let due = [
        typed(30, true, false),
        typed(30, true, true),
        typed(30, false, false),
    ];
    assert_eq!(seat.take(), due.map(|command| (A, command)));
}

#[test]
fn a_layout_reaches_the_focused_window_once_and_the_next_by_its_focus() {
    let mut seat = WindowSeat::default();
    seat.keyboard(NONE, 1);
    assert_eq!(seat.take(), []);
    seat.focus(Some(A));
    seat.keyboard(NONE, 2);
    seat.keyboard(NONE, 2);
    let focus = Focus {
        modifiers: NONE,
        group: 1,
    };
    assert_eq!(seat.take(), [(A, focus), (A, Layout { group: 2 })]);
}

#[test]
fn the_pointer_leaves_one_window_before_it_enters_the_next() {
    let mut seat = WindowSeat::default();
    seat.motion(A, 1.9);
    seat.motion(A, -0.5);
    seat.motion(B, 7.0);
    let moved = Input(WindowInput::Motion { x: -1, y: 2 });
    let due = [(A, enter(1)), (A, moved), (A, LEAVE), (B, enter(7))];
    assert_eq!(seat.take(), due);

    // A drag that ends in another window was cancelled in the first.
    seat.button(B, true, 7.0);
    seat.motion(A, 3.0);
    seat.button(A, false, 3.0);
    let due = [(B, click(true, 7)), (B, CancelPointer), (A, enter(3))];
    assert_eq!(seat.take(), due);
    seat.leave();
    seat.leave();
    assert_eq!(seat.take(), [(A, LEAVE)]);
    seat.motion(A, f64::NAN);
    assert_eq!(seat.take(), []);
}

#[test]
fn a_stalled_window_gets_nothing_until_it_is_ready_and_holds_up_no_other() {
    let mut seat = WindowSeat::default();
    seat.focus(Some(A));
    seat.motion(A, 1.0);
    seat.take();
    seat.stalled(A);
    seat.down(A, 30);
    seat.motion(A, 2.0);
    seat.keyboard(NONE, 1);
    assert_eq!(seat.take(), []);
    // The pointer comes from another window, which hears that it left.
    seat.motion(B, 1.0);
    seat.motion(A, 2.0);
    assert_eq!(seat.take(), [(B, enter(1)), (B, LEAVE)]);
    seat.ready(A);
    seat.motion(A, 3.0);
    let focus = Focus {
        modifiers: NONE,
        group: 1,
    };
    assert_eq!(seat.take(), [(A, focus), (A, enter(3))]);

    // Given the focus while it is stalled, it hears of it when it is ready.
    let mut seat = WindowSeat::default();
    seat.stalled(A);
    seat.focus(Some(A));
    assert_eq!(seat.take(), []);
    seat.ready(A);
    assert_eq!(seat.take(), [(A, START)]);

    // One that stalls or ends while it finishes makes way as well.
    for end in [WindowSeat::stalled, WindowSeat::gone] {
        let mut seat = WindowSeat::default();
        seat.focus(Some(A));
        seat.focus(Some(B));
        seat.take();
        end(&mut seat, A);
        assert_eq!(seat.take(), [(B, START)]);
    }
    seat.gone(A);
    seat.down(A, 30);
    assert_eq!(seat.take(), []);
}

#[test]
fn the_next_window_has_the_focus_only_after_the_last_acknowledgement() {
    let (mut export, mut peer) = producer();
    let names = [1, 2].map(|request| peer.window(&mut export, request));
    for (fid, name) in (2..).zip(names) {
        peer.events(&mut export, fid, name).unwrap();
    }
    assert!(export.publish_keymap(peer.id, Arc::from(&b"map"[..])));
    let mut seat = WindowSeat::<WindowName>::default();
    let apply = |seat: &mut WindowSeat<WindowName>, export: &mut WindowExport| {
        for (name, command) in seat.take() {
            export.command(ConnectionId(1), name, command).unwrap();
        }
    };
    assert_eq!(peer.id, ConnectionId(1));
    seat.focus(Some(names[0]));
    apply(&mut seat, &mut export);
    let WindowEvent::Focus { serial, .. } = peer.event(&mut export, 2) else {
        panic!("the first window has the focus");
    };
    peer.ack(&mut export, 2, serial).unwrap();
    seat.focus(Some(names[1]));
    apply(&mut seat, &mut export);
    for _ in 0..2 {
        assert!(!export.unfocused(peer.id, names[0]));
        let serial = match peer.event(&mut export, 2) {
            WindowEvent::Cancel { serial, .. } | WindowEvent::Unfocus { serial, .. } => serial,
            other => panic!("{other:?}"),
        };
        assert!(!export.unfocused(peer.id, names[0]), "read is not enough");
        peer.ack(&mut export, 2, serial).unwrap();
    }
    assert!(export.unfocused(peer.id, names[0]));
    assert!(peer.waits(&mut export, 3));
    seat.settled(names[0]);
    apply(&mut seat, &mut export);
    assert!(matches!(
        peer.event(&mut export, 3),
        WindowEvent::Focus { .. }
    ));
}

/// An application may stop before any of the records that end its focus.
#[test]
fn a_window_that_never_finishes_loses_its_turn_at_the_deadline() {
    // How many of Cancel and Unfocus it reads, and how many it acknowledges.
    for (reads, acks) in [(0, 0), (1, 0), (1, 1), (2, 1)] {
        let (mut export, mut peer) = producer();
        let [a, b] = [1, 2].map(|request| peer.window(&mut export, request));
        peer.events(&mut export, 2, a).unwrap();
        peer.events(&mut export, 3, b).unwrap();
        assert!(export.publish_keymap(peer.id, Arc::from(&b"map"[..])));
        let mut seat = WindowSeat::<WindowName>::default();
        seat.focus(Some(a));
        for (name, command) in seat.take() {
            export.command(peer.id, name, command).unwrap();
        }
        let WindowEvent::Focus { serial, .. } = peer.event(&mut export, 2) else {
            panic!("the first window has the focus");
        };
        peer.ack(&mut export, 2, serial).unwrap();
        seat.focus(Some(b));
        for (name, command) in seat.take() {
            export.command(peer.id, name, command).unwrap();
        }
        let mut last = 0;
        for read in 0..reads {
            last = match peer.event(&mut export, 2) {
                WindowEvent::Cancel { serial, .. } | WindowEvent::Unfocus { serial, .. } => serial,
                other => panic!("{other:?}"),
            };
            if read < acks {
                peer.ack(&mut export, 2, last).unwrap();
            }
        }
        export.set_time(ACK_DEADLINE_MICROS - 1);
        export.expire();
        assert!(export.takes_input(peer.id, a) && !export.unfocused(peer.id, a));
        export.set_time(ACK_DEADLINE_MICROS);
        export.expire();
        assert!(
            !export.takes_input(peer.id, a),
            "{reads} read, {acks} acked"
        );
        seat.stalled(a);
        assert!(matches!(seat.take()[..], [(name, Focus { .. })] if name == b));

        // It hears the end of its focus once, however late, and is whole again.
        if reads > acks {
            peer.ack(&mut export, 2, last).unwrap();
        }
        let mut ends = usize::from(reads == 2);
        while !export.takes_input(peer.id, a) {
            let serial = match peer.event(&mut export, 2) {
                WindowEvent::Cancel { serial, .. } => serial,
                WindowEvent::Unfocus { serial, .. } => {
                    ends += 1;
                    serial
                }
                other => panic!("{other:?}"),
            };
            peer.ack(&mut export, 2, serial).unwrap();
        }
        assert!(export.unfocused(peer.id, a));
        assert_eq!(ends, 1);
        assert!(peer.waits(&mut export, 2));
    }
}

#[test]
fn a_window_accepts_only_while_nothing_at_the_seat_is_down() {
    let mut seat = WindowSeat::default();
    assert!(!seat.accepts(A), "no focus");
    seat.focus(Some(A));
    assert!(seat.accepts(A) && !seat.accepts(B));

    seat.down(A, 30);
    assert!(!seat.accepts(A), "a key");
    seat.up(A, 30);
    assert!(seat.accepts(A));
    seat.button(A, true, 1.0);
    assert!(!seat.accepts(A), "a button");
    seat.button(A, false, 1.0);
    assert!(seat.accepts(A));

    for bit in 0..8 {
        seat.keyboard(WindowModifiers::new(1 << bit), 0);
        assert_eq!(seat.accepts(A), bit == 4 || bit == 5, "modifier {bit}");
    }
    seat.keyboard(NONE, 0);
    assert!(seat.accepts(A));

    seat.focus(Some(B));
    assert!(!seat.accepts(A) && !seat.accepts(B), "A has not finished");
    seat.take();
    seat.settled(A);
    assert!(seat.accepts(B));
    seat.stalled(B);
    assert!(!seat.accepts(B), "it does not keep up");
    seat.ready(B);
    assert!(seat.accepts(B));
}

#[test]
fn a_press_that_finds_no_room_leaves_no_release() {
    let mut seat = moving_to_b();
    // The Focus and these keys take all the room.
    for code in 0..MAX_WAITING_INPUT as u32 - 1 {
        seat.down(B, 30 + code);
    }
    seat.button(B, true, 1.0);
    seat.button(B, false, 1.0);
    seat.settled(A);
    let got = seat.take();
    assert!(!got.contains(&(B, click(false, 1))), "{got:?}");
}
