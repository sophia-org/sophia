use sophia_engine::{
    ContentCaptureState, ContentPointerDisposition as Outcome, OpenedPopouts,
    PresentedContentBinding, PresentedContentTarget, PresentedContentTransform,
    reconcile_content_continuity, resolve_content_pointer_stack,
};
use sophia_protocol::{
    ContentAllocationId, ContentGrant, ContentLogicalRect, ContentOutputId, ContentPixelRect,
    DeviceId, InputEventKind, Point, Rect, SeatId,
};

fn component(epoch: u64, x: i32) -> PresentedContentBinding {
    let grant = ContentGrant {
        connection_epoch: epoch,
        content_grant_epoch: epoch,
    };
    let output = ContentOutputId {
        id: 1,
        generation: 1,
    };
    let allocation = ContentAllocationId {
        id: 1,
        generation: 1,
    };
    let logical = ContentLogicalRect {
        x,
        y: 0,
        width: 100,
        height: 40,
    };
    let pixel = ContentPixelRect {
        x: 0,
        y: 0,
        width: 200,
        height: 80,
    };
    let mut binding = PresentedContentBinding {
        grant,
        output,
        candidate_generation: 1,
        presentation_epoch: 1,
        interaction_generation: 1,
        transform: PresentedContentTransform {
            viewport: Rect {
                x: -500,
                y: 80,
                width: 500,
                height: 300,
            },
            layout_generation: 1,
        },
        authority_current: true,
        targets: vec![PresentedContentTarget {
            pointer: Default::default(),
            continuity: None,
            scale_generation: 1,
            grant,
            output,
            candidate_generation: 1,
            presentation_epoch: 1,
            interaction_generation: 1,
            allocation,
            allocation_logical: logical,
            allocation_pixel: pixel,
            target_id: 1,
            target_generation: 1,
            action_id: 1,
            bounds_px: pixel,
        }],
        popouts: Vec::new(),
        allocations: vec![(allocation, logical, pixel)],
    };
    reconcile_content_continuity(None, &mut binding);
    binding
}

fn pointer(
    state: &mut ContentCaptureState,
    stack: &[PresentedContentBinding],
    x: f64,
    pressed: bool,
) -> Outcome {
    resolve_content_pointer_stack(
        state,
        SeatId::from_raw(1),
        DeviceId::from_raw(1),
        InputEventKind::PointerButton {
            button: 0x110,
            pressed,
        },
        Some(Point {
            x: x - 500.0,
            y: 90.0,
        }),
        stack,
        None,
        false,
    )
}

#[test]
fn outside_popout_press_is_consumed_and_its_release_survives_withdrawal() {
    let mut binding = component(1, 0);
    binding.popouts.push(sophia_engine::PresentedContentPopout {
        allocation: binding.allocations[0].0,
        parent: ContentAllocationId {
            id: 9,
            generation: 1,
        },
        surface_index: 1,
    });
    let mut state = ContentCaptureState::default();
    let outcome = pointer(&mut state, &[binding.clone()], 150.0, true);
    assert_eq!(
        outcome,
        Outcome::OutsideDismiss(sophia_engine::PresentedContentDismissal {
            grant: binding.grant,
            output: binding.output,
            candidate_generation: binding.candidate_generation,
            presentation_epoch: binding.presentation_epoch,
            interaction_generation: binding.interaction_generation,
            allocation: binding.allocations[0].0,
        })
    );
    assert_eq!(pointer(&mut state, &[], 150.0, false), Outcome::Consumed);
    assert_eq!(pointer(&mut state, &[], 150.0, true), Outcome::Pass);
}

#[test]
fn a_revoked_or_unpresented_popout_cannot_issue_a_dismissal() {
    for (authority_current, presentation_epoch) in [(false, 1), (true, 0)] {
        let mut binding = component(1, 0);
        binding.popouts.push(sophia_engine::PresentedContentPopout {
            allocation: binding.allocations[0].0,
            parent: ContentAllocationId {
                id: 9,
                generation: 1,
            },
            surface_index: 1,
        });
        binding.authority_current = authority_current;
        binding.presentation_epoch = presentation_epoch;
        let mut state = ContentCaptureState::default();
        assert_eq!(
            pointer(&mut state, &[binding], 150.0, true),
            Outcome::Consumed
        );
        assert_eq!(pointer(&mut state, &[], 150.0, false), Outcome::Consumed);
    }
}

