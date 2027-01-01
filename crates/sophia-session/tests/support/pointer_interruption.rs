//! What a client is told when a lock, a lost output, a lost device or a moved
//! target interrupts its pointer (t535). Real: Engine's capture state,
//! Session's admission, the record codec and the client state that the Rust SDK
//! uses. Supplied: the picture, the journal (`Peer`) and the owner loop's calls,
//! which its macro holds inline. A real connection at revision 20 needs the
//! protected launch in a guest.
use super::*;
use sophia_engine::{
    ContentCaptureState, PresentedContentBinding, PresentedContentTransform,
    reconcile_content_continuity, resolve_content_pointer_input,
};
use sophia_protocol::shell_r20::{Limits, pointer as wire};
use sophia_protocol::{ContentLimits, DeviceId, InputEventKind as Kind, Point, Rect, SeatId};

const SEAT: SeatId = SeatId::from_raw(1);
const MOUSE: DeviceId = DeviceId::from_raw(2);
const LEFT: u32 = 0x110;
const DOWN: Kind = Kind::PointerButton {
    button: LEFT,
    pressed: true,
};
const UP: Kind = Kind::PointerButton {
    button: LEFT,
    pressed: false,
};
const TRACK: f64 = 5.;
const BUTTON: f64 = 140.;
/// The contract's reasons.
const WITHDRAWN: u16 = 2;
const TOPOLOGY: u16 = 6;
const DEVICE: u16 = 7;
const LOCK: u16 = 8;

