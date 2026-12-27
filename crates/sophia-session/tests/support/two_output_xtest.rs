//! XTEST pointer selection with two outputs side by side (t401).
//!
//! Scripted motion, clicks and drags against the scene the injector asks for
//! its target. What it answers is what the injector submits.
use super::*;
use crate::live_session::x_frontend::xtest::LiveXTestPointerScene;

/// On output 1, 120 wide at x 20..140, so 40 of it lie over output 2.
const WIDE: SurfaceId = SurfaceId::new(201, 1);
/// On output 2, filling it at x 100..200.
const BESIDE: SurfaceId = SurfaceId::new(202, 1);
/// On output 1 at x 0..20. The plan names it unless a script says otherwise.
const FOCUSED: SurfaceId = SurfaceId::new(203, 1);

/// Of every window here, and of the injector.
const NAMESPACE: sophia_protocol::NamespaceId = sophia_protocol::NamespaceId::from_raw(4);

/// The planned position. No hit can produce it, so an answer carrying it is
/// the focus fallback even when the focused window is also under the point.
const PLANNED: Point = Point { x: -1.0, y: -1.0 };

#[derive(Clone, Copy, Debug, PartialEq)]
enum Answer {
    /// The surface presented under the point, and x within it.
    Hit(SurfaceId, f64),
    /// Nothing was hit, so the plan stands: this surface has the focus.
    Fallback(SurfaceId),
}

/// A 100-wide output at `x`.
fn at(x: i32) -> Rect {
    Rect {
        x,
        y: 0,
        width: 100,
        height: 100,
    }
}

struct Script {
    scene: LiveXTestPointerScene,
    outputs: Vec<(OutputId, Rect)>,
    /// What output 1 and output 2 present.
    heads: [sophia_backend_live::LivePresentedInputProjection; 2],
    beside: LayerSnapshot,
    focus: SurfaceId,
}

impl Script {
    /// Output 1 presents the wide and the focused window. Output 2 has
    /// presented an empty frame.
    fn new() -> Self {
        let mut layout = PersistentLiveLayout::default();
        let mut wide = add_surface(&mut layout, WIDE, admission(1, 4), 20);
        wide.geometry.width = 120;
        wide.source_size.width = 120;
        // Above its neighbour, so stacking cannot stand in for the output.
        wide.stack_rank = 300;
        let mut focused = add_surface(&mut layout, FOCUSED, admission(3, 4), 0);
        focused.geometry.width = 20;
        focused.source_size.width = 20;
        let beside = add_surface(&mut layout, BESIDE, admission(2, 4), 100);
        let mut second = projection(Vec::new());
        second.output = OutputId::from_raw(2);
        second.epoch = 9;
        let script = Self {
            scene: LiveXTestPointerScene::default(),
            outputs: vec![(OutputId::from_raw(1), at(0)), (second.output, at(100))],
            heads: [projection(vec![wide, focused]), second],
            beside,
            focus: FOCUSED,
        };
        script.publish();
        script
    }

    /// The owner loop's own call, made on every pass.
    fn publish(&self) {
        self.scene.publish(&self.outputs, &self.heads);
    }

    /// A flip on output 2 alone, presenting `layers`.
    fn flip_second(&mut self, layers: Vec<LayerSnapshot>) {
        self.heads[1].layers = layers;
        self.heads[1].epoch += 1;
        self.publish();
    }

    fn answer(&self, (surface, local): (SurfaceId, Point)) -> Answer {
        if local == PLANNED {
            assert_eq!(surface, self.focus, "only the plan carries this position");
            Answer::Fallback(surface)
        } else {
            assert_eq!(local.y, 10.0);
            Answer::Hit(surface, local.x)
        }
    }

    fn motion(&self, x: f64) -> Answer {
        let (seat, device) = (SeatId::from_raw(1), DeviceId::from_raw(9));
        let global = Point { x, y: 10.0 };
        self.answer(
            self.scene
                .route_motion(seat, device, NAMESPACE, self.focus, global, PLANNED),
        )
    }

    fn button(&self, x: f64, pressed: bool) -> Answer {
        let (seat, device) = (SeatId::from_raw(1), DeviceId::from_raw(9));
        let global = Point { x, y: 10.0 };
        self.answer(self.scene.route_button(
            seat, device, NAMESPACE, self.focus, 1, pressed, global, PLANNED,
        ))
    }

    /// Where a pointer at `x` goes. A click there must agree with motion.
    fn point_at(&self, x: f64) -> Answer {
        let answer = self.motion(x);
        assert_eq!(self.button(x, true), answer, "press at {x}");
        self.button(x, false);
        answer
    }
}

/// Unchanged by t401: on its own output a window is hit up to the last column,
/// and the focused window under the point is a hit, not the fallback.
#[test]
fn a_synthetic_pointer_hits_the_windows_of_the_first_output() {
    let script = Script::new();
    assert_eq!(script.point_at(10.0), Answer::Hit(FOCUSED, 10.0));
    assert_eq!(script.point_at(20.0), Answer::Hit(WIDE, 0.0));
    assert_eq!(script.point_at(99.0), Answer::Hit(WIDE, 79.0));
}

