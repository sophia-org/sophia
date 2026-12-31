//! t110: physical input while Session asks its question. It moves the pointer
//! and answers the question, and reaches nothing else.
use super::*;
use crate::live_session::open_question::OpenQuestion;
use crate::session_question::{Choice, SessionQuestion};
use sophia_protocol::{InputEventKind, InputEventPacket, Rect};

/// Accepts the question and never proves that a screen shows it.
struct Accepts;

impl crate::operator::OperatorDisplay for Accepts {
    fn set_notice(
        &mut self,
        _: Option<sophia_backend_live::LiveSessionNotice>,
    ) -> std::io::Result<()> {
        Ok(())
    }

    fn presented(&mut self) -> Option<sophia_backend_live::PresentedSessionNotice<'_>> {
        None
    }
}

const SCREEN: Rect = Rect {
    x: 0,
    y: 0,
    width: 800,
    height: 600,
};

pub(super) fn open(now: Instant) -> OpenQuestion {
    OpenQuestion::open(
        &mut Accepts,
        SessionQuestion::log_out(1, now, [DeviceId::from_raw(1)].into()),
        vec![SCREEN],
    )
    .unwrap()
}

/// Routes the events, and asserts that no client was sent any of them.
pub(super) fn route(
    open: &mut OpenQuestion,
    pointer: &mut SessionPointerPlacement,
    kinds: &[(InputEventKind, Option<Point>)],
) -> PhysicalInputRouteReport {
    let events = kinds
        .iter()
        .zip(1..)
        .map(|((kind, at), serial)| InputEventPacket {
            serial,
            seat: SeatId::from_raw(1),
            device: DeviceId::from_raw(1),
            time_msec: serial,
            kind: *kind,
            global_position: *at,
            target_surface: None,
            local_position: None,
        })
        .collect();
    let (sender, receiver) = sync_channel(8);
    let (mut repeat, _) = super::test_key_repeat_parts();
    let report = crate::live_session::question::route_question_input(
        events,
        open,
        &mut SessionClientKeyState::default(),
        &sender,
        &mut FrontendKeyMapper::new(),
        &mut repeat,
        &mut EmergencyChordState::awaiting_arm(),
        &mut VirtualTerminalChordState::default(),
        &mut PhysicalKeyboardCoverage::default(),
        &mut sophia_engine::ContentCaptureState::default(),
        pointer,
        &mut 1,
        10,
    )
    .unwrap();
    assert_eq!(receiver.try_iter().count(), 0);
    assert!(report.wm_actions.is_empty() && report.policy_inputs.is_empty());
    assert_eq!(report.keys_routed + report.pointer_routed, 0);
    report
}

fn key(keycode: u32, pressed: bool) -> (InputEventKind, Option<Point>) {
    (InputEventKind::Key { keycode, pressed }, None)
}

fn button(pressed: bool) -> (InputEventKind, Option<Point>) {
    let button = 0x110;
    (InputEventKind::PointerButton { button, pressed }, None)
}

#[test]
fn input_moves_the_pointer_and_answers_only_the_question() {
    let now = Instant::now();
    let mut pointer = SessionPointerPlacement::default();
    pointer.center_on_primary_output(sophia_protocol::Size {
        width: 800,
        height: 600,
    });
    let before = pointer.position().unwrap();
    let mut asked = open(now);
    asked.question.presented();
    // From the centre to the middle of the action's line.
    let to = Point {
        x: 40.0 - before.x,
        y: 68.0 - before.y,
    };
    let report = route(
        &mut asked,
        &mut pointer,
        &[
            (InputEventKind::PointerMotion, Some(to)),
            button(true),
            button(false),
        ],
    );
    assert_eq!(pointer.position(), Some(Point { x: 40.0, y: 68.0 }));
    assert!(matches!(report.pointer_cursor_target, Some((_, None))));
    assert_eq!(asked.question.answer(true, now), Some(Choice::Act));
}

#[test]
fn an_unseen_question_can_only_be_cancelled() {
    let now = Instant::now();
    let mut pointer = SessionPointerPlacement::default();
    let mut asked = open(now);
    let taps = [108, 28].map(|code| [key(code, true), key(code, false)]);
    route(&mut asked, &mut pointer, &taps.concat());
    assert_eq!(asked.turn(&mut Accepts, now), None);
    route(&mut asked, &mut pointer, &[key(1, true), key(1, false)]);
    assert_eq!(asked.turn(&mut Accepts, now), Some(Choice::Cancel));
    // Nobody ever saw this one, so it ends by itself.
    let mut unseen = open(now);
    let late = now + crate::session_question::ANSWER;
    assert_eq!(unseen.turn(&mut Accepts, late), Some(Choice::Cancel));
}

#[test]
fn a_person_can_still_leave_for_another_terminal() {
    let mut asked = open(Instant::now());
    let chord = [29, 56, 60].map(|code| key(code, true));
    let report = route(&mut asked, &mut SessionPointerPlacement::default(), &chord);
    assert_eq!(report.virtual_terminal, Some(2));
}
