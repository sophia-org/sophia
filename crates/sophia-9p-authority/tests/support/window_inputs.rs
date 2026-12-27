//! Several applications on one seat, by the surfaces that Session knows.
use super::*;
use crate::windows::port::{WindowPort, link};
use sophia_protocol::{
    AuthorityRoutedInputMode as Mode, DeviceId, InputEventKind as Kind, Point, RoutedInputRequest,
    SeatId, SurfaceId,
};

/// One application with one window, its `events` at 2.
struct App {
    export: WindowExport,
    peer: Peer,
    port: WindowPort,
    name: WindowName,
}

impl App {
    fn new() -> (Self, WindowLink) {
        let (mut export, mut peer) = producer();
        let name = peer.window(&mut export, 1);
        peer.events(&mut export, 2, name).unwrap();
        assert!(export.publish_keymap(peer.id, Arc::from(&b"map"[..])));
        let (link, port) = link(Box::new(|| {}), Box::new(|| {}));
        let app = Self {
            export,
            peer,
            port,
            name,
        };
        (app, link)
    }

    /// Serves until the application has read and answered everything.
    fn heard(&mut self) -> Vec<WindowEvent> {
        let mut heard = Vec::new();
        self.port.before(&mut self.export, self.peer.id);
        while !self.peer.waits(&mut self.export, 2) {
            let event = self.peer.event(&mut self.export, 2);
            let bytes = event.encode().unwrap();
            let serial = u64::from_le_bytes(bytes[8..16].try_into().unwrap());
            self.peer.ack(&mut self.export, 2, serial).unwrap();
            heard.push(event);
        }
        self.port.after(&mut self.export, self.peer.id);
        heard
    }
}

fn surface(index: u32) -> SurfaceId {
    SurfaceId::new(index, 1)
}

fn to(index: u32, kind: Kind) -> RoutedInputRequest {
    RoutedInputRequest {
        serial: 1,
        seat: SeatId::from_raw(1),
        device: DeviceId::from_raw(1),
        time_msec: 0,
        target_surface: surface(index),
        global_position: Point::default(),
        local_position: Point { x: 3.0, y: 4.0 },
        kind,
    }
}

const PRESS: Kind = Kind::Key {
    keycode: 30,
    pressed: true,
};

fn two() -> (WindowInputs, [App; 2]) {
    let mut inputs = WindowInputs::default();
    let apps = [1, 2].map(|index| {
        let (app, link) = App::new();
        let id = inputs.connect(link);
        assert!(inputs.place(surface(index), id, app.name));
        assert!(!inputs.place(surface(index + 10), id, app.name), "once");
        assert!(!inputs.place(surface(index), id, app.name));
        app
    });
    let (_third, link) = App::new();
    let id = inputs.connect(link);
    assert!(!inputs.place(surface(1), id, apps[0].name), "taken");
    // Both applications call their window the same, and are told apart.
    assert_eq!(apps[0].name, apps[1].name);
    (inputs, apps)
}

#[test]
fn keys_follow_the_focus_from_one_application_to_another() {
    let (mut inputs, [mut a, mut b]) = two();
    inputs.focus(Some(surface(1)));
    assert!(inputs.route(&to(1, PRESS), Mode::Deliver));
    assert!(matches!(
        a.heard()[..],
        [WindowEvent::Focus { .. }, WindowEvent::Input { .. }]
    ));
    inputs.focus(Some(surface(2)));
    assert!(inputs.route(&to(2, PRESS), Mode::Deliver));
    assert!(b.heard().is_empty(), "the first has not answered");
    assert!(matches!(
        a.heard()[..],
        [WindowEvent::Cancel { .. }, WindowEvent::Unfocus { .. }]
    ));
    assert!(inputs.poll().is_empty());
    assert!(matches!(
        b.heard()[..],
        [WindowEvent::Focus { .. }, WindowEvent::Input { .. }]
    ));
    // To a window that is not native, or to none.
    inputs.focus(Some(surface(9)));
    assert!(!inputs.route(&to(9, PRESS), Mode::Deliver));
    assert_eq!(b.heard().len(), 2);
}

