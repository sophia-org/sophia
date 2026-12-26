/// Where one key goes for this writer's client: the selections as they are
/// now, the focus, and a grab the key is delivered under.
#[cfg(unix)]
struct X11KeyTargetRequest<'a> {
    receiver: &'a X11InputEventReceiver,
    writer_stop: &'a AtomicBool,
    namespace: NamespaceId,
    client: AuthorityClientId,
    delivery: Option<AuthorityInputDeliveryId>,
    event: XAuthorityInputEvent,
    target_window: Option<XResourceId>,
    grab_target: Option<crate::XPointerGrabTarget>,
    /// The XI2 window the route names; only a writer with no authority to
    /// ask goes by it.
    routed_xi_window: Option<XResourceId>,
    focused_surface_window: &'a AtomicU64,
    core_event_selections: &'a Mutex<XCoreEventSelectionState>,
    input_authority: Option<&'a Arc<Mutex<crate::XInputAuthorityState>>>,
}

#[cfg(unix)]
struct X11KeyTarget {
    focused_window: XResourceId,
    routed_keyboard_window: Option<XResourceId>,
    /// The key is written as a core event.
    keyboard_selected: bool,
    keyboard_discarded: Option<XKeyDiscard>,
    focus_names_a_window: bool,
    /// The key is written as an XI2 event on this window, and not as core.
    xi_window: Option<XResourceId>,
}

/// XI_KeyPress or XI_KeyRelease.
#[cfg(unix)]
const fn xi_key_event_type(pressed: bool) -> u16 {
    if pressed { 2 } else { 3 }
}

/// Resolves the target, or `None` when the writer is to stop.
///
/// A mapped GL client can expose its first frame before its event loop
/// installs its key selections. Keep physical keys boundedly pending across
/// that startup race instead of writing core events which the client has not
/// selected and will ignore.
#[cfg(unix)]
fn x11_key_target(
    request: X11KeyTargetRequest<'_>,
) -> Result<Option<X11KeyTarget>, X11SetupSocketError> {
    let X11KeyTargetRequest {
        receiver,
        writer_stop,
        namespace,
        client,
        delivery,
        event,
        target_window,
        grab_target,
        routed_xi_window,
        focused_surface_window,
        core_event_selections,
        input_authority,
    } = request;
    let key = match event {
        XAuthorityInputEvent::Key(key) => Some(key),
        XAuthorityInputEvent::Pointer(_) => None,
    };
    // A key is selected by direction: KeyPress and KeyRelease are two masks,
    // and a client holding one is owed only that half (XTS Xlib11 KeyPress 3).
    let pressed = key.is_none_or(|key| key.pressed);
    let grab = grab_target.filter(|_| key.is_some());
    let keyboard_deadline = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        if writer_stop.load(Ordering::Acquire) || !receiver.delivery_active(client, delivery) {
            return Ok(None);
        }
        let focused = XResourceId::new(focused_surface_window.load(Ordering::Acquire), 1);
        // The focus projection sits at the root until a client sets a focus,
        // and a client that never sets one is the ordinary case, not a broken
        // one. Only the route knows which surface such a key belongs to, so
        // the route still decides there.
        let focus_names_a_window =
            focused != XResourceId::new(u64::from(X_SETUP_DEFAULT_ROOT), 1);
        // The grabbing client hears the key on the grab window, whatever it
        // selected there: under an XI2 grab through XI2, if the grab's mask
        // has it.
        let grabbed = |grab: crate::XPointerGrabTarget| X11KeyTarget {
            focused_window: grab.window,
            routed_keyboard_window: Some(grab.window),
            keyboard_selected: grab.xi_key.is_none(),
            keyboard_discarded: None,
            focus_names_a_window,
            xi_window: grab.xi_key.unwrap_or(false).then_some(grab.window),
        };
        if let Some(grab) = grab.filter(|grab| !grab.owner_events) {
            return Ok(Some(grabbed(grab)));
        }
        // The authority before the selections, as the focus records take them.
        let authority = match input_authority.filter(|_| key.is_some()) {
            Some(authority) => Some(authority.lock().map_err(|_| {
                X11SetupSocketError::new("X11 input authority lock poisoned")
            })?),
            None => None,
        };
        let selections = core_event_selections
            .lock()
            .map_err(|_| X11SetupSocketError::new("X11 core event selection lock poisoned"))?;
        let xi_selects = |window: XResourceId, event_type: u16| match &authority {
            Some(authority) => {
                authority.xi_event_selected(namespace, client.raw(), window, 3, event_type)
            }
            None => key.is_some() && routed_xi_window == Some(window),
        };
        let this_half = |window| xi_selects(window, xi_key_event_type(pressed));
        let either_half = |window| xi_selects(window, 2) || xi_selects(window, 3);
        let focus_known = selections.parents.contains_key(&focused);
        let focused_delivery = selections.key_delivery(focused, pressed, &this_half);
        let routed_delivery =
            target_window.map(|window| selections.key_delivery(window, pressed, &this_half));
        let focused_fallback = selections.keyboard_target(focused, pressed);
        let routed_fallback =
            target_window.map(|window| selections.keyboard_target(window, pressed));
        let selected = |delivery: XKeyDelivery| {
            matches!(delivery, XKeyDelivery::Window(_) | XKeyDelivery::Xi(_)).then_some(delivery)
        };
        let focused_selected = selected(focused_delivery);
        let routed_selected = routed_delivery.and_then(selected);
        // A discard is a decision, not a startup race. Waiting the readiness
        // deadline out would delay the event five seconds and then deliver
        // exactly what the client asked us not to.
        let discarded = match focused_delivery {
            XKeyDelivery::Discard(reason) => Some(reason),
            _ => None,
        };
        // The focus decides when it names a window; else the route does. It
        // decides alone when the window is one this connection knows.
        let chosen = if focus_names_a_window {
            focused_selected.or(routed_selected.filter(|_| !focus_known))
        } else {
            routed_selected.or(focused_selected)
        };
        let keyboard_decided = || {
            selections.keyboard_selection_decided(focused, &either_half)
                || target_window
                    .is_some_and(|window| selections.keyboard_selection_decided(window, &either_half))
        };
        let decided = chosen.is_some() || keyboard_decided();
        drop(selections);
        drop(authority);
        if let Some(grab) = grab.filter(|_| chosen.is_none() || discarded.is_some()) {
            return Ok(Some(grabbed(grab)));
        }
        if discarded.is_some() {
            return Ok(Some(X11KeyTarget {
                focused_window: focused_fallback,
                routed_keyboard_window: None,
                keyboard_selected: false,
                keyboard_discarded: discarded,
                focus_names_a_window,
                xi_window: None,
            }));
        }
        if x11_keyboard_route_ready(
            key.is_some(),
            decided,
            std::time::Instant::now() >= keyboard_deadline,
        ) {
            let core = |delivery| match delivery {
                Some(XKeyDelivery::Window(window)) => Some(window),
                _ => None,
            };
            return Ok(Some(X11KeyTarget {
                focused_window: core(focused_selected).unwrap_or(focused_fallback),
                routed_keyboard_window: core(routed_selected).or(routed_fallback),
                keyboard_selected: core(chosen).is_some(),
                keyboard_discarded: None,
                focus_names_a_window,
                xi_window: match chosen {
                    Some(XKeyDelivery::Xi(window)) => Some(window),
                    _ => None,
                },
            }));
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[cfg(unix)]
fn x11_keyboard_route_ready(is_key: bool, selected: bool, deadline_elapsed: bool) -> bool {
    !is_key || selected || deadline_elapsed
}
