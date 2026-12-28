// Which window has the keyboard after a session lock: the window manager's
// choice alone never moves it to another one.

const KEPT: SurfaceId = SurfaceId::new(1, 1);
const OTHER: SurfaceId = SurfaceId::new(2, 1);
const LATER: SurfaceId = SurfaceId::new(3, 1);

const MANAGE: Option<LiveWmProposalSource> = Some(LiveWmProposalSource::Manage(LATER));
const KEY: Option<LiveWmProposalSource> =
    Some(LiveWmProposalSource::Action(WmActionId::from_raw(1)));

/// Two windows on the screen, the first with the keyboard, and a lock.
fn locked_layout() -> PersistentLiveLayout {
    let mut layout = PersistentLiveLayout::default();
    layout.mapped_surfaces.extend([KEPT, OTHER]);
    layout.begin_lock_focus(Some(KEPT));
    layout
}

fn asks_to_be_shown(layout: &mut PersistentLiveLayout, surface: SurfaceId) {
    let geometry = Rect { x: 0, y: 0, width: 100, height: 100 };
    layout.observe_authority_batch(&manage_request_batch(surface, geometry, 1));
}

fn hover(target: SurfaceId) -> crate::live_session::PresentedPointerFocus {
    crate::live_session::PresentedPointerFocus {
        output: OutputId::from_raw(1),
        target: Some(target),
    }
}

#[test]
fn a_window_shown_during_a_lock_waits_until_it_is_chosen() {
    let mut layout = locked_layout();
    asks_to_be_shown(&mut layout, LATER);
    // An old number does not help a window that is shown anew.
    asks_to_be_shown(&mut layout, OTHER);
    let focus = &mut layout.lock_focus;
    assert!(focus.withhold(LATER) && focus.withhold(OTHER) && !focus.withhold(KEPT));
    // Nor does another lock before the person has done anything.
    assert!(focus.withhold(LATER) && focus.unlocked());
    focus.lock(None, []);
    assert_eq!(focus.wanted(None), Some(KEPT));
    assert!(!focus.keeps_keys(), "the lock has every key");
    assert!(focus.unlocked());
    assert!(focus.keeps_keys());
    // Typing frees only windows from now on.
    focus.pressed();
    assert!(focus.keeps_keys());
    focus.committed(MANAGE, LATER);
    assert!(focus.withhold(LATER));
    let typed_for = SurfaceId::new(4, 1);
    focus.shown_anew(typed_for);
    assert!(!focus.withhold(typed_for));
    // A click ends the rule.
    focus.end();
    assert!(!focus.withhold(LATER) && !focus.keeps_keys());
}

#[test]
fn a_window_not_yet_on_the_screen_at_the_lock_is_a_later_one() {
    let mut layout = PersistentLiveLayout::default();
    layout.mapped_surfaces.insert(KEPT);
    asks_to_be_shown(&mut layout, LATER);
    layout.begin_lock_focus(Some(KEPT));
    assert!(layout.lock_focus.withholds(LATER));
    layout.remove_surfaces(&[LATER, KEPT]);
    assert!(!layout.lock_focus.withholds(LATER));
    assert_eq!(layout.lock_focus.wanted(None), None);
}

#[test]
fn an_unlock_waits_for_the_kept_window_only_a_short_time() {
    let mut layout = locked_layout();
    asks_to_be_shown(&mut layout, LATER);
    let focus = &mut layout.lock_focus;
    let now = Instant::now();
    assert_eq!(focus.wanted(Some(KEPT)), None);
    assert!(focus.settled(None, now));
    assert!(focus.withhold(LATER));
    assert_eq!(focus.wanted(Some(KEPT)), Some(KEPT));
    assert_eq!(focus.wait(now), None);
    focus.asked(now);
    assert_eq!(focus.wait(now), Some(Duration::from_millis(500)));
    assert!(!focus.settled(Some(KEPT), now));
    // No answer: the unlock goes on, nobody has the keyboard, and the limit
    // does not wake the owner again.
    let end = now + Duration::from_millis(500);
    assert_eq!(focus.wait(end), Some(Duration::ZERO));
    assert!(focus.settled(Some(KEPT), end));
    assert_eq!(focus.wait(end), None);
    assert!(focus.settled(Some(KEPT), end));
    // The answer came, and the client has yet to be told.
    focus.asked(now);
    assert!(!focus.withhold(KEPT) && !focus.settled(None, now));
    assert!(focus.settled(Some(KEPT), now));
    assert_eq!(focus.wait(now), None);
    assert!(!focus.unlocked());
    assert_eq!(focus.wait(now), None);
}