#[test]
fn outside_press_dismisses_the_top_popout_without_activating_a_lower_component() {
    let lower = component(1, 100);
    let mut upper = component(2, 0);
    upper.popouts.push(sophia_engine::PresentedContentPopout {
        allocation: upper.allocations[0].0,
        parent: ContentAllocationId {
            id: 9,
            generation: 1,
        },
        surface_index: 1,
    });
    let grant = upper.grant;
    let mut state = ContentCaptureState::default();
    assert!(
        matches!(pointer(&mut state, &[lower.clone(), upper], 150.0, true),
        Outcome::OutsideDismiss(dismissal) if dismissal.grant == grant)
    );
    assert_eq!(
        pointer(&mut state, &[lower], 150.0, false),
        Outcome::Consumed
    );
}

#[test]
fn a_press_on_a_component_above_a_popout_dismisses_it_and_activates_nothing() {
    let mut bar = component(1, 0);
    bar.popouts.push(sophia_engine::PresentedContentPopout {
        allocation: bar.allocations[0].0,
        parent: ContentAllocationId {
            id: 9,
            generation: 1,
        },
        surface_index: 1,
    });
    let grant = bar.grant;
    let stack = [bar, component(2, 200)];
    let mut state = ContentCaptureState::default();
    let press = pointer(&mut state, &stack, 250.0, true);
    assert!(
        matches!(&press, Outcome::OutsideDismiss(dismissal) if dismissal.grant == grant),
        "{press:?}"
    );
    assert_eq!(
        pointer(&mut state, &stack[1..], 250.0, false),
        Outcome::Consumed
    );
}

#[test]
fn a_component_drawn_over_a_popout_is_outside_it() {
    let mut bar = component(1, 0);
    bar.popouts.push(sophia_engine::PresentedContentPopout {
        allocation: bar.allocations[0].0,
        parent: ContentAllocationId {
            id: 9,
            generation: 1,
        },
        surface_index: 1,
    });
    let stack = [bar, component(2, 50)];
    let press = |x| pointer(&mut ContentCaptureState::default(), &stack, x, true);
    assert_eq!(press(20.0), Outcome::Captured);
    assert!(matches!(press(75.0), Outcome::OutsideDismiss(_)));
}

/// A bar over 0..100 with its own target, and its popout over 100..200.
fn bar_with_popout() -> PresentedContentBinding {
    let mut bar = component(1, 0);
    let popout = ContentAllocationId {
        id: 2,
        generation: 1,
    };
    let (parent, mut logical, pixel) = bar.allocations[0];
    logical.x = 100;
    bar.allocations.push((popout, logical, pixel));
    bar.popouts.push(sophia_engine::PresentedContentPopout {
        allocation: popout,
        parent,
        surface_index: 1,
    });
    bar
}

#[test]
fn a_stale_layer_that_misses_the_popout_cannot_dismiss_it() {
    let mut stale = component(2, 300);
    stale.authority_current = false;
    let stack = [bar_with_popout(), stale];
    let mut state = ContentCaptureState::default();
    assert_eq!(pointer(&mut state, &stack, 140.0, true), Outcome::Consumed);
    assert_eq!(pointer(&mut state, &[], 140.0, false), Outcome::Consumed);
}

