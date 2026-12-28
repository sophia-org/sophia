#[cfg(unix)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct XResolvedKeyboardInput {
    client: AuthorityClientId,
    target_window: Option<XResourceId>,
    /// The grab the key is delivered under.
    grab_target: Option<crate::XPointerGrabTarget>,
    /// The window that the key may not leave.
    kept_in: Option<XResourceId>,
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
    ancestry: impl Fn(XResourceId) -> Result<Vec<XResourceId>, XServerFrontendRouteError>,
) -> Result<XKeyboardRouteResolution, XServerFrontendRouteError> {
    let InputEventKind::Key { keycode, pressed } = route.request.kind else {
        return Ok(XKeyboardRouteResolution::Rejected);
    };
    let repeated = route.mode == AuthorityRoutedInputMode::Repeat;
    if repeated && !pressed {
        return Ok(XKeyboardRouteResolution::Rejected);
    }

    let kept_in = (route.origin == AuthorityRoutedInputOrigin::PhysicalKept)
        .then_some(surface_route.window);
    let mut client = surface_route.client;
    let mut target_window = Some(surface_route.window);
    let mut grab_target = None;
    let grab = input_authority
        .lock()
        .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?
        .keyboard_grab(surface_route.namespace);
    let grab = match (grab, kept_in) {
        (Some(grab), Some(kept)) if !ancestry(grab.window)?.contains(&kept) => None,
        (grab, _) => grab,
    };
    if let Some(grab) = grab {
        client = AuthorityClientId::from_raw(grab.owner);
        target_window = Some(if grab.owner_events && client == surface_route.client {
            surface_route.window
        } else {
            grab.window
        });
        grab_target = Some(key_grab_target(grab, pressed));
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
        // One hold of the authority for the focus, the pointer's window and
        // the grab, so a focus change comes wholly before or wholly after.
        let mut authority = input_authority
            .lock()
            .map_err(|_| XServerFrontendRouteError::RegistryPoisoned)?;
        let mut path =
            authority.key_grab_path(surface_route.namespace, surface_route.window, ancestry)?;
        if let Some(kept) = kept_in {
            match path.iter().position(|window| *window == kept) {
                Some(at) => drop(path.drain(..at)),
                None => path = vec![kept],
            }
        }
        authority.activate_key(surface_route.namespace, keycode, state & 0xff, &path)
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
        // The press that takes a passive grab goes to its window, whatever
        // owner_events and an XI2 grab's mask say.
        let target = key_grab_target(grab, true);
        grab_target = Some(crate::XPointerGrabTarget {
            owner_events: false,
            xi_key: target.xi_key.map(|_| true),
            ..target
        });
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
            kept_in,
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

/// How a grab of the keyboard delivers a key: a core one always, an XI2 one
/// by its mask.
#[cfg(unix)]
fn key_grab_target(grab: crate::XActiveInputGrab, pressed: bool) -> crate::XPointerGrabTarget {
    crate::XPointerGrabTarget {
        xi_key: (grab.xi_event_mask_words > 0)
            .then(|| grab.selects_xi_event(xi_key_event_type(pressed))),
        ..grab.target()
    }
}
