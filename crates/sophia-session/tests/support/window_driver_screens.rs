//! An ordinary desktop: two screens, and a panel that covers a part of one.
use super::*;
use sophia_protocol::{
    ContentAllocationId, ContentGrant, ContentLogicalRect, ContentOutputId, ContentPixelRect,
    OutputId, Rect,
};

const LEFT: OutputId = OutputId::from_raw(1);
const RIGHT: OutputId = OutputId::from_raw(2);

fn rect(x: i32, y: i32, width: i32, height: i32) -> Rect {
    Rect {
        x,
        y,
        width,
        height,
    }
}

fn screens() -> [(OutputId, Rect); 2] {
    [
        (LEFT, rect(0, 0, 400, 300)),
        (RIGHT, rect(400, 0, 400, 300)),
    ]
}

/// The same windows on both lists, as without a real screen.
fn heads(desktop: &Desktop, place: Rect) -> [LivePresentedInputProjection; 2] {
    [LEFT, RIGHT].map(|output| {
        let mut head = desktop.head.clone();
        head.output = output;
        head.layers[0].geometry = place;
        head
    })
}

fn shown_on(
    place: Rect,
    change: impl FnOnce(&mut [LivePresentedInputProjection; 2]),
) -> Option<OutputId> {
    let desktop = Desktop::new(4);
    let mut heads = heads(&desktop, place);
    change(&mut heads);
    DriverScene::showing(&heads, &screens(), desktop.target.surface).map(|head| head.output)
}

#[test]
fn a_window_is_driven_only_on_the_one_screen_that_shows_all_of_it() {
    let unchanged = |_: &mut [LivePresentedInputProjection; 2]| {};
    assert_eq!(shown_on(rect(10, 10, 100, 100), unchanged), Some(LEFT));
    assert_eq!(shown_on(rect(410, 10, 100, 100), unchanged), Some(RIGHT));
    assert_eq!(shown_on(rect(350, 10, 100, 100), unchanged), None, "both");
    assert_eq!(
        shown_on(rect(10, 250, 100, 100), unchanged),
        None,
        "cut off"
    );
    assert_eq!(
        shown_on(rect(10, 400, 100, 100), unchanged),
        None,
        "neither"
    );
    let place = rect(10, 10, 100, 100);
    let gone = |heads: &mut [LivePresentedInputProjection; 2]| {
        heads[0].layers.remove(0);
    };
    assert_eq!(shown_on(place, gone), None);
    // The launcher is open on the other screen, and the keyboard is its own.
    for scope in [PresentedKeyboardScope::Held, PresentedKeyboardScope::Modal] {
        assert_eq!(
            shown_on(place, |heads| heads[1].presented_keyboard = scope),
            None
        );
    }
    let desktop = Desktop::new(4);
    let heads = heads(&desktop, place);
    // Both screens show the same place, so a click has no single one.
    let mirrored = [LEFT, RIGHT].map(|id| (id, rect(0, 0, 400, 300)));
    assert!(DriverScene::showing(&heads, &mirrored, desktop.target.surface).is_none());
    let unknown = &screens()[..1];
    assert!(DriverScene::showing(&heads, unknown, desktop.target.surface).is_none());
}

/// A panel over the rows above `height`, as one shell presents it.
fn panel(height: i32, authority_current: bool) -> sophia_engine::PresentedContentBinding {
    let grant = ContentGrant::default();
    let sides = (400, u32::try_from(height).unwrap());
    sophia_engine::PresentedContentBinding {
        grant,
        output: ContentOutputId::default(),
        candidate_generation: 1,
        presentation_epoch: 1,
        interaction_generation: 1,
        transform: sophia_engine::PresentedContentTransform {
            viewport: rect(0, 0, 400, 300),
            layout_generation: 1,
        },
        authority_current,
        targets: vec![],
        popouts: vec![],
        allocations: vec![(
            ContentAllocationId::default(),
            ContentLogicalRect {
                x: 0,
                y: 0,
                width: sides.0,
                height: sides.1,
            },
            ContentPixelRect {
                x: 0,
                y: 0,
                width: sides.0,
                height: sides.1,
            },
        )],
    }
}

#[test]
fn a_panel_covers_its_own_place_and_no_more() {
    let mut desktop = Desktop::new(4);
    let target = desktop.target;
    let click = |desktop: &Desktop, y: f64| {
        let request = RoutedInputRequest {
            serial: 1,
            seat: SEAT,
            device: DEVICE,
            time_msec: 1,
            target_surface: target.surface,
            global_position: Point::default(),
            local_position: Point { x: 12.0, y },
            kind: InputEventKind::PointerButton {
                button: 272,
                pressed: true,
            },
        };
        desktop.scene().pointer(target, &request, false).is_some()
    };
    assert!(click(&desktop, 10.0) && click(&desktop, 34.0));
    desktop.head.content = vec![panel(20, true)];
    assert!(!click(&desktop, 10.0) && click(&desktop, 34.0));
    assert_eq!(desktop.scene().keyboard(SEAT), Some(target));
    // Its pixels are stale: nobody knows any more what they cover.
    desktop.head.content = vec![panel(20, false)];
    assert!(!click(&desktop, 10.0) && !click(&desktop, 34.0));
}