#[test]
fn what_the_person_did_before_the_lock_counts() {
    let mut layout = locked_layout();
    asks_to_be_shown(&mut layout, LATER);
    let focus = &mut layout.lock_focus;
    focus.committed(Some(LiveWmProposalSource::Focus(OTHER)), OTHER);
    assert_eq!(focus.wanted(Some(KEPT)), Some(OTHER));
    focus.committed(KEY, LATER);
    focus.committed(MANAGE, KEPT);
    assert_eq!(focus.wanted(Some(KEPT)), Some(OTHER));
}

#[test]
fn a_window_manager_key_ends_the_rule_only_when_it_moves_the_focus() {
    const ASKED: Option<LiveWmProposalSource> = Some(LiveWmProposalSource::Focus(KEPT));
    let ends = |source, from, to| {
        let mut layout = locked_layout();
        asks_to_be_shown(&mut layout, LATER);
        let focus = &mut layout.lock_focus;
        focus.unlocked();
        focus.committed(MANAGE, from);
        // An answer without a press belongs to an earlier key.
        focus.committed(source, from);
        assert!(focus.withholds(LATER));
        focus.pressed();
        focus.committed(source, to);
        !focus.withholds(LATER)
    };
    for (from, to) in [(KEPT, OTHER), (LATER, KEPT), (LATER, OTHER), (KEPT, LATER)] {
        assert!(ends(KEY, from, to), "{from:?} to {to:?}");
    }
    assert!(!ends(KEY, LATER, LATER) && !ends(KEY, KEPT, KEPT), "it stayed");
    assert!(!ends(MANAGE, KEPT, OTHER), "nobody pressed for it");
    assert!(!ends(ASKED, LATER, KEPT), "the late answer to the unlock");
}

#[test]
fn a_resting_pointer_chooses_nothing() {
    let mut layout = locked_layout();
    asks_to_be_shown(&mut layout, LATER);
    let focus = &mut layout.lock_focus;
    focus.unlocked();
    assert!(!focus.hover(hover(LATER)) && !focus.hover(hover(LATER)));
    assert!(focus.withholds(LATER));
    assert!(focus.hover(hover(OTHER)) && focus.hover(hover(LATER)));
    assert!(!focus.withholds(LATER));
}

#[test]
fn a_modifier_alone_is_a_press_but_chooses_nothing() {
    let mut layout = locked_layout();
    asks_to_be_shown(&mut layout, LATER);
    layout.lock_focus.withhold(LATER);
    layout.lock_focus.unlocked();
    // Super goes down for a window manager key: a press, and no answer yet.
    layout.lock_focus.pressed();
    let own = SurfaceId::new(4, 1);
    asks_to_be_shown(&mut layout, own);
    assert!(!layout.lock_focus.withholds(own));
    assert!(layout.lock_focus.withhold(LATER));
}

#[test]
fn nobody_has_the_keyboard_when_only_a_later_window_is_chosen() {
    let mut layout = locked_layout();
    asks_to_be_shown(&mut layout, LATER);
    layout.remove_surfaces(&[KEPT]);
    let focus = &mut layout.lock_focus;
    focus.committed(MANAGE, LATER);
    assert!(focus.withhold(LATER));
    assert_eq!(focus.wanted(None), None);
    assert!(focus.settled(None, Instant::now()), "nothing to wait for");
    assert!(focus.unlocked());
    assert!(focus.withholds(LATER) && focus.keeps_keys());
    layout.remove_surfaces(&[LATER]);
    assert!(!layout.lock_focus.keeps_keys(), "none of the lock is left");
}
