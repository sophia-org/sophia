//! Focus, keys, the pointer and the keymap, as the application reads them.
use super::*;
use sophia_protocol::application_files::CancelScope;

const EVENTS_FID: u32 = 2;
const NONE: WindowModifiers = WindowModifiers::NONE;

/// What a record says, without its serial and time.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Said {
    Size(u32),
    Close,
    Focus(u64, u32),
    Unfocus(u64, LeaseLoss),
    Cancel(u64, CancelScope, LeaseLoss),
    Layout(u64, u32),
    Input(u64, WindowInput),
}
use CancelScope::{Keys, Pointer};
use LeaseLoss::{Ended, KeymapChanged, Stalled};

fn key(code: u32, pressed: bool) -> WindowInput {
    WindowInput::Key {
        code,
        pressed,
        repeat: false,
        modifiers: NONE,
    }
}

fn repeat(code: u32) -> WindowInput {
    WindowInput::Key {
        code,
        pressed: true,
        repeat: true,
        modifiers: NONE,
    }
}

fn button(pressed: bool) -> WindowInput {
    WindowInput::Button {
        code: 272,
        pressed,
        modifiers: NONE,
        x: 1,
        y: 2,
    }
}

const fn motion(x: i32) -> WindowInput {
    WindowInput::Motion { x, y: 0 }
}

const fn scroll(y: i32) -> WindowInput {
    WindowInput::Scroll { x: 0, y }
}

const ENTER: WindowInput = WindowInput::Enter { x: 5, y: 6 };

/// One window whose `events` is open, and a published keymap.
struct Desk {
    export: WindowExport,
    peer: Peer,
    name: WindowName,
}

impl Desk {
    fn new() -> Self {
        let (mut export, mut peer) = producer();
        let name = peer.window(&mut export, 1);
        peer.sized(&mut export, EVENTS_FID, name);
        assert!(export.publish_keymap(peer.id, Arc::from(&b"map one"[..])));
        Self { export, peer, name }
    }

    fn focus(&mut self) -> Result<(), InputRefusal> {
        self.export.focus(self.peer.id, self.name, NONE, 0)
    }

    fn unfocus(&mut self) -> Result<(), InputRefusal> {
        self.export.unfocus(self.peer.id, self.name)
    }

    fn input(&mut self, input: WindowInput) -> Result<(), InputRefusal> {
        self.export.input(self.peer.id, self.name, input)
    }

    fn inputs(&mut self, inputs: &[WindowInput]) {
        for input in inputs {
            assert_eq!(self.input(*input), Ok(()), "{input:?}");
        }
    }

    fn size(&mut self, width: u32) {
        assert!(
            self.export
                .configure(self.peer.id, self.name, (width, 1), 120)
        );
    }

    fn record(&mut self) -> WindowEvent {
        self.peer.event(&mut self.export, EVENTS_FID)
    }

    fn ack(&mut self, serial: u64) -> Result<(), u32> {
        self.peer.ack(&mut self.export, EVENTS_FID, serial)
    }

    fn idle(&mut self) -> bool {
        self.peer.waits(&mut self.export, EVENTS_FID)
    }

    /// Reads one record and acknowledges it if it is a transition.
    fn take(&mut self) -> Said {
        let record = self.record();
        self.answer(record)
    }

    fn answer(&mut self, record: WindowEvent) -> Said {
        let (serial, said) = said(record);
        let report = matches!(
            said,
            Said::Input(_, WindowInput::Motion { .. } | WindowInput::Scroll { .. })
        );
        let expected = if report { Err(EINVAL) } else { Ok(()) };
        assert_eq!(self.ack(serial), expected, "{said:?}");
        said
    }

    /// Everything that waits, in order.
    fn all(&mut self) -> Vec<Said> {
        let mut said = Vec::new();
        loop {
            // Asking whether a read waits would use up a motion.
            let body = Peer::read_body(EVENTS_FID);
            self.peer.send(&mut self.export, 9, 116, &body);
            let Some((_, reply)) = self.peer.replies(&mut self.export).pop() else {
                let flush = 9u16.to_le_bytes();
                self.peer.ask(&mut self.export, 108, &flush).unwrap();
                return said;
            };
            let record = WindowEvent::decode(&reply.unwrap()[4..]).unwrap();
            said.push(self.answer(record));
        }
    }
}

