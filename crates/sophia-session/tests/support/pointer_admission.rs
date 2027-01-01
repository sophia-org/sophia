//! Control-credit and ack boundaries against the actual Session admission path.
#![cfg(test)]
use super::*;
use sophia_engine::{ContentPointerPolicy, ContentTargetContinuity};
use sophia_protocol::{
    ContentAllocationId, ContentGrant, ContentLogicalRect, ContentOutputId, ContentPixelRect,
};

#[path = "pointer_interruption.rs"]
mod pointer_interruption;

#[cfg(feature = "experimental-output-bindings")]
#[path = "pointer_output_bindings.rs"]
mod pointer_output_bindings;

#[derive(Default)]
struct Peer {
    free: usize,
    held: usize,
    place: bool,
    actions: Vec<(u16, u64)>,
    records: Vec<Message>,
    progress: Progress,
}

impl Output for Peer {
    fn progress(&self) -> Progress {
        self.progress
    }
    fn reserve(&mut self, n: usize, action: bool) -> bool {
        if self.free < n || (action && self.place) {
            return false;
        }
        self.place |= action;
        self.held += n;
        self.free -= n;
        true
    }
    fn release(&mut self, n: usize, action: bool) -> Result<()> {
        if action {
            assert!(std::mem::take(&mut self.place));
        }
        self.held = self.held.checked_sub(n).unwrap();
        self.free += n;
        Ok(())
    }
    fn next_id(&self) -> u64 {
        (self.records.len() + self.actions.len() + 1) as u64
    }
    fn send(&mut self, msg: Message) -> Result<()> {
        self.held = self.held.checked_sub(1).unwrap();
        match msg {
            Message::Hover { .. } => self.progress.hover.sent += 1,
            Message::Drag { .. } => self.progress.drag.sent += 1,
            Message::Steps { .. } => self.progress.steps.sent += 1,
            _ => (),
        }
        self.records.push(msg);
        Ok(())
    }
    fn activate(&mut self, target: &Target, kind: u16) -> Result<()> {
        assert!(std::mem::take(&mut self.place));
        self.held = self.held.checked_sub(2).unwrap();
        self.actions.push((kind, target.presentation_epoch));
        Ok(())
    }
}

fn target(id: u64) -> Target {
    let rect = ContentPixelRect {
        x: 0,
        y: 0,
        width: 128,
        height: 24,
    };
    Target {
        pointer: ContentPointerPolicy {
            hover: true,
            press: true,
            steps_vertical: true,
            drag_x: true,
            drag_axis_steps: 256,
            ..Default::default()
        },
        continuity: ContentTargetContinuity::mint(),
        grant: ContentGrant {
            connection_epoch: 3,
            content_grant_epoch: 1,
        },
        output: ContentOutputId {
            id: 1,
            generation: 1,
        },
        allocation: ContentAllocationId {
            id: 1,
            generation: 1,
        },
        allocation_logical: ContentLogicalRect {
            x: 0,
            y: 0,
            width: 128,
            height: 24,
        },
        allocation_pixel: rect,
        scale_generation: 1,
        candidate_generation: 1,
        presentation_epoch: 1,
        interaction_generation: 1,
        bounds_px: rect,
        target_id: id,
        target_generation: 1,
        action_id: id,
    }
}

fn peer(free: usize) -> Peer {
    Peer {
        free,
        ..Default::default()
    }
}
fn value(x: u16) -> Value {
    Value { x, y: 0 }
}
fn input(event: Option<Event>) -> ContentPointerInput {
    ContentPointerInput {
        disposition: Disposition::Consumed,
        event,
        discard_steps: false,
        hover: Default::default(),
    }
}

fn route(
    state: &mut PointerState,
    peer: &mut Peer,
    scene: &[&Target],
    hover: Option<&Target>,
    event: &ContentPointerInput,
) -> bool {
    state
        .route(
            peer,
            Observation {
                permit_new: true,
                grant: target(99).grant,
                input: event,
                hover,
                external: 8,
                now_usec: 10,
                rate: 60_000,
            },
            scene.iter().copied(),
        )
        .unwrap()
}

