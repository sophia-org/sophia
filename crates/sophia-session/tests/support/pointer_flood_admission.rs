//! Motion and wheel far faster than the client answers. Credits never run out
//! here, so only Session's own rules limit what is sent.
use super::*;

const MOTIONS: u16 = 10_000;

#[test]
fn a_flood_sends_one_record_of_each_kind_until_it_is_acknowledged_then_the_newest() {
    let (a, b) = (target(1), target(2));
    let over = |t| Message::Hover {
        over: Some(place(t)),
        reason: 0,
    };
    let steps = |t, vertical| Message::Steps {
        place: place(t),
        vertical,
        horizontal: 0,
    };
    let wheel = |t: &Target| Event::Steps {
        target: t.clone(),
        vertical: 1,
        horizontal: 0,
    };
    let mut state = PointerState::default();
    let mut q = peer(4 * usize::from(MOTIONS));
    // Each input is one millisecond after the last, so no drag waits long
    // for its rate.
    let mut now_usec = 0;
    let mut send = |state: &mut PointerState, q: &mut Peer, over: &Target, event| {
        now_usec += 1_000;
        let obs = Observation {
            permit_new: true,
            grant: over.grant,
            input: &input(Some(event)),
            hover: Some(over),
            external: 8,
            now_usec,
            rate: 60_000,
        };
        assert!(state.route(q, obs, [&a, &b].into_iter()).unwrap());
    };

    // The pointer crosses between two targets while the wheel turns.
    for n in 0..MOTIONS {
        let t = if n / 100 % 2 == 0 { &a } else { &b };
        send(&mut state, &mut q, t, wheel(t));
    }
    let mut expected = vec![over(&a), steps(&a, 1)];
    assert_eq!((&q.records, q.held), (&expected, 1));
    q.progress.hover.acked = 1;
    q.progress.steps.acked = 1;
    state.flush(&mut q, 0, 60_000).unwrap();
    // The last hundred wheel steps were all on `b`, and a count stops at 16.
    expected.extend([over(&b), steps(&b, 16)]);
    assert_eq!((&q.records, q.held), (&expected, 1));

    // Nothing more is acknowledged while `b` is dragged.
    let press = Event::Press {
        target: b.clone(),
        drag: Some(value(0)),
    };
    send(&mut state, &mut q, &b, press);
    let drag = |x, last| Message::Drag {
        press_id: 5,
        x,
        y: 0,
        last,
    };
    expected.extend([
        Message::Press {
            place: place(&b),
            press_id: 5,
        },
        drag(0, false),
    ]);
    let held = q.held;
    for n in 0..MOTIONS {
        send(&mut state, &mut q, &b, Event::Drag(value(n % 257)));
        send(&mut state, &mut q, &b, wheel(&b));
    }
    assert_eq!((&q.records, q.held), (&expected, held));
    q.progress.drag.acked = 1;
    state.flush(&mut q, u64::MAX, 60_000).unwrap();
    let newest = (MOTIONS - 1) % 257;
    expected.push(drag(newest.into(), false));
    assert_eq!(q.records, expected);

    let end = Event::End {
        target: b.clone(),
        outcome: Outcome::Inside,
        drag: Some(value(newest)),
    };
    send(&mut state, &mut q, &b, end);
    expected.extend([
        drag(newest.into(), true),
        Message::PressEnd {
            press_id: 5,
            outcome: 1,
            reason: 0,
        },
    ]);
    assert_eq!((&q.records, q.held), (&expected, 1));
}
