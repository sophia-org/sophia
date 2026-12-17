use sophia_protocol::NamespaceId;
use sophia_x_authority::{
    X_ANY_MODIFIER, XActiveInputGrab, XInputAuthorityState, XInputGrabError, XPassiveInputGrab,
    XResourceId,
};

fn active(owner: u64) -> XActiveInputGrab {
    XActiveInputGrab {
        owner,
        window: XResourceId::new(0x100, 1),
        owner_events: false,
        pointer_mode: 1,
        keyboard_mode: 1,
        event_mask: 0x44,
        xi_event_mask: [0; 8],
        xi_event_mask_words: 0,
        route_lease: None,
    }
}

fn passive(owner: u64, detail: u8, modifiers: u16) -> XPassiveInputGrab {
    XPassiveInputGrab {
        owner,
        window: XResourceId::new(0x100, 1),
        detail,
        modifiers,
        owner_events: true,
        pointer_mode: 1,
        keyboard_mode: 1,
        event_mask: 0x0c,
        xi_event_mask: [0; 8],
        xi_event_mask_words: 0,
    }
}

#[test]
fn active_grabs_conflict_only_inside_one_namespace() {
    let first = NamespaceId::from_raw(1);
    let second = NamespaceId::from_raw(2);
    let mut state = XInputAuthorityState::default();
    state.grab_pointer(first, active(1)).unwrap();
    assert_eq!(
        state.grab_pointer(first, active(2)),
        Err(XInputGrabError::AlreadyGrabbed)
    );
    state.grab_pointer(second, active(2)).unwrap();
    state.ungrab_pointer(first, 1);
    state.grab_pointer(first, active(2)).unwrap();
}

#[test]
fn implicit_pointer_grab_survives_until_the_last_core_button_release() {
    let namespace = NamespaceId::from_raw(1);
    let mut state = XInputAuthorityState::default();
    state.activate_button(namespace, 1, 0, active(1));

    state.release_button(namespace, 3, false);
    assert_eq!(state.pointer_grab(namespace), Some(active(1)));

    state.release_button(namespace, 1, true);
    assert_eq!(state.pointer_grab(namespace), None);
}

#[test]
fn any_detail_and_any_modifier_passive_grabs_detect_conflicts() {
    let namespace = NamespaceId::from_raw(1);
    let mut state = XInputAuthorityState::default();
    state
        .grab_key(namespace, passive(1, 0, X_ANY_MODIFIER))
        .unwrap();
    assert_eq!(
        state.grab_key(namespace, passive(2, 38, 4)),
        Err(XInputGrabError::AccessConflict)
    );
    state.ungrab_key(namespace, 1, XResourceId::new(0x100, 1), 0, X_ANY_MODIFIER);
    state.grab_key(namespace, passive(2, 38, 4)).unwrap();
}

#[test]
fn disconnect_cleanup_releases_every_owned_grab() {
    let namespace = NamespaceId::from_raw(1);
    let mut state = XInputAuthorityState::default();
    state.grab_pointer(namespace, active(1)).unwrap();
    state.grab_keyboard(namespace, active(1)).unwrap();
    state.grab_button(namespace, passive(1, 1, 0)).unwrap();
    state.grab_server(namespace, 1).unwrap();
    state.cleanup_owner(1);
    state.grab_pointer(namespace, active(2)).unwrap();
    state.grab_keyboard(namespace, active(2)).unwrap();
    state.grab_button(namespace, passive(2, 1, 0)).unwrap();
    state.grab_server(namespace, 2).unwrap();
}

#[test]
fn xi2_selection_masks_are_device_scoped_and_disconnect_cleaned() {
    let namespace = NamespaceId::from_raw(3);
    let window = XResourceId::new(0x100, 1);
    let mut state = XInputAuthorityState::default();
    state.select_xi_events(
        namespace,
        7,
        window,
        &[(0, vec![1 << 6]), (1, vec![1 << 4]), (2, vec![1 << 5])],
    );
    assert!(state.xi_event_selected(namespace, 7, window, 2, 6));
    assert!(state.xi_event_selected(namespace, 7, window, 2, 4));
    assert!(state.xi_event_selected(namespace, 7, window, 2, 5));
    assert!(!state.xi_event_selected(namespace, 8, window, 2, 6));
    state.cleanup_owner(7);
    assert!(!state.xi_event_selected(namespace, 7, window, 2, 6));
}

#[test]
fn button_presses_preserve_an_explicit_grab_until_explicit_ungrab() {
    let namespace = NamespaceId::from_raw(1);
    let mut state = XInputAuthorityState::default();
    let owner = active(1);
    state.grab_pointer(namespace, owner).unwrap();
    state.grab_button(namespace, passive(2, 1, 0)).unwrap();
    assert_eq!(state.activate_button(namespace, 1, 0, active(3)), owner);
    state.release_button(namespace, 1, true);
    assert_eq!(state.pointer_grab(namespace), Some(owner));
    state.ungrab_pointer(namespace, 1);
    assert_eq!(state.pointer_grab(namespace), None);
}

#[test]
fn a_second_button_does_not_replace_the_first_buttons_implicit_owner() {
    let namespace = NamespaceId::from_raw(1);
    let mut state = XInputAuthorityState::default();
    let owner = active(1);
    state.activate_button(namespace, 1, 0, owner);
    assert_eq!(state.activate_button(namespace, 3, 0, active(2)), owner);
    state.release_button(namespace, 1, false);
    assert_eq!(state.pointer_grab(namespace), Some(owner));
    state.release_button(namespace, 3, true);
    assert_eq!(state.pointer_grab(namespace), None);
}