#[test]
fn a_popout_only_takes_the_outside_press_and_its_release_on_empty_space() {
    let stack = [bar_with_popout()];
    let mut state = ContentCaptureState::default();
    let probe = |state: &mut ContentCaptureState, stack: &[PresentedContentBinding]| {
        for kind in [
            InputEventKind::PointerMotion,
            InputEventKind::PointerAxis {
                vertical_v120: 120,
                horizontal_v120: 0,
            },
        ] {
            for (x, expected) in [(250., Outcome::Pass), (140., Outcome::Consumed)] {
                let result = resolve_content_pointer_stack(
                    state,
                    SeatId::from_raw(1),
                    DeviceId::from_raw(1),
                    kind,
                    Some(Point {
                        x: x - 500.,
                        y: 90.,
                    }),
                    stack,
                    None,
                    false,
                );
                assert_eq!(result, expected, "{kind:?} at {x}");
            }
        }
    };
    probe(&mut state, &stack);
    assert!(matches!(
        pointer(&mut state, &stack, 250., true),
        Outcome::OutsideDismiss(_)
    ));
    probe(&mut state, &stack);
    assert_eq!(pointer(&mut state, &stack, 250., false), Outcome::Consumed);
    probe(&mut state, &stack);
}

#[test]
fn a_press_on_the_bar_itself_dismisses_its_popout_and_activates_nothing() {
    let bar = bar_with_popout();
    let popout = bar.popouts[0].allocation;
    let mut closed = bar.clone();
    closed.popouts.clear();
    closed.allocations.pop();
    let mut state = ContentCaptureState::default();
    let press = pointer(&mut state, std::slice::from_ref(&bar), 20.0, true);
    assert!(
        matches!(&press, Outcome::OutsideDismiss(dismissal) if dismissal.allocation == popout),
        "{press:?}"
    );
    let closed = [closed];
    assert_eq!(
        pointer(&mut state, &closed, 20.0, false),
        Outcome::Consumed,
        "the bar's own target does not activate"
    );
    assert_eq!(pointer(&mut state, &closed, 20.0, true), Outcome::Captured);
    assert!(matches!(
        pointer(&mut state, &closed, 20.0, false),
        Outcome::Activated(_)
    ));
}

#[test]
fn a_press_held_on_the_bar_continues_when_its_popout_opens() {
    let open = [bar_with_popout()];
    let mut before = open[0].clone();
    before.popouts.clear();
    before.allocations.pop();
    let mut state = ContentCaptureState::default();
    assert_eq!(
        pointer(&mut state, &[before], 20.0, true),
        Outcome::Captured
    );
    state.popouts_opened(OpenedPopouts::Of(open[0].grant));
    assert!(matches!(
        pointer(&mut state, &open, 20.0, false),
        Outcome::Activated(_)
    ));
}

#[test]
fn a_press_held_on_a_component_below_the_bar_ends_when_a_popout_opens() {
    let other = component(2, 200);
    let mut state = ContentCaptureState::default();
    let press = pointer(&mut state, std::slice::from_ref(&other), 250.0, true);
    assert_eq!(press, Outcome::Captured);
    assert_eq!(
        pointer(&mut state, &[other, bar_with_popout()], 250.0, false),
        Outcome::Cancelled
    );
}

#[test]
fn a_press_held_on_a_component_above_the_bar_ends_when_a_popout_opens() {
    let other = component(2, 200);
    let mut state = ContentCaptureState::default();
    let press = pointer(&mut state, std::slice::from_ref(&other), 250.0, true);
    assert_eq!(press, Outcome::Captured);
    assert_eq!(
        pointer(&mut state, &[bar_with_popout(), other], 250.0, false),
        Outcome::Cancelled
    );
}

#[test]
fn overlapping_components_select_topmost_not_numeric_epoch_or_target_id() {
    let stack = [component(100, 0), component(2, 20)];
    let mut state = ContentCaptureState::default();
    assert_eq!(pointer(&mut state, &stack, 50.0, true), Outcome::Captured);
    let Outcome::Activated(target) = pointer(&mut state, &stack, 50.0, false) else {
        panic!("no activation")
    };
    assert_eq!(target.grant, stack[1].grant);
    assert_eq!(pointer(&mut state, &stack, 10.0, true), Outcome::Captured);
    let Outcome::Activated(target) = pointer(&mut state, &stack, 10.0, false) else {
        panic!("no bar activation")
    };
    assert_eq!(target.grant, stack[0].grant);
}

