//! A layout move brings no client pixels. The window must still be drawn, and
//! its frame with it, at the place the layout gave it.
use super::focus_frame::Desktop;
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
