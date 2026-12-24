use sophia_engine::{TOUCH_DRAG_THRESHOLD, TouchPointer, TouchPointerStep as Step};
use sophia_protocol::{DeviceId, Point};

const PANEL: DeviceId = DeviceId::from_raw(7);

fn at(x: f64, y: f64) -> Point {
    Point { x, y }
}

fn landed() -> TouchPointer {
    let mut touch = TouchPointer::default();
    assert_eq!(
        touch.down(PANEL, 1, at(100.0, 100.0)),
        Step::Place(at(100.0, 100.0))
    );
    touch
}

#[test]
fn a_contact_that_lifts_within_the_threshold_is_a_tap_where_it_landed() {
    // Below, and exactly at, the threshold: still a tap. The distance is
    // Euclidean, so (6, 5) is inside though 6 + 5 is not.
    for to in [
        at(107.9, 100.0),
        at(100.0, 100.0 + TOUCH_DRAG_THRESHOLD),
        at(106.0, 105.0),
    ] {
        let mut touch = landed();
        assert_eq!(touch.motion(PANEL, 1, to), Step::None, "{to:?}");
        assert_eq!(touch.up(PANEL, 1), Step::Tap(at(100.0, 100.0)));
        assert_eq!(touch, TouchPointer::default());
    }
}

#[test]
fn leaving_the_threshold_starts_a_drag_from_where_the_contact_landed() {
    let mut touch = landed();
    assert_eq!(touch.motion(PANEL, 1, at(104.0, 100.0)), Step::None);
    // (6, 6) is 8.49 away: outside, though neither axis alone is.
    assert_eq!(
        touch.motion(PANEL, 1, at(106.0, 106.0)),
        Step::BeginDrag {
            from: at(100.0, 100.0),
            to: at(106.0, 106.0)
        }
    );
    // Coming back inside does not turn the drag back into a tap.
    assert_eq!(
        touch.motion(PANEL, 1, at(100.0, 100.0)),
        Step::Drag(at(100.0, 100.0))
    );
    assert_eq!(
        touch.motion(PANEL, 1, at(150.0, 90.0)),
        Step::Drag(at(150.0, 90.0))
    );
    assert_eq!(touch.up(PANEL, 1), Step::EndDrag(at(150.0, 90.0)));
    assert_eq!(touch, TouchPointer::default());
}

#[test]
fn a_cancel_before_a_press_sends_nothing_and_a_cancelled_drag_is_released() {
    let mut touch = landed();
    assert_eq!(touch.motion(PANEL, 1, at(103.0, 100.0)), Step::None);
    assert_eq!(touch.cancel(PANEL, 1), Step::None);
    // Nothing is left to lift.
    assert_eq!(touch.up(PANEL, 1), Step::None);

    let mut touch = landed();
    touch.motion(PANEL, 1, at(120.0, 100.0));
    assert_eq!(touch.cancel(PANEL, 1), Step::EndDrag(at(120.0, 100.0)));
    assert_eq!(touch, TouchPointer::default());
}

#[test]
fn only_the_first_contact_counts_and_a_held_one_is_never_promoted() {
    let mut touch = landed();
    // A second finger, and the same slot on another device, are ignored.
    assert_eq!(touch.down(PANEL, 2, at(300.0, 300.0)), Step::None);
    assert_eq!(touch.motion(PANEL, 2, at(400.0, 300.0)), Step::None);
    assert_eq!(
        touch.motion(DeviceId::from_raw(8), 1, at(400.0, 300.0)),
        Step::None
    );
    assert_eq!(touch.cancel(PANEL, 2), Step::None);
    assert_eq!(touch.up(DeviceId::from_raw(8), 1), Step::None);
    assert_eq!(touch.up(PANEL, 1), Step::Tap(at(100.0, 100.0)));

    // A finger still down when the first lifted stays ignored until it lifts.
    let mut touch = landed();
    touch.down(PANEL, 2, at(300.0, 300.0));
    touch.up(PANEL, 1);
    assert_eq!(touch.motion(PANEL, 2, at(400.0, 300.0)), Step::None);
    assert_eq!(touch.up(PANEL, 2), Step::None);
    // A fresh contact is a fresh start, even with a reused slot.
    assert_eq!(
        touch.down(PANEL, 2, at(10.0, 10.0)),
        Step::Place(at(10.0, 10.0))
    );
}

#[test]
fn forgetting_sends_nothing_and_says_whether_a_drag_was_in_progress() {
    let mut touch = landed();
    assert!(!touch.forget(Some(DeviceId::from_raw(8))), "another device");
    assert!(
        !touch.forget(Some(PANEL)),
        "a tap still deciding owes nothing"
    );
    assert_eq!(touch.up(PANEL, 1), Step::None);

    let mut touch = landed();
    touch.motion(PANEL, 1, at(120.0, 100.0));
    assert!(touch.forget(None));
    assert_eq!(touch, TouchPointer::default());
}
