//! A seat, its link and the serving side, as the two loops use them.
use super::*;
use crate::windows::port::{WindowPort, link};
use std::sync::atomic::{AtomicUsize, Ordering};

const NONE: WindowModifiers = WindowModifiers::NONE;

struct Both {
    export: WindowExport,
    peer: Peer,
    port: WindowPort,
    link: WindowLink,
    seat: WindowSeat<WindowName>,
    names: [WindowName; 2],
    notified: Arc<AtomicUsize>,
}

impl Both {
    /// Two windows, their `events` at 2 and 3, the first focused and told so.
    fn new() -> Self {
        let (mut export, mut peer) = producer();
        let names = [1, 2].map(|request| peer.window(&mut export, request));
        for (fid, name) in (2..).zip(names) {
            peer.events(&mut export, fid, name).unwrap();
        }
        assert!(export.publish_keymap(peer.id, Arc::from(&b"map"[..])));
        let notified = Arc::new(AtomicUsize::new(0));
        let count = notified.clone();
        let (link, port) = link(
            Box::new(|| {}),
            Box::new(move || {
                count.fetch_add(1, Ordering::Relaxed);
            }),
        );
        let mut both = Self {
            export,
            peer,
            port,
            link,
            seat: WindowSeat::default(),
            names,
            notified,
        };
        both.seat.focus(Some(names[0]));
        assert_eq!(both.session(), []);
        both.serve();
        let focus = both.event(2);
        assert!(matches!(focus, WindowEvent::Focus { .. }));
        both.ack(2, focus);
        both
    }

    /// Session's turn: what it heard goes to the seat, what is due to the link.
    fn session(&mut self) -> Vec<(WindowName, WindowNotice)> {
        let mut heard = Vec::new();
        while let Some((name, notice)) = self.link.notice().unwrap() {
            heard.push((name, notice));
            match notice {
                WindowNotice::Settled => self.seat.settled(name),
                WindowNotice::Stalled => self.seat.stalled(name),
                WindowNotice::Ready => self.seat.ready(name),
                WindowNotice::Gone => self.seat.gone(name),
            }
        }
        for (name, command) in self.seat.take() {
            self.link.send(name, command).unwrap();
        }
        heard
    }

    /// The serving thread's turn, up to where requests are served.
    fn serve(&mut self) {
        self.export.expire();
        self.port.before(&mut self.export, self.peer.id);
    }

    fn served(&mut self) {
        self.port.after(&mut self.export, self.peer.id);
    }

    fn event(&mut self, fid: u32) -> WindowEvent {
        self.peer.event(&mut self.export, fid)
    }

    fn ack(&mut self, fid: u32, event: WindowEvent) {
        let (WindowEvent::Focus { serial, .. }
        | WindowEvent::Cancel { serial, .. }
        | WindowEvent::Unfocus { serial, .. }) = event
        else {
            panic!("{event:?}");
        };
        self.peer.ack(&mut self.export, fid, serial).unwrap();
        self.served();
    }

    fn kinds(&mut self, fid: u32) -> Vec<u8> {
        let mut kinds = Vec::new();
        while !self.peer.waits(&mut self.export, fid) {
            let event = self.event(fid);
            kinds.push(event.encode().unwrap()[4]);
            self.ack(fid, event);
        }
        kinds
    }
}

const FOCUS: u8 = 2;
const UNFOCUS: u8 = 3;
const CANCEL: u8 = 5;

#[test]
fn the_focus_moves_once_the_old_window_has_answered() {
    let mut both = Both::new();
    let [a, b] = both.names;
    both.seat.focus(Some(b));
    both.session();
    both.serve();
    let before = both.notified.load(Ordering::Relaxed);
    assert_eq!(both.kinds(2), [CANCEL, UNFOCUS]);
    assert_eq!(both.notified.load(Ordering::Relaxed), before + 1);
    assert_eq!(both.session(), [(a, WindowNotice::Settled)]);
    both.serve();
    assert_eq!(both.kinds(3), [FOCUS]);
    assert_eq!(both.session(), [], "settled once");
}

