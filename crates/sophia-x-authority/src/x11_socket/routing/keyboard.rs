#[cfg(unix)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct XResolvedKeyboardInput {
    client: AuthorityClientId,
    target_window: Option<XResourceId>,
    /// The core grab the key is delivered under.
    grab_target: Option<crate::XPointerGrabTarget>,
    event: XAuthorityInputEvent,
}

#[cfg(unix)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum XKeyboardRouteResolution {
    Routed(XResolvedKeyboardInput),
    Rejected,
}

#[cfg(unix)]
fn resolve_x_keyboard_input(
    route: &AuthorityRoutedInput,
    surface_route: XServerFrontendSurfaceRoute,
    input_authority: &Arc<Mutex<crate::XInputAuthorityState>>,
    xkb_worker: &XkbKeyboardWorker,
    pointer_state: u16,
    time_msec: u32,
) -> Result<XKeyboardRouteResolution, XServerFrontendRouteError> {
    let InputEventKind::Key { keycode, pressed } = route.request.kind else {
        return Ok(XKeyboardRouteResolution::Rejected);
    };
    let repeated = route.mode == AuthorityRoutedInputMode::Repeat;
    if repeated && !pressed {
        return Ok(XKeyboardRouteResolution::Rejected);
    }

    let mut client = surface_route.client;
    let mut target_window = Some(surface_route.window);
    let mut grab_target = None;
    if let Some(grab) = input_authority
        .lock()
        .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?
        .keyboard_grab(surface_route.namespace)
    {
        client = AuthorityClientId::from_raw(grab.owner);
        target_window = Some(if grab.owner_events && client == surface_route.client {
            surface_route.window
        } else {
            grab.window
        });
        grab_target = core_key_grab_target(grab, grab.owner_events);
    }

    let mapped = if repeated {
        keycode
            .checked_add(8)
            .and_then(|keycode| u8::try_from(keycode).ok())
            .zip(
                xkb_worker
                    .request(XkbWorkerCommand::Modifiers {
                        seat: route.request.seat,
                    })?
                    .map(|(_, state, modifiers_after)| (state, modifiers_after)),
            )
            .map(|(keycode, (state, modifiers_after))| (keycode, state, modifiers_after))
    } else {
        xkb_worker.request(XkbWorkerCommand::Key {
            seat: route.request.seat,
            keycode,
            pressed,
            layout: route.seat_layout,
        })?
    };
    let Some((keycode, state, modifiers_after)) = mapped else {
        return Ok(XKeyboardRouteResolution::Rejected);
    };
    // What QueryKeymap reports: the keys down, as this routing saw them go
    // down and up (t166). A repeat is not a transition.
    if !repeated {
        input_authority
            .lock()
            .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?
            .observe_pressed_key(surface_route.namespace, keycode, pressed);
    }

    let passive = if pressed && !repeated {
        input_authority
            .lock()
            .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?
            .activate_key(surface_route.namespace, keycode, state & 0xff)
    } else {
        None
    };
    if let Some(grab) = passive {
        client = AuthorityClientId::from_raw(grab.owner);
        target_window = Some(if grab.owner_events && client == surface_route.client {
            surface_route.window
        } else {
            grab.window
        });
        // The press that takes a passive grab goes to its window even with
        // owner_events set.
        grab_target = core_key_grab_target(grab, false);
    }
    if !pressed && !repeated {
        input_authority
            .lock()
            .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?
            .release_key(surface_route.namespace, keycode);
    }

    Ok(XKeyboardRouteResolution::Routed(
        XResolvedKeyboardInput {
            client,
            target_window,
            grab_target,
            event: XAuthorityInputEvent::Key(XAuthorityKeyEvent {
                keycode,
                pressed,
                state: state | pointer_state,
                modifiers_after,
                time_msec,
            }),
        },
    ))
}

/// How a core grab of the keyboard delivers a key. An XI2 grab has a mask of
/// its own and is left to the selections.
#[cfg(unix)]
fn core_key_grab_target(
    grab: crate::XActiveInputGrab,
    owner_events: bool,
) -> Option<crate::XPointerGrabTarget> {
    (grab.xi_event_mask_words == 0).then_some(crate::XPointerGrabTarget {
        window: grab.window,
        owner_events,
        event_mask: grab.event_mask,
    })
}
