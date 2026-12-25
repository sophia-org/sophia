//! A layout move brings no client pixels. The window must still be drawn, and
//! its frame with it, at the place the layout gave it.
use super::focus_frame::Desktop;
use super::presentation_instances::commit_cpu_surface;
use super::*;

fn right_window(desktop: &Desktop) -> Rect {
    let right = desktop.windows[1];
    desktop
        .runtime
        .committed_surfaces()
        .iter()
        .find(|state| state.surface == right)
        .unwrap()
        .geometry
}

fn pixels(desktop: &Desktop) -> u64 {
    desktop.scene.last_report().unwrap().checksum
}

#[test]
fn quiet_window_is_drawn_where_the_layout_moved_it() {
    let mut desktop = Desktop::new();
    let focus = desktop.windows[0];
    desktop.quiet_cycle(focus, None);
    let before = pixels(&desktop);
    let _ = desktop.runtime.take_chrome_frame_observations();

    desktop.layout[1].geometry.x -= 2;
    let place = desktop.layout[1].geometry;
    assert!(
        desktop.quiet_cycle(focus, None),
        "cadence cannot withhold a move no client will redraw"
    );
    assert_eq!(right_window(&desktop), place);
    let frames = desktop.runtime.take_chrome_frame_observations();
    let right = frames
        .iter()
        .find(|frame| frame.surface == desktop.windows[1])
        .expect("the moved window is framed again");
    assert_eq!(right.geometry.x, place.x);

    // Exactly the pixels of a desktop that always had this layout: the old
    // place is cleared and the window is whole at the new one.
    let mut fresh = Desktop::at([2, place.x]);
    fresh.quiet_cycle(focus, None);
    assert_ne!(pixels(&desktop), before);
    assert_eq!(pixels(&desktop), pixels(&fresh));

    assert!(
        !desktop.quiet_cycle(focus, None),
        "a settled layout owes nothing"
    );
}

#[test]
fn moved_window_keeps_its_whole_rectangle_until_resized_pixels_arrive() {
    let mut desktop = Desktop::new();
    let focus = desktop.windows[0];
    desktop.quiet_cycle(focus, None);
    let old = right_window(&desktop);
    let before = pixels(&desktop);

    desktop.layout[1].geometry = Rect {
        x: old.x + 4,
        width: old.width - 4,
        ..old
    };
    assert!(!desktop.quiet_cycle(focus, None));
    assert_eq!(right_window(&desktop), old);
    assert_eq!(pixels(&desktop), before);
}

/// Commits a whole picture of the right window at `drawn`'s size, held at
/// `place` as the layout projection holds it while the layout still waits.
fn draw_right(desktop: &mut Desktop, drawn: Rect, place: Rect) {
    let surface = desktop.windows[1];
    commit_cpu_surface(
        &mut desktop.runtime,
        &mut desktop.scene,
        surface,
        66,
        2,
        drawn,
    );
    let mut committed = desktop.runtime.committed_surfaces().to_vec();
    committed
        .iter_mut()
        .find(|state| state.surface == surface)
        .unwrap()
        .geometry = place;
    desktop
        .runtime
        .production
        .replace_committed_surfaces(committed);
}

/// A client can answer a resize before the layout that asked for it commits.
/// It then owes no further pixels, so the layout has to move it.
#[test]
fn window_already_drawn_at_its_new_size_moves_with_the_layout() {
    let mut desktop = Desktop::new();
    let focus = desktop.windows[0];
    desktop.quiet_cycle(focus, None);
    let old = right_window(&desktop);
    let place = Rect {
        x: old.x + 4,
        width: old.width - 4,
        ..old
    };
    draw_right(&mut desktop, place, old);
    desktop.quiet_cycle(focus, None);
    assert_eq!(right_window(&desktop), old, "no layout has moved it yet");

    desktop.layout[1].geometry = place;
    assert!(desktop.quiet_cycle(focus, None));
    assert_eq!(right_window(&desktop), place);

    let mut fresh = Desktop::new();
    draw_right(&mut fresh, place, place);
    fresh.layout[1].geometry = place;
    fresh.quiet_cycle(focus, None);
    assert_eq!(pixels(&desktop), pixels(&fresh));
}

/// Pixels of neither the old nor the new size answer some other layout.
#[test]
fn window_drawn_at_a_third_size_keeps_its_whole_rectangle() {
    let mut desktop = Desktop::new();
    let [left, right] = desktop.windows;
    desktop.quiet_cycle(left, None);
    let old = right_window(&desktop);
    let sized = |width| Rect { width, ..old };
    draw_right(&mut desktop, sized(old.width - 2), old);

    desktop.layout[1].geometry = Rect {
        x: old.x + 4,
        ..sized(old.width - 4)
    };
    // Focus moves, so this turn draws whatever the layout did.
    assert!(desktop.quiet_cycle(right, None));
    assert_eq!(right_window(&desktop), old);

    let mut unmoved = Desktop::new();
    draw_right(&mut unmoved, sized(old.width - 2), old);
    unmoved.quiet_cycle(right, None);
    assert_eq!(pixels(&desktop), pixels(&unmoved));
}

#[test]
fn quiet_window_move_queues_a_native_frame() {
    let mut desktop = Desktop::new();
    let focus = desktop.windows[0];
    let mut target = MirroredTarget::new(&[desktop.output]);
    desktop
        .runtime
        .outputs
        .mark_native_initialized(desktop.output.id)
        .unwrap();
    desktop.quiet_cycle(focus, None);
    desktop.quiet_cycle(focus, Some(&mut target));
    target.drain();

    let queued = target.queued_batches;
    desktop.layout[1].geometry.x -= 2;
    desktop.quiet_cycle(focus, Some(&mut target));
    assert!(target.queued_batches > queued);
    assert_eq!(right_window(&desktop), desktop.layout[1].geometry);
    target.teardown();
}