fn said(record: WindowEvent) -> (u64, Said) {
    match record {
        WindowEvent::Configure { serial, width, .. } => (serial, Said::Size(width)),
        WindowEvent::CloseRequested { serial, .. } => (serial, Said::Close),
        WindowEvent::Focus {
            serial,
            lease,
            keymap,
            ..
        } => (serial, Said::Focus(lease, keymap)),
        WindowEvent::Unfocus {
            serial,
            lease,
            cause,
            ..
        } => (serial, Said::Unfocus(lease, cause)),
        WindowEvent::Cancel {
            serial,
            lease,
            scope,
            cause,
            ..
        } => (serial, Said::Cancel(lease, scope, cause)),
        WindowEvent::Layout {
            serial,
            lease,
            group,
            ..
        } => (serial, Said::Layout(lease, group)),
        WindowEvent::Input {
            serial,
            lease,
            input,
            ..
        } => (serial, Said::Input(lease, input)),
        WindowEvent::End { .. } => panic!("{record:?}"),
    }
}

#[test]
fn a_keyboard_lease_runs_from_focus_to_unfocus_and_is_never_reused() {
    let mut desk = Desk::new();
    desk.export.set_time(70);
    let modifiers = WindowModifiers::new(0xc1);
    let (id, name) = (desk.peer.id, desk.name);
    desk.export.focus(id, name, modifiers, 1).unwrap();
    desk.export.set_time(90);
    assert_eq!(
        desk.record(),
        WindowEvent::Focus {
            serial: 2,
            lease: 1,
            time: 70,
            keymap: 1,
            modifiers,
            group: 1
        },
        "with the time of the call, not of the read"
    );
    desk.ack(2).unwrap();
    desk.inputs(&[key(30, true), repeat(30), key(30, false), key(31, true)]);
    desk.export.layout(id, name, 2).unwrap();
    desk.unfocus().unwrap();
    desk.focus().unwrap();
    assert_eq!(
        desk.all(),
        [
            Said::Input(1, key(30, true)),
            Said::Input(1, repeat(30)),
            Said::Input(1, key(30, false)),
            Said::Input(1, key(31, true)),
            Said::Layout(1, 2),
            Said::Cancel(1, Keys, Ended),
            Said::Unfocus(1, Ended),
            Said::Focus(2, 1),
        ]
    );
}

#[test]
fn input_outside_its_lease_or_out_of_order_changes_nothing() {
    let mut desk = Desk::new();
    let (id, name) = (desk.peer.id, desk.name);
    let refused = Err(InputRefusal::Invalid);
    for input in [
        key(30, true),
        button(true),
        motion(1),
        scroll(1),
        WindowInput::Leave,
    ] {
        assert_eq!(desk.input(input), refused, "{input:?}");
    }
    assert_eq!(desk.unfocus(), refused);
    assert_eq!(desk.export.layout(id, name, 1), refused);
    assert_eq!(desk.export.cancel_pointer(id, name), refused);

    desk.focus().unwrap();
    desk.inputs(&[ENTER]);
    assert_eq!(desk.focus(), refused, "one lease of a kind");
    let bad = |code| WindowInput::Button {
        code,
        pressed: true,
        modifiers: NONE,
        x: 0,
        y: 0,
    };
    for input in [
        ENTER,
        key(30, false),
        repeat(30),
        button(false),
        key(0, true),
        key(768, true),
        bad(271),
        bad(277),
    ] {
        assert_eq!(desk.input(input), refused, "{input:?}");
    }
    desk.inputs(&[button(true)]);
    assert_eq!(
        desk.input(WindowInput::Leave),
        refused,
        "a drag keeps its lease"
    );
    desk.inputs(&[button(false), WindowInput::Leave]);
    assert_eq!(
        desk.all(),
        [
            Said::Focus(1, 1),
            Said::Input(2, ENTER),
            Said::Input(2, button(true)),
            Said::Input(2, button(false)),
            Said::Input(2, WindowInput::Leave),
        ]
    );
    // A key held in the last lease is not held in this one.
    desk.inputs(&[key(30, true)]);
    desk.unfocus().unwrap();
    desk.focus().unwrap();
    assert_eq!(desk.input(key(30, false)), refused);

    let gone = Err(InputRefusal::NoWindow);
    desk.export.end_window(id, name, WindowEnd::Policy);
    assert_eq!(desk.input(ENTER), gone);
    assert_eq!(desk.focus(), gone);
}