#[test]
fn admission_counts_standing_none_separately_and_always_ends() {
    for drag in [true, false] {
        for hover in [true, false] {
            for reported in [0, 1, 2] {
                let mut t = target(1);
                t.pointer.hover = hover;
                t.pointer.drag_x = drag;
                let other = target(2);
                let cost =
                    if drag { 3 } else { 4 } + if hover { 2 + [2, 0, 1][reported] } else { 0 };
                let mut state = PointerState::default();
                let mut q = peer(2);
                if reported != 0 && (hover || reported == 2) {
                    let over = if reported == 1 { &t } else { &other };
                    assert!(q.reserve(2, false));
                    state.current(&mut q, over).unwrap();
                }
                let before = (q.held, q.place, q.records.len());
                let start = drag.then_some(value(11));
                q.free = cost - 1;
                assert!(!state.start(&mut q, &t, start).unwrap());
                assert_eq!((q.held, q.place, q.records.len()), before);
                q.free = cost;
                assert!(state.start(&mut q, &t, start).unwrap());
                assert_eq!(q.free, 0);
                assert_eq!(q.place, !drag);
                state.clear(&mut q, 1).unwrap();
                let mut latest = t.clone();
                latest.presentation_epoch = 3;
                state
                    .finish(
                        &mut q,
                        &latest,
                        Outcome::Inside,
                        drag.then_some(value(40)),
                        8,
                    )
                    .unwrap();
                assert!(matches!(
                    q.records.last(),
                    Some(Message::PressEnd {
                        outcome: 1,
                        reason: 0,
                        ..
                    })
                ));
                if drag {
                    assert!(matches!(
                        q.records[q.records.len() - 2],
                        Message::Drag {
                            x: 40,
                            last: true,
                            ..
                        }
                    ));
                    assert!(q.actions.is_empty());
                } else {
                    assert_eq!(q.actions, [(1, 3)]);
                }
                state.clear(&mut q, 1).unwrap();
                assert_eq!((q.held, q.place), (0, false));
            }
        }
    }
}

#[test]
fn reported_target_disappears_behind_a_waiting_over() {
    let (a, b) = (target(1), target(2));
    let mut state = PointerState::default();
    let mut q = peer(8);
    let motion = input(None);
    route(&mut state, &mut q, &[&a, &b], Some(&a), &motion);
    route(&mut state, &mut q, &[&a, &b], Some(&b), &motion);
    assert_eq!(q.records.len(), 1);
    route(&mut state, &mut q, &[&b], Some(&b), &motion);
    assert_eq!(
        q.records[1],
        Message::Hover {
            over: None,
            reason: 2
        }
    );
    q.progress.hover.acked = 1;
    state.flush(&mut q, 11, 60_000).unwrap();
    assert_eq!(q.records.len(), 2);
    q.progress.hover.acked = 2;
    state.flush(&mut q, 12, 60_000).unwrap();
    assert_eq!(
        q.records[2],
        Message::Hover {
            over: Some(place(&b)),
            reason: 0
        }
    );
    assert_eq!(q.held, 1);
}

#[test]
fn credits_return_without_ack_and_steps_stay_atomic() {
    let t = target(1);
    let mut state = PointerState::default();
    let mut q = peer(2);
    let step = input(Some(Event::Steps {
        target: t.clone(),
        vertical: 12,
        horizontal: 0,
    }));
    for _ in 0..2 {
        route(&mut state, &mut q, &[&t], Some(&t), &step);
    }
    assert_eq!((q.records.len(), q.held), (0, 0));
    q.free += 1;
    state.flush(&mut q, 19, 60_000).unwrap();
    assert!(matches!(
        &q.records[..],
        [
            Message::Hover { over: Some(_), .. },
            Message::Steps { vertical: 16, .. }
        ]
    ));
    assert_eq!(q.held, 1);
}

#[test]
fn wheel_crosses_drag_without_replaying_a_waiting_count() {
    let t = target(1);
    let mut state = PointerState::default();
    let mut q = peer(32);
    state.accumulate(&t, 1, 0);
    state.flush(&mut q, 0, 60_000).unwrap();
    state.accumulate(&t, 2, 0);
    q.progress.drag.sent = 1;
    assert!(!state.start(&mut q, &t, Some(value(5))).unwrap());
    assert_eq!(state.steps.as_ref().unwrap().vertical, 2);
    q.progress.drag.acked = 1;
    assert!(state.start(&mut q, &t, Some(value(5))).unwrap());
    state.flush(&mut q, 1, 60_000).unwrap();
    state.accumulate(&t, 4, 0);
    q.progress.steps.acked = 1;
    state.flush(&mut q, 2, 60_000).unwrap();
    assert!(state.steps.is_none());
    state
        .finish(&mut q, &t, Outcome::Inside, Some(value(13)), 8)
        .unwrap();
    state.accumulate(&t, 3, 0);
    state.flush(&mut q, 3, 60_000).unwrap();
    assert_eq!(q.progress.steps.sent, 2);
    assert!(matches!(
        q.records.last(),
        Some(Message::Steps { vertical: 3, .. })
    ));
}