#[test]
fn the_pointer_leaves_for_a_surface_that_is_not_native_but_a_key_does_not_move_it() {
    let (mut inputs, [mut a, _b]) = two();
    let kind = |event: &WindowEvent| match event {
        WindowEvent::Input { input, .. } => *input,
        other => panic!("{other:?}"),
    };
    assert!(inputs.route(&to(1, Kind::PointerMotion), Mode::Deliver));
    assert!(!inputs.route(&to(9, PRESS), Mode::Deliver));
    let context = Mode::PointerCursorContext { generation: 1 };
    assert!(!inputs.route(&to(9, Kind::PointerMotion), context));
    let heard: Vec<_> = a.heard().iter().map(kind).collect();
    assert_eq!(heard, [WindowInput::Enter { x: 3, y: 4 }]);
    assert!(!inputs.route(&to(9, Kind::PointerMotion), Mode::Deliver));
    let heard: Vec<_> = a.heard().iter().map(kind).collect();
    assert_eq!(heard, [WindowInput::Leave]);
}

#[test]
fn an_application_that_ends_gives_way_and_its_surface_is_told_once() {
    for (polled, by_window) in [(true, false), (false, false), (true, true)] {
        let (mut inputs, [mut a, mut b]) = two();
        inputs.focus(Some(surface(1)));
        assert_eq!(a.heard().len(), 1);
        inputs.focus(Some(surface(2)));
        if by_window {
            a.export.end_window(a.peer.id, a.name, WindowEnd::Requested);
            a.port.after(&mut a.export, a.peer.id);
            a.port.before(&mut a.export, a.peer.id);
            a.port.after(&mut a.export, a.peer.id);
        } else {
            drop(a);
        }
        let focused = |heard: Vec<_>| matches!(heard[..], [WindowEvent::Focus { .. }]);
        if polled {
            assert_eq!(inputs.poll(), [surface(1)]);
            assert!(focused(b.heard()));
        } else {
            // Found out by sending, and still told by the next poll.
            assert!(inputs.route(&to(1, Kind::PointerMotion), Mode::Deliver));
            assert!(focused(b.heard()), "not only at the next poll");
            assert_eq!(inputs.poll(), [surface(1)]);
        }
        assert!(inputs.poll().is_empty());
        assert!(!inputs.route(&to(1, PRESS), Mode::Deliver));
    }
}

#[test]
fn the_state_of_the_keyboard_is_kept_while_no_native_window_listens() {
    let (mut inputs, [mut a, _b]) = two();
    let control = WindowModifiers::new(2);
    inputs.keyboard(control, 1);
    assert!(a.heard().is_empty());
    inputs.focus(Some(surface(1)));
    inputs.keyboard(WindowModifiers::NONE, 2);
    let heard = a.heard();
    let [
        WindowEvent::Focus {
            modifiers, group, ..
        },
        WindowEvent::Layout { group: next, .. },
    ] = heard[..]
    else {
        panic!("{heard:?}");
    };
    assert_eq!((modifiers, group, next), (control, 1, 2));
}

#[test]
fn the_end_of_a_window_that_was_sent_nothing_is_told_once() {
    // It ends after the serving thread knew it, or before.
    for known in [true, false] {
        let (mut inputs, [mut a, _b]) = two();
        if known {
            assert!(a.heard().is_empty());
        }
        a.export.end_window(a.peer.id, a.name, WindowEnd::Requested);
        a.port.before(&mut a.export, a.peer.id);
        a.port.after(&mut a.export, a.peer.id);
        assert_eq!(inputs.poll(), [surface(1)], "known {known}");
        a.port.after(&mut a.export, a.peer.id);
        assert!(inputs.poll().is_empty());
        assert!(!inputs.route(&to(1, PRESS), Mode::Deliver));
    }
}

#[test]
fn a_window_is_not_placed_on_a_link_that_has_ended() {
    let mut inputs = WindowInputs::default();
    let (app, link) = App::new();
    let id = inputs.connect(link);
    let name = app.name;
    drop(app);
    assert!(!inputs.place(surface(1), id, name));
    assert!(!inputs.route(&to(1, PRESS), Mode::Deliver));
}

#[test]
fn only_the_placed_window_with_the_focus_accepts() {
    let (mut inputs, _apps) = two();
    assert!(!inputs.accepts(surface(1)), "no focus");
    inputs.focus(Some(surface(1)));
    assert!(inputs.accepts(surface(1)));
    assert!(!inputs.accepts(surface(2)));
    assert!(!inputs.accepts(surface(9)), "not native");
}
