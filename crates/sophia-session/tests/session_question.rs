//! t110: what counts as an answer to Session's own question.
use std::time::{Duration, Instant};

use sophia_protocol::{DeviceId, Point, Rect};
use sophia_session::session_question::{ANSWER, Choice, SessionQuestion};

const ESCAPE: u32 = 1;
const ENTER: u32 = 28;
const DOWN: u32 = 108;
const LEFT: u32 = 0x110;
const SCREENS: [Rect; 2] = [
    Rect {
        x: 0,
        y: 0,
        width: 800,
        height: 600,
    },
    Rect {
        x: 800,
        y: 0,
        width: 800,
        height: 600,
    },
];
const KEYBOARD: DeviceId = DeviceId::from_raw(1);
const MOUSE: DeviceId = DeviceId::from_raw(2);

struct Asked(SessionQuestion, Instant);

impl Asked {
    fn unseen() -> Self {
        let now = Instant::now();
        let hardware = [KEYBOARD, MOUSE].into();
        Self(SessionQuestion::log_out(1, now, hardware), now)
    }

    fn new() -> Self {
        let mut asked = Self::unseen();
        asked.0.presented();
        asked
    }

    fn tap(&mut self, key: u32) {
        self.0.key(KEYBOARD, key, true);
        self.0.key(KEYBOARD, key, false);
    }

    fn button(&mut self, pressed: bool, x: f64, y: f64) {
        self.0
            .button(MOUSE, LEFT, pressed, Some(Point { x, y }), &SCREENS);
    }

    fn answer(&self) -> Option<Choice> {
        self.0.answer(true, self.1)
    }
}

/// The middle of a line, as `LiveSessionNotice` draws it.
fn line(index: usize) -> f64 {
    8.0 + 24.0 * index as f64 + 12.0
}

#[test]
fn cancel_is_chosen_first_and_logging_out_takes_two_keys() {
    let mut asked = Asked::new();
    assert_eq!(asked.0.chosen(), Choice::Cancel);
    asked.tap(ENTER);
    assert_eq!(asked.answer(), Some(Choice::Cancel));
    let mut asked = Asked::new();
    asked.tap(DOWN);
    assert_eq!(asked.answer(), None);
    asked.tap(ENTER);
    assert_eq!(asked.answer(), Some(Choice::Act));
}

#[test]
fn an_answer_waits_until_the_screens_show_what_was_chosen() {
    let mut asked = Asked::new();
    asked.tap(DOWN);
    asked.tap(ENTER);
    assert_eq!(asked.0.answer(false, asked.1), None);
    assert_eq!(asked.0.answer(true, asked.1), Some(Choice::Act));
    // A cancel needs no proof.
    asked.tap(ESCAPE);
    assert_eq!(asked.0.answer(false, asked.1), Some(Choice::Cancel));
}

#[test]
fn what_was_already_down_does_not_count() {
    let mut asked = Asked::new();
    asked.tap(DOWN);
    asked.0.key(KEYBOARD, ENTER, false);
    asked.button(false, 40.0, line(2));
    assert_eq!(asked.answer(), None);
    // Nor does a press from before the question could be seen.
    let mut asked = Asked::unseen();
    asked.0.key(KEYBOARD, ENTER, true);
    asked.button(true, 40.0, line(2));
    asked.0.presented();
    asked.0.key(KEYBOARD, ENTER, false);
    asked.button(false, 40.0, line(2));
    assert_eq!(asked.answer(), None);
    // Escape does, because it can only cancel.
    let mut asked = Asked::unseen();
    asked.tap(ESCAPE);
    assert_eq!(asked.answer(), Some(Choice::Cancel));
}

#[test]
fn a_release_must_come_from_the_device_that_pressed() {
    let mut asked = Asked::new();
    asked.0.key(KEYBOARD, ENTER, true);
    asked.0.key(MOUSE, ENTER, false);
    assert_eq!(asked.answer(), None);
    asked.0.remove_device(KEYBOARD);
    asked.0.key(KEYBOARD, ENTER, false);
    assert_eq!(asked.answer(), None);
}

#[test]
fn a_device_that_a_program_made_can_only_cancel() {
    const MADE: DeviceId = DeviceId::from_raw(3);
    let mut asked = Asked::new();
    for key in [DOWN, ENTER] {
        asked.0.key(MADE, key, true);
        asked.0.key(MADE, key, false);
    }
    for pressed in [true, false] {
        let at = Some(Point {
            x: 40.0,
            y: line(2),
        });
        asked.0.button(MADE, LEFT, pressed, at, &SCREENS);
    }
    assert_eq!((asked.answer(), asked.0.chosen()), (None, Choice::Cancel));
    asked.0.key(MADE, ESCAPE, true);
    asked.0.key(MADE, ESCAPE, false);
    assert_eq!(asked.answer(), Some(Choice::Cancel));
}

#[test]
fn a_click_answers_on_any_screen_and_only_where_it_began() {
    for (index, choice) in [(1, Choice::Cancel), (2, Choice::Act)] {
        for x in [40.0, 840.0] {
            let mut asked = Asked::new();
            asked.button(true, x, line(index));
            assert_eq!(asked.answer(), None);
            asked.button(false, x, line(index));
            assert_eq!(asked.answer(), Some(choice));
        }
    }
    for (from, to) in [(1, 2), (2, 1), (0, 0), (3, 3), (0, 2), (2, 9)] {
        let mut asked = Asked::new();
        asked.button(true, 40.0, line(from));
        asked.button(false, 40.0, line(to));
        assert_eq!(asked.answer(), None, "{from} to {to}");
        // A stray release does not leave the press waiting for another.
        asked.button(false, 40.0, line(from));
        assert_eq!(asked.answer(), None, "{from} to {to}");
    }
}

#[test]
fn silence_cancels_after_thirty_seconds() {
    let asked = Asked::new();
    let almost = asked.1 + ANSWER - Duration::from_millis(1);
    assert_eq!(asked.0.answer(true, almost), None);
    assert_eq!(asked.0.answer(true, asked.1 + ANSWER), Some(Choice::Cancel));
}

#[test]
fn a_late_answer_cannot_beat_the_time_limit() {
    let mut asked = Asked::new();
    asked.tap(DOWN);
    asked.tap(ENTER);
    let late = asked.1 + ANSWER;
    assert_eq!(asked.0.answer(true, late), Some(Choice::Cancel));
}

#[test]
fn the_question_fits_what_session_can_draw() {
    assert!(Asked::new().0.notice().is_some());
}