#[test]
fn latest_value_respects_rate_and_final_ignores_outstanding() {
    let t = target(1);
    let mut state = PointerState::default();
    let mut q = peer(32);
    assert!(state.start(&mut q, &t, Some(value(4))).unwrap());
    state.flush(&mut q, 0, 60_000).unwrap();
    state.press.as_mut().unwrap().pending = Some(value(19));
    state.flush(&mut q, 20_000, 60_000).unwrap();
    assert_eq!(q.progress.drag.sent, 1);
    q.progress.drag.acked = 1;
    state.press.as_mut().unwrap().pending = Some(value(36));
    state.flush(&mut q, 20_001, 60_000).unwrap();
    state.press.as_mut().unwrap().pending = Some(value(44));
    q.progress.drag.acked = 2;
    state.flush(&mut q, 20_002, 60_000).unwrap();
    assert_eq!(q.progress.drag.sent, 2);
    assert!(matches!(
        q.records.last(),
        Some(Message::Drag { x: 36, .. })
    ));
    q.free = 0;
    state.clear(&mut q, 8).unwrap();
    state
        .finish(
            &mut q,
            &t,
            Outcome::Cancelled(Cause::Interrupted),
            Some(value(44)),
            8,
        )
        .unwrap();
    assert!(matches!(
        q.records[q.records.len() - 2],
        Message::Drag {
            last: true,
            x: 44,
            ..
        }
    ));
    assert!(matches!(
        q.records.last(),
        Some(Message::PressEnd {
            outcome: 3,
            reason: 8,
            ..
        })
    ));
    assert_eq!((q.held, q.place), (0, false));
}

#[test]
fn engine_slider_and_held_button_use_one_ordered_stream() {
    use sophia_engine::{
        ContentCaptureState, PresentedContentBinding, PresentedContentTransform,
        resolve_content_pointer_input,
    };
    use sophia_protocol::{DeviceId, InputEventKind as Kind, Point, Rect, SeatId};
    let mut track = target(1);
    track.allocation_pixel.width = 160;
    track.allocation_logical.width = 160;
    let mut button = target(2);
    button.allocation_logical = track.allocation_logical;
    button.allocation_pixel = track.allocation_pixel;
    button.bounds_px.x = 128;
    button.bounds_px.width = 32;
    button.pointer = ContentPointerPolicy {
        hover: true,
        press: true,
        ..Default::default()
    };
    let binding = PresentedContentBinding {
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
    };
    let mut engine = ContentCaptureState::default();
    let mut state = PointerState::default();
    let mut q = peer(64);
    let seat = SeatId::from_raw(1);
    let wheel = Kind::PointerAxis {
        vertical_v120: 120,
        horizontal_v120: 0,
    };
    let down = Kind::PointerButton {
        button: 0x110,
        pressed: true,
    };
    let up = Kind::PointerButton {
        button: 0x110,
        pressed: false,
    };
    for (now_ms, x, packet) in [
        (0, 5., wheel),
        (0, 5., down),
        (10, 50., wheel),
        (20, 100., Kind::PointerMotion),
        (20, 100., up),
        (20, 140., Kind::PointerMotion),
        (20, 140., down),
        (520, 140., up),
    ] {
        let input = resolve_content_pointer_input(
            &mut engine,
            seat,
            DeviceId::from_raw(2),
            packet,
            Some(Point { x, y: 10. }),
            std::slice::from_ref(&binding),
            None,
            false,
        );
        let obs = Observation {
            permit_new: true,
            grant: binding.grant,
            input: &input,
            hover: engine.content_hover(seat),
            external: 5,
            now_usec: now_ms * 1000,
            rate: 60_000,
        };
        assert!(state.route(&mut q, obs, binding.targets.iter()).unwrap());
        q.progress.hover.acked = q.progress.hover.sent;
        q.progress.drag.acked = q.progress.drag.sent;
        // The previous wheel acknowledgement deliberately crosses the press.
        if packet == down {
            q.progress.steps.acked = q.progress.steps.sent;
        }
    }
    assert!(
        matches!(
            q.records.as_slice(),
            [
                Message::Hover {
                    over: Some(Place { target_id: 1, .. }),
                    ..
                },
                Message::Steps {
                    vertical: 1,
                    horizontal: 0,
                    ..
                },
                Message::Press { press_id: 3, .. },
                Message::Drag {
                    press_id: 3,
                    x: 10,
                    last: false,
                    ..
                },
                Message::Drag {
                    press_id: 3,
                    x: 200,
                    last: false,
                    ..
                },
                Message::Drag {
                    press_id: 3,
                    x: 200,
                    last: true,
                    ..
                },
                Message::PressEnd {
                    press_id: 3,
                    outcome: 1,
                    ..
                },
                Message::Hover {
                    over: Some(Place { target_id: 2, .. }),
                    ..
                },
                Message::Press { press_id: 9, .. },
                Message::PressEnd {
                    press_id: 9,
                    outcome: 1,
                    ..
                },
            ]
        ),
        "{:?}",
        q.records
    );
    assert_eq!(q.actions, [(1, 1)]);
    assert_eq!((q.held, q.place), (1, false));
}