#[test]
fn a_whole_click_that_was_never_read_stays_in_order() {
    let mut desk = Desk::new();
    let click = [
        ENTER,
        motion(1),
        button(true),
        motion(2),
        button(false),
        WindowInput::Leave,
    ];
    desk.inputs(&click);
    let expected: Vec<_> = click.iter().map(|input| Said::Input(1, *input)).collect();
    assert_eq!(desk.all(), expected);
}

#[test]
fn between_two_transitions_stand_the_last_position_and_the_sum_of_the_scroll() {
    let mut desk = Desk::new();
    desk.inputs(&[ENTER, scroll(120), motion(1), motion(2)]);
    desk.export.set_time(33);
    desk.inputs(&[scroll(-20), motion(3)]);
    // A size separates them as a button does. Its replacement does not again.
    desk.size(10);
    desk.inputs(&[scroll(i32::MAX), scroll(1), scroll(-1)]);
    desk.size(20);
    desk.inputs(&[motion(4), button(true), motion(5)]);
    desk.export.set_time(44);
    assert_eq!(desk.take(), Said::Input(1, ENTER));
    assert_eq!(
        desk.record(),
        WindowEvent::Input {
            serial: 3,
            lease: 1,
            time: 33,
            input: motion(3)
        }
    );
    // The motion was handed over, so a newer one is a record of its own.
    assert_eq!(
        desk.all(),
        [
            Said::Input(1, scroll(100)),
            Said::Size(20),
            Said::Input(1, motion(4)),
            Said::Input(1, scroll(i32::MAX - 1)),
            Said::Input(1, button(true)),
            Said::Input(1, motion(5)),
        ]
    );
    desk.inputs(&[motion(6)]);
    assert_eq!(said(desk.record()).1, Said::Input(1, motion(6)));
    desk.inputs(&[motion(7)]);
    assert_eq!(desk.all(), [Said::Input(1, motion(7))]);
}

#[test]
fn a_lease_that_was_never_sent_is_dropped_whole_and_leaves_one_motion() {
    let mut desk = Desk::new();
    let (id, name) = (desk.peer.id, desk.name);
    desk.inputs(&[ENTER]);
    desk.take();
    for x in 0..50 {
        desk.inputs(&[motion(x), scroll(1)]);
        desk.focus().unwrap();
        desk.inputs(&[key(30, true), scroll(1), motion(x + 1)]);
        desk.unfocus().unwrap();
    }
    assert_eq!(
        desk.all(),
        [Said::Input(1, motion(50)), Said::Input(1, scroll(100)),],
        "what stood around the dropped lease is joined"
    );
    desk.export.cancel_pointer(id, name).unwrap();
    desk.inputs(&[ENTER, button(true)]);
    desk.export.cancel_pointer(id, name).unwrap();
    assert_eq!(desk.all(), [Said::Cancel(1, Pointer, Ended)]);
}

/// A focus and a pointer that the application has read, both holding.
fn both_leases_seen() -> Desk {
    let mut desk = Desk::new();
    desk.focus().unwrap();
    desk.inputs(&[ENTER, key(30, true), button(true)]);
    assert_eq!(desk.all().len(), 4);
    desk
}

#[test]
fn the_seventeenth_waiting_transition_stalls_the_input_and_ends_what_was_seen() {
    let mut desk = both_leases_seen();
    desk.size(10);
    desk.inputs(&[motion(1), scroll(1)]);
    assert_eq!(MAX_WAITING_INPUT, 16);
    for _ in 0..16 {
        desk.inputs(&[repeat(30)]);
    }
    let stalled = Err(InputRefusal::Stalled);
    // Neither the size, nor motion and scroll, were counted.
    desk.inputs(&[motion(2)]);
    assert_eq!(desk.input(repeat(30)), stalled);
    for _ in 0..2 {
        assert_eq!(desk.input(motion(3)), stalled);
        assert_eq!(desk.focus(), stalled);
        assert_eq!(desk.unfocus(), stalled);
    }
    desk.size(20);
    for expected in [
        Said::Size(20),
        Said::Cancel(1, Keys, Stalled),
        Said::Unfocus(1, Stalled),
    ] {
        assert_eq!(desk.take(), expected);
        assert_eq!(desk.input(ENTER), stalled, "after {expected:?}");
    }
    assert_eq!(desk.take(), Said::Cancel(2, Pointer, Stalled));
    // Everything owed is acknowledged. New leases, and nothing comes back.
    desk.focus().unwrap();
    desk.inputs(&[ENTER]);
    assert_eq!(desk.all(), [Said::Focus(3, 1), Said::Input(4, ENTER)]);
}