#[test]
fn a_stall_is_told_though_the_answer_comes_in_the_same_turn() {
    let mut both = Both::new();
    let [a, b] = both.names;
    both.seat.focus(Some(b));
    both.session();
    both.serve();
    let cancel = both.event(2);
    both.export.set_time(ACK_DEADLINE_MICROS);
    both.serve();
    both.ack(2, cancel);
    assert_eq!(both.kinds(2), [UNFOCUS]);
    let heard = [WindowNotice::Stalled, WindowNotice::Ready].map(|notice| (a, notice));
    assert_eq!(both.session(), heard);
    both.serve();
    assert_eq!(both.kinds(3), [FOCUS]);
}

#[test]
fn a_window_that_catches_up_within_one_turn_still_has_its_stall_told() {
    let mut both = Both::new();
    let [a, _] = both.names;
    both.seat.keyboard(NONE, 1);
    both.session();
    both.serve();
    let WindowEvent::Layout { mut serial, .. } = both.event(2) else {
        panic!("a new layout");
    };
    both.export.set_time(ACK_DEADLINE_MICROS);
    both.serve();
    for _ in 0..3 {
        both.peer.ack(&mut both.export, 2, serial).unwrap();
        serial += 1;
        if !both.peer.waits(&mut both.export, 2) {
            both.event(2);
        }
    }
    both.served();
    let heard = [WindowNotice::Stalled, WindowNotice::Ready].map(|notice| (a, notice));
    assert_eq!(both.session(), heard);
    both.serve();
    assert_eq!(both.kinds(2), [FOCUS]);
}

#[test]
fn what_was_sent_before_a_stall_was_heard_of_is_dropped() {
    let mut both = Both::new();
    let [a, _] = both.names;
    let press = |code| {
        WindowCommand::Input(WindowInput::Key {
            code,
            pressed: true,
            repeat: false,
            modifiers: NONE,
        })
    };
    both.link.send(a, press(30)).unwrap();
    both.serve();
    let late = both.event(2);
    both.export.set_time(ACK_DEADLINE_MICROS);
    both.serve();
    let WindowEvent::Input { serial, .. } = late else {
        panic!("{late:?}");
    };
    both.peer.ack(&mut both.export, 2, serial).unwrap();
    assert_eq!(both.kinds(2), [CANCEL, UNFOCUS]);
    // The window has recovered, and Session has not heard of any of it.
    let focus = WindowCommand::Focus {
        modifiers: NONE,
        group: 0,
    };
    both.link.send(a, focus).unwrap();
    both.link.send(a, press(31)).unwrap();
    both.serve();
    assert!(both.kinds(2).is_empty());
    // Now it hears, and focuses the window anew.
    both.session();
    both.serve();
    assert_eq!(both.kinds(2), [FOCUS]);
}

#[test]
fn a_window_that_ended_is_told_and_a_stopped_thread_ends_the_link() {
    let mut both = Both::new();
    let [a, b] = both.names;
    both.export
        .end_window(both.peer.id, a, WindowEnd::Requested);
    both.served();
    both.served();
    assert_eq!(both.session(), [(a, WindowNotice::Gone)]);
    let leave = WindowCommand::CancelPointer;
    let taken = (0..2000).take_while(|_| both.link.send(b, leave).is_ok());
    assert_eq!(taken.count(), 1024);
    let Both {
        port,
        mut link,
        notified,
        ..
    } = both;
    let before = notified.load(Ordering::Relaxed);
    drop(port);
    assert_eq!(notified.load(Ordering::Relaxed), before + 1);
    assert_eq!(link.send(b, leave), Err(LinkEnded));
    assert_eq!(link.notice(), Err(LinkEnded));
}

#[test]
fn a_session_woken_by_the_end_of_the_thread_finds_the_link_ended() {
    let shared = Arc::new(std::sync::Mutex::new(None::<WindowLink>));
    let found = Arc::new(std::sync::Mutex::new(None));
    let (at_wake, seen) = (shared.clone(), found.clone());
    let notify = move || {
        let mut link = at_wake.lock().unwrap();
        *seen.lock().unwrap() = link.as_mut().map(WindowLink::notice);
    };
    let (link, port) = link(Box::new(|| {}), Box::new(notify));
    *shared.lock().unwrap() = Some(link);
    drop(port);
    assert_eq!(*found.lock().unwrap(), Some(Err(LinkEnded)));
}