#[test]
fn hover_backlog_never_blocks_a_press_without_hover() {
    let mut t = target(1);
    let mut q = peer(20);
    let mut state = PointerState::default();
    assert!(q.reserve(2, false));
    state.current(&mut q, &t).unwrap();
    q.progress.hover.sent = 3;
    assert!(!state.start(&mut q, &t, Some(value(5))).unwrap());
    t.pointer.hover = false;
    t.pointer.drag_x = false;
    assert!(state.start(&mut q, &t, None).unwrap());
    assert!(matches!(
        &q.records[..],
        [
            Message::Hover { over: Some(_), .. },
            Message::Hover { over: None, .. },
            Message::Press { .. }
        ]
    ));
    state.finish(&mut q, &t, Outcome::Outside, None, 8).unwrap();
    assert_eq!((q.held, q.place), (0, false));
    assert!(q.actions.is_empty());
}

#[test]
fn no_press_activation_and_secondary_are_all_or_nothing() {
    for secondary in [true, false] {
        let mut t = target(1);
        t.pointer.drag_x = false;
        t.pointer.press = secondary;
        let mut q = peer(3);
        let mut state = PointerState::default();
        let mut click = input(secondary.then(|| Event::Secondary(t.clone())));
        if !secondary {
            click.disposition = Disposition::Activated(t.clone());
        }
        assert!(!route(&mut state, &mut q, &[&t], Some(&t), &click));
        assert!(q.records.is_empty() && q.actions.is_empty());
        q.free += 1;
        assert!(route(&mut state, &mut q, &[&t], Some(&t), &click));
        assert_eq!(q.actions, [(if secondary { 4 } else { 1 }, 1)]);
        assert_eq!(q.records.len(), 1);
        assert_eq!((q.held, q.place), (1, false));
    }
}

#[test]
fn waiting_steps_follow_a_continuing_target_to_its_latest_presentation() {
    let mut t = target(1);
    let mut q = peer(16);
    let mut state = PointerState::default();
    let step = input(Some(Event::Steps {
        target: t.clone(),
        vertical: 1,
        horizontal: 0,
    }));
    for _ in 0..2 {
        assert!(route(&mut state, &mut q, &[&t], Some(&t), &step));
    }
    assert_eq!(q.progress.steps.sent, 1);
    t.presentation_epoch = 3;
    t.candidate_generation = 2;
    route(&mut state, &mut q, &[&t], Some(&t), &input(None));
    q.progress.steps.acked = 1;
    state.flush(&mut q, 99, 60_000).unwrap();
    assert_eq!(
        q.records.last(),
        Some(&Message::Steps {
            place: place(&t),
            vertical: 1,
            horizontal: 0
        })
    );
    assert_eq!(q.progress.hover.sent, 1);
}