#[test]
fn a_late_acknowledgement_stalls_once_and_does_not_double_the_end() {
    let mut desk = both_leases_seen();
    desk.inputs(&[key(31, true), key(32, true)]);
    let (late, _) = said(desk.record());
    desk.export.set_time(ACK_DEADLINE_MICROS - 1);
    desk.export.expire();
    desk.inputs(&[key(33, true)]);
    desk.export.set_time(ACK_DEADLINE_MICROS);
    desk.export.expire();
    let stalled = Err(InputRefusal::Stalled);
    assert_eq!(desk.input(key(34, true)), stalled);
    desk.export.set_time(9 * ACK_DEADLINE_MICROS);
    desk.export.expire();
    // The record that was sent stays until its own Ack.
    assert_eq!(said(desk.record()), (late, Said::Input(1, key(31, true))));
    desk.ack(late).unwrap();
    assert_eq!(desk.input(ENTER), stalled);
    assert_eq!(desk.take(), Said::Cancel(1, Keys, Stalled));
    // Late again, during the cleanup.
    let (unfocus, _) = said(desk.record());
    desk.export.set_time(20 * ACK_DEADLINE_MICROS);
    desk.export.expire();
    desk.export.expire();
    desk.ack(unfocus).unwrap();
    assert_eq!(desk.all(), [Said::Cancel(2, Pointer, Stalled)]);
    desk.focus().unwrap();
}

#[test]
fn a_repeated_expiry_neither_dates_nor_moves_what_is_owed() {
    let mut desk = Desk::new();
    desk.focus().unwrap();
    let (focus, _) = said(desk.record());
    desk.export.set_time(ACK_DEADLINE_MICROS);
    desk.export.expire();
    desk.size(10);
    desk.export.set_time(2 * ACK_DEADLINE_MICROS);
    desk.export.expire();
    desk.ack(focus).unwrap();
    let cancel = desk.record();
    assert!(matches!(
        cancel,
        WindowEvent::Cancel {
            time: ACK_DEADLINE_MICROS,
            ..
        }
    ));
    assert_eq!(
        desk.all(),
        [
            Said::Cancel(1, Keys, Stalled),
            Said::Unfocus(1, Stalled),
            Said::Size(10)
        ]
    );
}

#[test]
fn an_unfocus_keeps_the_cause_of_the_cancel_that_was_sent_for_it() {
    let mut desk = Desk::new();
    desk.focus().unwrap();
    desk.take();
    desk.unfocus().unwrap();
    let (cancel, sent) = said(desk.record());
    assert_eq!(sent, Said::Cancel(1, Keys, Ended));
    desk.export.set_time(ACK_DEADLINE_MICROS);
    desk.export.expire();
    assert_eq!(desk.focus(), Err(InputRefusal::Stalled));
    desk.ack(cancel).unwrap();
    assert_eq!(desk.all(), [Said::Unfocus(1, Ended)], "one Cancel only");
    desk.focus().unwrap();
}

#[test]
fn a_window_that_was_never_read_takes_input_again_at_its_next_read() {
    let mut desk = Desk::new();
    desk.focus().unwrap();
    for code in 1..MAX_WAITING_INPUT as u32 {
        desk.inputs(&[key(code, true)]);
    }
    let stalled = Err(InputRefusal::Stalled);
    assert_eq!(desk.input(key(99, true)), stalled);
    assert_eq!(desk.focus(), stalled);
    assert!(desk.idle(), "it saw no lease begin, so none ends");
    desk.focus().unwrap();
    assert_eq!(desk.all(), [Said::Focus(2, 1)]);
}