#[test]
fn occluding_component_cancels_lower_capture_without_activating_either() {
    let panel = component(100, 0);
    let mut state = ContentCaptureState::default();
    assert_eq!(
        pointer(&mut state, std::slice::from_ref(&panel), 50.0, true),
        Outcome::Captured
    );
    let stack = [panel, component(2, 20)];
    assert_eq!(pointer(&mut state, &stack, 50.0, false), Outcome::Cancelled);
    assert_eq!(pointer(&mut state, &stack, 50.0, false), Outcome::Consumed);
}

#[test]
fn removed_component_cannot_release_into_reused_ids_of_underlying_panel() {
    let panel = component(100, 0);
    let stack = [panel.clone(), component(2, 20)];
    let mut state = ContentCaptureState::default();
    assert_eq!(pointer(&mut state, &stack, 50.0, true), Outcome::Captured);
    assert_eq!(
        pointer(&mut state, &[panel], 50.0, false),
        Outcome::Cancelled
    );
}

#[test]
fn inert_and_stale_pixels_occlude_without_targets_and_suppress_release() {
    for stale in [false, true] {
        let mut overlay = component(2, 20);
        overlay.targets.clear();
        overlay.authority_current = !stale;
        if stale {
            overlay.allocations.clear();
        }
        let panel = component(100, 0);
        let stack = [panel.clone(), overlay];
        let mut state = ContentCaptureState::default();
        assert_eq!(pointer(&mut state, &stack, 50.0, true), Outcome::Consumed);
        // Even removing the overlay cannot hand its release to an application.
        assert_eq!(
            pointer(&mut state, &[panel], 50.0, false),
            Outcome::Consumed
        );
    }
}

#[test]
fn unrelated_component_repaint_preserves_exact_capture() {
    let panel = component(100, 0);
    let mut overlay = component(2, 200);
    let mut state = ContentCaptureState::default();
    assert_eq!(
        pointer(&mut state, &[panel.clone(), overlay.clone()], 50.0, true),
        Outcome::Captured
    );
    overlay.candidate_generation = 2;
    overlay.presentation_epoch = 2;
    let Outcome::Activated(target) = pointer(&mut state, &[panel.clone(), overlay], 50.0, false)
    else {
        panic!("capture lost")
    };
    assert_eq!(target.grant, panel.grant);
}

#[test]
fn contradictory_binding_cannot_lend_another_grants_target() {
    let mut binding = component(2, 0);
    binding.targets[0].grant = component(100, 0).grant;
    let mut state = ContentCaptureState::default();
    assert_eq!(
        pointer(&mut state, &[binding], 50.0, true),
        Outcome::Consumed
    );
}

#[test]
fn stale_transform_cannot_open_a_clickthrough_hole_on_a_relocated_output() {
    let mut old = component(2, 20);
    old.authority_current = false;
    // Session selected this output using its new topology. The retained pixels
    // still carry their old transform, so no new current target may be inferred.
    let mut state = ContentCaptureState::default();
    assert_eq!(pointer(&mut state, &[old], 600.0, true), Outcome::Consumed);
    assert_eq!(pointer(&mut state, &[], 600.0, false), Outcome::Consumed);
}

#[test]
fn popouts_opened_between_events_end_every_press_but_their_owners() {
    let (own, other) = (component(1, 0), component(2, 200));
    // Who opened popouts since the last event, and whether `own` keeps its press.
    let cases: [(&[ContentGrant], bool); 5] = [
        (&[], true),
        (&[own.grant, own.grant], true),
        (&[other.grant], false),
        (&[own.grant, other.grant], false),
        (&[other.grant, own.grant, own.grant], false),
    ];
    for (owners, kept) in cases {
        let mut state = ContentCaptureState::default();
        let own = std::slice::from_ref(&own);
        assert_eq!(pointer(&mut state, own, 20.0, true), Outcome::Captured);
        let mut opened = OpenedPopouts::default();
        owners.iter().for_each(|owner| opened.add(*owner));
        state.popouts_opened(opened);
        let release = pointer(&mut state, own, 20.0, false);
        assert_eq!(matches!(release, Outcome::Activated(_)), kept, "{owners:?}");
        assert!(
            kept || release == Outcome::Cancelled,
            "the release stays owed"
        );
    }
}

#[path = "support/content_pointer.rs"]
mod pointer;