/// One bar with a slider on the left and a button on the right.
fn bar(output_generation: u64) -> PresentedContentBinding {
    let mut track = target(1);
    track.output.generation = output_generation;
    track.allocation.generation = output_generation;
    track.allocation_logical.width = 160;
    track.allocation_pixel.width = 160;
    let mut button = Target {
        continuity: ContentTargetContinuity::mint(),
        target_id: 2,
        action_id: 2,
        ..track.clone()
    };
    button.bounds_px.x = 128;
    button.bounds_px.width = 32;
    button.pointer = ContentPointerPolicy {
        hover: true,
        press: true,
        ..Default::default()
    };
    PresentedContentBinding {
        grant: track.grant,
        output: track.output,
        candidate_generation: 1,
        presentation_epoch: 1,
        interaction_generation: 1,
        transform: PresentedContentTransform {
            viewport: Rect {
                x: 0,
                y: 0,
                width: 160,
                height: 24,
            },
            layout_generation: 1,
        },
        authority_current: true,
        allocations: vec![(
            track.allocation,
            track.allocation_logical,
            track.allocation_pixel,
        )],
        targets: vec![track, button],
        popouts: Vec::new(),
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Held {
    Nothing,
    Button,
    Drag,
}

const HELD: [Held; 3] = [Held::Nothing, Held::Button, Held::Drag];

struct Desk {
    engine: ContentCaptureState,
    session: PointerState,
    peer: Peer,
    client: wire::PointerState,
    /// What the client has read: records, actions and their event ids.
    read: (usize, usize),
    /// The presented picture, or none once its output is gone.
    picture: Option<PresentedContentBinding>,
    mouse: DeviceId,
    now_usec: u64,
}

impl Desk {
    fn new() -> Self {
        let picture = bar(1);
        let limits = Limits {
            base: ContentLimits::prototype(picture.grant),
            hover_granted: true,
            press_granted: true,
            drag_granted: true,
            drag_axis_steps: 256,
            drag_max_rate_millihz: 60_000,
            max_overlays: 0,
            max_overlay_extent_px: 0,
            max_overlay_bytes: 0,
            overlay_lifetime_ms: 0,
        };
        Self {
            engine: Default::default(),
            session: Default::default(),
            peer: peer(32),
            client: wire::PointerState::new(&limits),
            read: (0, 0),
            picture: Some(picture),
            mouse: MOUSE,
            now_usec: 0,
        }
    }

    /// One delivery, then the client reads the journal to its end. Returns what
    /// it read.
    fn deliver(&mut self, input: &ContentPointerInput, external: u16) -> Vec<Message> {
        self.now_usec += 1_000;
        let targets = self.picture.iter().flat_map(|b| &b.targets);
        let hover = self
            .engine
            .content_hover(SEAT)
            .filter(|t| targets.clone().any(|p| p == *t));
        let accepted = self
            .session
            .route(
                &mut self.peer,
                Observation {
                    grant: target(1).grant,
                    input,
                    permit_new: true,
                    hover,
                    external,
                    now_usec: self.now_usec,
                    rate: 60_000,
                },
                targets,
            )
            .unwrap();
        assert!(accepted);
        let new = self.peer.records[self.read.0..].to_vec();
        for message in &new {
            self.receive(*message);
        }
        self.read.1 = self.peer.actions.len();
        new
    }

    /// The bytes of one record, as the client takes them.
    fn receive(&mut self, message: Message) {
        self.read.0 += 1;
        let event_id = (self.read.0 + self.read.1) as u64;
        let sent = self.client_sequences(&message);
        let value = match message {
            Message::Hover { over, reason } => wire::PointerValue::Hover {
                over,
                reason,
                sequence: sent,
            },
            Message::Press { place, press_id } => wire::PointerValue::Press { place, press_id },
            Message::PressEnd {
                press_id,
                outcome,
                reason,
            } => wire::PointerValue::PressEnd {
                press_id,
                outcome,
                reason,
            },
            Message::Drag {
                press_id,
                x,
                y,
                last,
            } => wire::PointerValue::Drag {
                press_id,
                x,
                y,
                last,
                sequence: sent,
            },
            Message::Steps { .. } => panic!("no wheel here"),
        };
        let bytes = wire::PointerEvent {
            journal_sequence: event_id,
            transaction: TransactionId::from_raw(event_id),
            grant: target(1).grant,
            event_id,
            value,
        }
        .encode()
        .unwrap();
        let event = wire::PointerEvent::decode(&bytes).unwrap();
        self.client.event(&event).unwrap();
    }

    /// The number of this record among those of its kind.
    fn client_sequences(&self, message: &Message) -> u64 {
        let same =
            |other: &&Message| std::mem::discriminant(*other) == std::mem::discriminant(message);
        self.peer.records[..self.read.0].iter().filter(same).count() as u64
    }

    fn acknowledge(&mut self) {
        while let Some(ack) = self.client.ack(TransactionId::from_raw(1), 1) {
            let count = match ack.kind {
                wire::AckKind::Hover => &mut self.peer.progress.hover,
                wire::AckKind::Drag => &mut self.peer.progress.drag,
                wire::AckKind::Steps => &mut self.peer.progress.steps,
            };
            count.acked = ack.sequence;
        }
    }

    fn pointer(&mut self, x: f64, packet: Kind) -> Vec<Message> {
        let input = resolve_content_pointer_input(
            &mut self.engine,
            SEAT,
            self.mouse,
            packet,
            Some(Point { x, y: 10. }),
            self.picture.as_slice(),
            None,
            false,
        );
        let records = self.deliver(&input, 5);
        self.acknowledge();
        records
    }

    /// A turn without input, as the owner takes before each batch.
    fn idle(&mut self, x: f64) -> Vec<Message> {
        let input = self.engine.refresh_content_pointer(
            SEAT,
            Some(Point { x, y: 10. }),
            self.picture.as_slice(),
            None,
        );
        let records = self.deliver(&input, 6);
        self.acknowledge();
        records
    }

    /// The owner's `revoke_chrome_captures`.
    fn interrupt(&mut self, reason: u16) -> Vec<Message> {
        self.engine.revoke_targets();
        let input = self.engine.cancel_content_pointer(SEAT);
        self.deliver(&input, reason)
    }

    /// Hovers, and holds what `held` says. Returns where the pointer rests.
    fn begin(&mut self, held: Held) -> f64 {
        let x = match held {
            Held::Drag => TRACK,
            _ => BUTTON,
        };
        self.pointer(x, Kind::PointerMotion);
        assert!(self.client.hover().is_some());
        if held == Held::Nothing {
            return x;
        }
        self.pointer(x, DOWN);
        assert!(self.client.press().is_some());
        if held == Held::Button {
            return x;
        }
        // Too soon after the first value, so only the end can carry this one.
        let end = self.pointer(100., Kind::PointerMotion);
        assert!(end.is_empty(), "{end:?}");
        100.
    }

    /// The client is told once that nothing is hovered or pressed, from room
    /// that Session already held.
    fn check_end(&mut self, held: Held, records: &[Message], why: u16) {
        let mut expected = vec![Message::Hover {
            over: None,
            reason: why,
        }];
        let press_id = self.peer.records.iter().rev().find_map(|m| match m {
            Message::Press { press_id, .. } => Some(*press_id),
            _ => None,
        });
        if held == Held::Drag {
            expected.push(drag_message(press_id.unwrap(), value(200), true));
        }
        if held != Held::Nothing {
            expected.push(Message::PressEnd {
                press_id: press_id.unwrap(),
                outcome: 3,
                reason: why,
            });
        }
        assert_eq!(records, expected, "{held:?}");
        assert_eq!((self.client.hover(), self.client.press()), (None, None));
        assert!(self.peer.actions.is_empty(), "{held:?}");
        assert_eq!((self.peer.held, self.peer.place), (0, false), "{held:?}");
    }

    /// The bar is usable again: a whole click gives one action.
    fn check_click(&mut self) {
        self.pointer(BUTTON, Kind::PointerMotion);
        self.pointer(BUTTON, DOWN);
        assert_eq!(self.client.press().unwrap().target_id, 2);
        self.pointer(BUTTON, UP);
        assert_eq!(self.client.press(), None);
        assert_eq!(self.client.hover().unwrap().target_id, 2);
        let epoch = self.picture.as_ref().unwrap().presentation_epoch;
        assert_eq!(self.peer.actions, [(1, epoch)]);
    }
}

#[test]
fn a_lock_tells_the_client_that_nothing_is_hovered_or_pressed() {
    for held in HELD {
        for released_under_the_lock in [true, false] {
            let mut desk = Desk::new();
            let x = desk.begin(held);
            // A full journal must not stop the ends.
            let free = std::mem::take(&mut desk.peer.free);
            let records = desk.interrupt(LOCK);
            desk.check_end(held, &records, LOCK);
            desk.peer.free += free;
            desk.acknowledge();

            let pressed = held != Held::Nothing;
            if pressed && released_under_the_lock {
                // The lock takes this release. Nothing is delivered.
                desk.engine.observe_covered_release(SEAT, MOUSE, LEFT);
            }
            // After the unlock the same picture is hovered as a new state.
            let records = desk.idle(x);
            let [
                Message::Hover {
                    over: Some(over), ..
                },
            ] = records[..]
            else {
                panic!("{held:?} {records:?}")
            };
            assert_eq!(desk.client.hover(), Some(over));
            if pressed && !released_under_the_lock {
                let late = desk.pointer(x, UP);
                assert!(late.is_empty(), "{late:?}");
                assert!(desk.peer.actions.is_empty());
            }
            desk.check_click();
        }
    }
}

/// Reason 6 is what Session sends at the topology notice, before it knows that
/// the output is lost. Reason 2 is a picture withdrawn with no notice first.
/// Neither shows the path of a known loss, reason 7.
#[test]
fn an_output_removed_during_a_press_ends_it_once() {
    for held in HELD {
        for noticed in [true, false] {
            let mut desk = Desk::new();
            let x = desk.begin(held);
            let free = std::mem::take(&mut desk.peer.free);
            if noticed {
                let records = desk.interrupt(TOPOLOGY);
                desk.check_end(held, &records, TOPOLOGY);
                desk.picture = None;
                let again = desk.idle(x);
                assert!(again.is_empty(), "{again:?}");
            } else {
                desk.picture = None;
                let records = desk.idle(x);
                desk.check_end(held, &records, WITHDRAWN);
            }
            desk.peer.free += free;
            if held != Held::Nothing {
                let late = desk.pointer(x, UP);
                assert!(late.is_empty(), "{late:?}");
            }
            // The output returns with a new identity.
            desk.picture = Some(bar(2));
            desk.check_click();
            assert_eq!(desk.client.hover().unwrap().output.generation, 2);
        }
    }
}

/// The calls and the reason are those of `DeviceRemoved` in `input/routing.rs`,
/// repeated here. A real mouse may send its release before it goes.
#[test]
fn a_removed_device_ends_its_hover_and_press_once() {
    for held in HELD {
        // A new device may have the ID of the one that left.
        for next in [MOUSE, DeviceId::from_raw(3)] {
            let mut desk = Desk::new();
            let x = desk.begin(held);
            let free = std::mem::take(&mut desk.peer.free);
            let other = DeviceId::from_raw(9);
            assert!(desk.engine.departing_pointer_input(SEAT, other).is_none());
            let input = desk.engine.departing_pointer_input(SEAT, MOUSE).unwrap();
            let records = desk.deliver(&input, DEVICE);
            desk.engine.remove_device(MOUSE);
            desk.check_end(held, &records, DEVICE);
            desk.peer.free += free;
            desk.acknowledge();

            assert!(desk.engine.departing_pointer_input(SEAT, MOUSE).is_none());
            // The picture is still there, but no device points at it.
            let again = desk.idle(x);
            assert!(again.is_empty(), "{again:?}");
            desk.mouse = next;
            desk.check_click();
        }
    }
}

/// The track moves under a still pointer, which remains inside it.
#[test]
fn a_target_moved_during_a_drag_ends_it_once() {
    let mut desk = Desk::new();
    let x = desk.begin(Held::Drag);
    let free = std::mem::take(&mut desk.peer.free);
    let old = desk.picture.take().unwrap();
    let mut next = old.clone();
    next.candidate_generation += 1;
    next.presentation_epoch += 1;
    for target in &mut next.targets {
        target.candidate_generation += 1;
        target.presentation_epoch += 1;
    }
    next.targets[0].bounds_px.x += 8;
    next.targets[0].bounds_px.width -= 8;
    reconcile_content_continuity(Some(&old), &mut next);
    desk.picture = Some(next);
    let records = desk.idle(x);
    desk.check_end(Held::Drag, &records, WITHDRAWN);
    desk.peer.free += free;

    // The moved track is hovered as a new state. The old release gives nothing.
    let records = desk.idle(x);
    assert!(
        matches!(records[..], [Message::Hover { over: Some(_), .. }]),
        "{records:?}"
    );
    let late = desk.pointer(x, UP);
    assert!(late.is_empty(), "{late:?}");

    // The next press is on the track where it is now.
    desk.pointer(x, DOWN);
    let press = desk.client.press().unwrap();
    assert_eq!((press.target_id, press.presentation_epoch), (1, 2));
    desk.pointer(x, UP);
    assert_eq!(desk.client.press(), None);
    assert!(desk.peer.actions.is_empty());
    desk.check_click();
}