#[test]
fn a_late_size_alone_and_a_stalled_neighbour_stop_no_input() {
    let mut desk = Desk::new();
    let other = desk.peer.window(&mut desk.export, 2);
    let id = desk.peer.id;
    desk.size(10);
    let (size, _) = said(desk.record());
    desk.export.set_time(ACK_DEADLINE_MICROS);
    assert!(desk.export.overdue(id, desk.name));
    desk.export.expire();
    // Nothing was lost, so a focus may still wait. With it there is input.
    desk.focus().unwrap();
    desk.export.expire();
    assert_eq!(desk.input(ENTER), Err(InputRefusal::Stalled));
    desk.export.focus(id, other, NONE, 0).unwrap();
    desk.export.input(id, other, ENTER).unwrap();
    desk.ack(size).unwrap();
    desk.focus().unwrap();
}

/// The end of a lease takes two places. With one left it stalls instead, and
/// the application still hears of it once.
#[test]
fn the_end_of_a_lease_that_does_not_fit_is_the_end_of_a_stall() {
    let mut desk = Desk::new();
    desk.focus().unwrap();
    desk.inputs(&[key(30, true)]);
    desk.all();
    for _ in 1..MAX_WAITING_INPUT {
        desk.inputs(&[repeat(30)]);
    }
    assert_eq!(desk.unfocus(), Err(InputRefusal::Stalled));
    assert_eq!(
        desk.all(),
        [Said::Cancel(1, Keys, Stalled), Said::Unfocus(1, Stalled)]
    );
}

#[test]
fn a_new_keymap_ends_the_leases_of_the_old_one() {
    let mut desk = Desk::new();
    let id = desk.peer.id;
    let other = desk.peer.window(&mut desk.export, 2);
    desk.focus().unwrap();
    desk.inputs(&[ENTER, key(30, true)]);
    desk.take();
    desk.export.focus(id, other, NONE, 0).unwrap();
    // A refused text leaves everything as it was.
    for bad in [0, MAX_KEYMAP_BYTES + 1] {
        assert!(!desk.export.publish_keymap(id, vec![b' '; bad].into()));
    }
    desk.inputs(&[repeat(30)]);
    assert!(desk.export.publish_keymap(id, Arc::from(&b"map two"[..])));
    assert_eq!(desk.input(repeat(30)), Err(InputRefusal::Invalid));
    desk.focus().unwrap();
    desk.inputs(&[button(true)]);
    assert_eq!(
        desk.all(),
        [
            Said::Input(2, ENTER),
            Said::Input(1, key(30, true)),
            Said::Input(1, repeat(30)),
            Said::Cancel(1, Keys, KeymapChanged),
            Said::Unfocus(1, KeymapChanged),
            Said::Focus(3, 2),
            Said::Input(2, button(true)),
        ]
    );
    // The other window never saw its focus, so it hears nothing of it.
    desk.peer.events(&mut desk.export, 7, other).unwrap();
    assert!(desk.peer.waits(&mut desk.export, 7));
}