#[test]
fn a_wheel_count_never_survives_removal_of_its_device() {
    use sophia_engine::{
        ContentCaptureState, PresentedContentBinding, PresentedContentTransform,
        resolve_content_pointer_input,
    };
    use sophia_protocol::{DeviceId, InputEventKind as Kind, Point, Rect, SeatId};
    let t = target(1);
    let binding = PresentedContentBinding {
        grant: t.grant,
        output: t.output,
        candidate_generation: 1,
        presentation_epoch: 1,
        interaction_generation: 1,
        transform: PresentedContentTransform {
            viewport: Rect {
                x: 0,
                y: 0,
                width: 256,
                height: 24,
            },
            layout_generation: 1,
        },
        authority_current: true,
        targets: vec![t.clone()],
        popouts: vec![],
        allocations: vec![(t.allocation, t.allocation_logical, t.allocation_pixel)],
    };
    let seat = SeatId::from_raw(1);
    let device = DeviceId::from_raw(1);
    let other = DeviceId::from_raw(2);
    let mut engine = ContentCaptureState::default();
    let mut state = PointerState::default();
    let mut q = peer(32);
    for _ in 0..2 {
        let wheel = resolve_content_pointer_input(
            &mut engine,
            seat,
            device,
            Kind::PointerAxis {
                vertical_v120: 120,
                horizontal_v120: 0,
            },
            Some(Point { x: 10., y: 10. }),
            std::slice::from_ref(&binding),
            None,
            false,
        );
        route(
            &mut state,
            &mut q,
            &[&t],
            engine.content_hover(seat),
            &wheel,
        );
    }
    assert!(state.steps.is_some());
    assert!(engine.departing_pointer_input(seat, other).is_none());
    let change = engine.departing_pointer_input(seat, device).unwrap();
    assert!(change.discard_steps);
    route(
        &mut state,
        &mut q,
        &[&t],
        engine.content_hover(seat),
        &change,
    );
    engine.remove_device(device);
    // A later presentation still sees the cursor's old desktop position.
    // Only fresh physical input can establish hover after device loss.
    let still = engine.refresh_content_pointer(
        seat,
        Some(Point { x: 10., y: 10. }),
        std::slice::from_ref(&binding),
        None,
    );
    assert!(still.hover.over.is_none());
    assert!(engine.content_hover(seat).is_none());
    let restored = resolve_content_pointer_input(
        &mut engine,
        seat,
        other,
        Kind::PointerMotion,
        Some(Point { x: 10., y: 10. }),
        std::slice::from_ref(&binding),
        None,
        false,
    );
    assert_eq!(restored.hover.over.as_ref(), Some(&t));
    let movement = resolve_content_pointer_input(
        &mut engine,
        seat,
        other,
        Kind::PointerMotion,
        Some(Point { x: 160., y: 10. }),
        std::slice::from_ref(&binding),
        None,
        false,
    );
    route(
        &mut state,
        &mut q,
        &[&t],
        engine.content_hover(seat),
        &movement,
    );
    q.progress.steps.acked = 1;
    q.progress.hover.acked = q.progress.hover.sent;
    state.flush(&mut q, 30, 60_000).unwrap();
    assert_eq!(q.progress.steps.sent, 1);
    assert_eq!(q.held, 0);
}

#[test]
fn refusing_a_stale_press_still_settles_the_previous_hover_and_count() {
    let t = target(1);
    let gone = target(2);
    let mut state = PointerState::default();
    let mut q = peer(8);
    assert!(q.reserve(2, false));
    state.current(&mut q, &t).unwrap();
    state.accumulate(&t, 1, 0);
    let mut request = input(Some(Event::Press {
        target: gone,
        drag: Some(value(21)),
    }));
    request.discard_steps = true;
    request.hover.clear = Some((t.grant, Cause::Left));
    let obs = Observation {
        grant: t.grant,
        input: &request,
        permit_new: false,
        hover: None,
        external: 5,
        now_usec: 20,
        rate: 60_000,
    };
    assert!(!state.route(&mut q, obs, std::iter::once(&t)).unwrap());
    assert!(state.press.is_none() && state.steps.is_none());
    assert_eq!(q.held, 0);
    assert_eq!(
        q.records.last(),
        Some(&Message::Hover {
            over: None,
            reason: 1
        })
    );
}

#[path = "pointer_flood_admission.rs"]
mod pointer_flood_admission;