/// Output 2 does not show the overhang, so a point there hits nothing and the
/// plan stands. When the overhanging window itself has the focus it is still
/// named, by the fallback and at the planned position: a known limit, kept.
#[test]
fn a_synthetic_pointer_misses_an_overhang_its_output_does_not_present() {
    // Epoch zero: output 2 has not presented a frame at all.
    for epoch in [0, 9] {
        for focus in [FOCUSED, WIDE] {
            let mut script = Script::new();
            script.heads[1].epoch = epoch;
            script.focus = focus;
            script.publish();
            for x in [100.0, 139.0, 199.0] {
                assert_eq!(
                    script.point_at(x),
                    Answer::Fallback(focus),
                    "x={x} epoch={epoch}"
                );
            }
        }
    }
}

/// A window on output 2 is hit there, under the overhang's rectangle and
/// beyond it. Only output 2 flips, first to present it and then to move it.
#[test]
fn a_synthetic_pointer_follows_what_the_second_output_presents() {
    let mut script = Script::new();
    script.flip_second(vec![script.beside.clone()]);
    assert_eq!(script.point_at(100.0), Answer::Hit(BESIDE, 0.0));
    assert_eq!(script.point_at(199.0), Answer::Hit(BESIDE, 99.0));

    let mut moved = script.beside.clone();
    moved.geometry.x = 150;
    script.flip_second(vec![moved]);
    assert_eq!(script.point_at(149.0), Answer::Fallback(FOCUSED));
    assert_eq!(script.point_at(199.0), Answer::Hit(BESIDE, 49.0));
}

/// Unchanged by t401: a flip on output 1 alone is seen on the next event.
#[test]
fn a_synthetic_pointer_follows_what_the_first_output_presents() {
    let mut script = Script::new();
    script.heads[0].layers.remove(0);
    script.heads[0].epoch += 1;
    script.publish();
    assert_eq!(script.point_at(50.0), Answer::Fallback(FOCUSED));
    assert_eq!(script.point_at(10.0), Answer::Hit(FOCUSED, 10.0));
}

/// Unchanged by t401: a synthetic press holds its window across outputs until
/// the button comes up. A physical press is released at its output's edge.
#[test]
fn a_synthetic_drag_onto_the_second_output_stays_with_its_window() {
    let mut script = Script::new();
    script.flip_second(vec![script.beside.clone()]);
    assert_eq!(script.button(50.0, true), Answer::Hit(WIDE, 30.0));
    assert_eq!(script.motion(150.0), Answer::Hit(WIDE, 130.0));
    assert_eq!(script.button(150.0, false), Answer::Hit(WIDE, 130.0));
}

/// The topology moves under unchanged epochs: the outputs trade places, one
/// goes, and it returns.
#[test]
fn a_synthetic_pointer_follows_the_topology_without_an_epoch_change() {
    let mut script = Script::new();
    script.flip_second(vec![script.beside.clone()]);
    let both = script.outputs.clone();
    assert_eq!(script.point_at(120.0), Answer::Hit(BESIDE, 20.0));

    // Output 1 now shows x 100..200, where only the wide window reaches.
    script.outputs = vec![(both[1].0, at(0)), (both[0].0, at(100))];
    script.publish();
    assert_eq!(script.point_at(120.0), Answer::Hit(WIDE, 100.0));
    assert_eq!(script.point_at(50.0), Answer::Fallback(FOCUSED));

    // Output 2 is gone, though its projection is still offered.
    script.outputs = vec![both[0]];
    script.publish();
    assert_eq!(script.point_at(120.0), Answer::Fallback(FOCUSED));
    assert_eq!(script.point_at(50.0), Answer::Hit(WIDE, 30.0));

    script.outputs = both;
    script.publish();
    assert_eq!(script.point_at(120.0), Answer::Hit(BESIDE, 20.0));
}

/// A pass copies nothing unless an output's epoch moved, then only that
/// output's layers. An output that leaves takes its copy with it.
#[test]
fn publishing_copies_only_the_output_that_changed_and_keeps_no_other() {
    let mut script = Script::new();
    script.flip_second(vec![script.beside.clone()]);
    let copy = |script: &Script, x| script.scene.layers_at(Point { x, y: 10.0 });
    let (first, second) = (copy(&script, 50.0), copy(&script, 150.0));

    script.publish();
    // Taller, in place: bounds alone need no copy.
    script.outputs[1].1.height = 200;
    script.publish();
    assert!(std::sync::Arc::ptr_eq(&first, &copy(&script, 50.0)));
    assert!(std::sync::Arc::ptr_eq(&second, &copy(&script, 150.0)));

    script.flip_second(vec![script.beside.clone()]);
    assert!(std::sync::Arc::ptr_eq(&first, &copy(&script, 50.0)));
    assert!(!std::sync::Arc::ptr_eq(&second, &copy(&script, 150.0)));

    let replaced = std::sync::Arc::downgrade(&second);
    drop(second);
    assert!(replaced.upgrade().is_none(), "a replaced copy is not kept");
    let removed = std::sync::Arc::downgrade(&copy(&script, 150.0));
    script.outputs.truncate(1);
    script.publish();
    assert!(
        removed.upgrade().is_none(),
        "a removed output keeps no copy"
    );
}