#[test]
fn the_keymap_is_read_under_its_pin_and_an_old_generation_is_stale_at_once() {
    fn at(desk: &mut Desk, fid: u32, offset: u64, count: u32) -> Answer {
        let mut body = fid.to_le_bytes().to_vec();
        body.extend(offset.to_le_bytes());
        body.extend(count.to_le_bytes());
        let reply = desk.peer.ask(&mut desk.export, 116, &body)?;
        Ok(reply[4..].to_vec())
    }
    fn header(generation: u32, length: u32) -> Answer {
        let fields = [generation, 1, length, 0];
        Ok(fields.iter().flat_map(|n| n.to_le_bytes()).collect())
    }
    let (one, two) = (1 << 32, 2 << 32);
    let mut desk = Desk::new();
    let id = desk.peer.id;
    desk.peer.walk(&mut desk.export, 5, &[b"keymap"]).unwrap();
    desk.peer.walk(&mut desk.export, 6, &[b"keymap"]).unwrap();
    assert_eq!(desk.peer.lopen(&mut desk.export, 5, 2), Err(EACCES));
    desk.peer.lopen(&mut desk.export, 5, 0).unwrap();
    assert_eq!(desk.peer.lopen(&mut desk.export, 6, 0), Err(BUSY));
    assert_eq!(at(&mut desk, 5, one, 64), Err(ESTALE), "no pin yet");
    assert_eq!(at(&mut desk, 5, 0, 15), Err(EINVAL));
    assert_eq!(at(&mut desk, 5, 0, 17), Err(EINVAL));
    assert_eq!(at(&mut desk, 5, 0, 16), header(1, 7));
    assert_eq!(at(&mut desk, 5, one, 4), Ok(b"map ".to_vec()));
    assert_eq!(at(&mut desk, 5, one + 4, 64), Ok(b"one".to_vec()));
    for past in [7, 8, u64::from(u32::MAX)] {
        assert_eq!(at(&mut desk, 5, one + past, 64), Ok(Vec::new()));
    }
    assert_eq!(at(&mut desk, 5, 3, 64), Err(ESTALE));
    assert_eq!(at(&mut desk, 5, two, 64), Err(ESTALE));

    assert!(desk.export.publish_keymap(id, Arc::from(&b"second"[..])));
    assert_eq!(at(&mut desk, 5, one, 64), Err(ESTALE));
    assert_eq!(at(&mut desk, 5, two, 64), Err(ESTALE), "pinned to the old");
    assert_eq!(at(&mut desk, 5, 0, 16), header(2, 6));
    assert_eq!(at(&mut desk, 5, two, 64), Ok(b"second".to_vec()));
    // The pin goes with the open file.
    desk.peer.clunk(&mut desk.export, 5);
    desk.peer.lopen(&mut desk.export, 6, 0).unwrap();
    assert_eq!(at(&mut desk, 6, two, 64), Err(ESTALE));
}

#[test]
fn no_focus_comes_before_a_keymap_and_a_read_of_it_waits() {
    let (mut export, mut peer) = producer();
    let name = peer.window(&mut export, 1);
    let early = export.focus(peer.id, name, NONE, 0);
    assert_eq!(early, Err(InputRefusal::Invalid));
    peer.walk(&mut export, 5, &[b"keymap"]).unwrap();
    peer.lopen(&mut export, 5, 0).unwrap();
    let mut body = 5u32.to_le_bytes().to_vec();
    body.extend(0u64.to_le_bytes());
    body.extend(16u32.to_le_bytes());
    peer.send(&mut export, 7, 116, &body);
    assert!(peer.replies(&mut export).is_empty());
    assert!(export.publish_keymap(peer.id, Arc::from(&b"m"[..])));
    let replies = peer.replies(&mut export);
    assert_eq!(replies.len(), 1);
    assert_eq!(replies[0].1.as_ref().unwrap()[4..8], [1, 0, 0, 0]);
    export.focus(peer.id, name, NONE, 0).unwrap();
}

/// Session sends sizes and input on two ways, and either may be here first.
#[test]
fn the_first_event_of_a_window_is_its_size_whatever_came_before_it() {
    let (mut export, mut peer) = producer();
    let name = peer.window(&mut export, 1);
    peer.events(&mut export, EVENTS_FID, name).unwrap();
    assert!(export.publish_keymap(peer.id, Arc::from(&b"map"[..])));
    let mut desk = Desk { export, peer, name };
    // One read waits already, and is not answered with any of these.
    let body = Peer::read_body(EVENTS_FID);
    desk.peer.send(&mut desk.export, 7, 116, &body);
    desk.focus().unwrap();
    desk.inputs(&[key(30, true), ENTER, motion(1)]);
    assert!(desk.export.request_close(desk.peer.id, name));
    assert!(desk.peer.replies(&mut desk.export).is_empty());
    desk.size(10);
    desk.size(20);
    let replies = desk.peer.replies(&mut desk.export);
    assert_eq!(replies.len(), 1);
    let first = WindowEvent::decode(&replies[0].1.as_ref().unwrap()[4..]).unwrap();
    assert!(matches!(first, WindowEvent::Configure { serial: 1, .. }));
    assert_eq!(desk.answer(first), Said::Size(20));
    // A later size keeps its place.
    desk.size(30);
    assert_eq!(
        desk.all(),
        [
            Said::Focus(1, 1),
            Said::Input(1, key(30, true)),
            Said::Input(2, ENTER),
            Said::Input(2, motion(1)),
            Said::Close,
            Said::Size(30),
        ]
    );
}
