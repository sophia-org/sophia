fn place_pointer_event_for_routing(
    event: &mut sophia_protocol::InputEventPacket,
    focused_surface: Option<SurfaceId>,
    input_layers: &[LayerSnapshot],
    pointer: &mut SessionPointerPlacement,
    buttons_only: bool,
    captures: Option<&mut sophia_engine::ContentCaptureState>,
) -> (bool, Option<sophia_engine::OutputUnionPointerPlacement>) {
    let placement = if let Some(raw) = event.global_position {
        let geometry = focused_surface.and_then(|surface| {
            input_layers
                .iter()
                .find(|layer| layer.surface == surface)
                .map(|layer| layer.geometry)
        });
        let placement = pointer.place(raw, geometry);
        event.global_position = Some(placement.position);
        if matches!(event.kind, sophia_protocol::InputEventKind::PointerMotion)
            && let Some(captures) = captures
        {
            captures.observe_pointer_motion(event.seat, event.device);
        }
        Some(placement)
    } else {
        None
    };
    (
        !(buttons_only && matches!(event.kind, sophia_protocol::InputEventKind::PointerMotion)),
        placement,
    )
}

/// A pending focus transfer and a floating move already own the sequence,
/// including the interval before the application acquires its lease.
fn application_pointer_owned(
    seat: sophia_protocol::SeatId,
    leases: Option<&ApplicationRouteLeaseState>,
    handoff: Option<&PointerFocusHandoffState>,
    gesture: Option<&FloatingPointerGestureState>,
) -> bool {
    leases.is_some_and(|state| state.lease(seat).is_some())
        || handoff.is_some_and(|h| h.target().is_some())
        || gesture.is_some_and(FloatingPointerGestureState::engaged)
}

struct ContentRouting<'a> {
    captures: Option<&'a mut sophia_engine::ContentCaptureState>,
    #[cfg(feature = "experimental-target-pointer")]
    bar_input: Option<component_service::pointer::BarInput<'a>>,
}

impl<'a> From<Option<&'a mut sophia_engine::ContentCaptureState>> for ContentRouting<'a> {
    fn from(captures: Option<&'a mut sophia_engine::ContentCaptureState>) -> Self {
        Self {
            captures,
            #[cfg(feature = "experimental-target-pointer")]
            bar_input: None,
        }
    }
}

// The same top layers that consume a physical packet also obscure
// stationary content. A tab bar only occupies space outside application layers.
fn chrome_at(
    scene: &sophia_backend_live::LivePresentedInputProjection,
    point: sophia_protocol::Point,
) -> bool {
    let contains = |r: sophia_protocol::Rect| {
        point.x >= f64::from(r.x)
            && point.y >= f64::from(r.y)
            && point.x < f64::from(r.x.saturating_add(r.width))
            && point.y < f64::from(r.y.saturating_add(r.height))
    };
    scene.descriptor_occlusion.is_some_and(contains)
        || scene.chrome_occlusion.is_some_and(contains)
        || scene.chrome_targets.iter().any(|t| contains(t.geometry))
        || scene
            .descriptor_targets
            .iter()
            .any(|t| contains(t.geometry))
        || (scene.tab_occlusions.iter().copied().any(contains)
            && !scene.layers.iter().any(|layer| contains(layer.geometry)))
}

impl ContentRouting<'_> {
    /// The cover owns this packet, but the original press still has to end.
    /// A previous idle turn may already have sent the cancellation.
    fn finish_covered_release(
        &mut self,
        event: &sophia_protocol::InputEventPacket,
        _reason: u16,
    ) -> Result<(), Box<dyn std::error::Error>> {
        if let Some(state) = self.captures.as_deref_mut() {
            let _cancel = state.cancel_content_pointer(event.seat);
            #[cfg(feature = "experimental-target-pointer")]
            if let Some(bar) = &mut self.bar_input {
                bar.deliver(state, event.seat, &_cancel, _reason)?;
            }
            state.consume_covered_pointer(event.seat, event.device, event.kind);
        }
        Ok(())
    }
}

/// A newly presented launcher can take the pointer away from an indicator
/// or switcher. End just that button without activating the covered target.
fn release_covered_chrome(
    event: &sophia_protocol::InputEventPacket,
    indicator: Option<&mut sophia_engine::ChromeCaptureState>,
    switcher: Option<&mut sophia_engine::PresentedChromeCaptureState>,
) -> Result<bool, String> {
    let sophia_protocol::InputEventKind::PointerButton {
        button,
        pressed: false,
    } = event.kind
    else {
        return Ok(false);
    };
    if let Some(state) = indicator
        && state
            .capture(event.seat)
            .is_some_and(|c| c.device == event.device && c.button == button)
    {
        state.route_captured(event.seat, event.device, event.kind, None, None, 0, &[]);
        return Ok(true);
    }
    if let Some(state) = switcher
        && state
            .capture(event.seat)
            .is_some_and(|c| c.device == event.device && c.button == button)
    {
        state
            .route_captured(event.seat, event.device, event.kind, None, None, 0, &[])
            .map_err(|err| format!("failed to retire covered switcher press: {err:?}"))?;
        return Ok(true);
    }
    Ok(false)
}

#[allow(clippy::too_many_arguments)]
fn route_input_events_with_launcher<'content>(
    events: Vec<sophia_protocol::InputEventPacket>,
    focus: &InputFocusState,
    committed_surfaces: &[CommittedSurfaceState],
    input_layers: &[LayerSnapshot],
    surface_roles: &BTreeMap<SurfaceId, sophia_protocol::SurfacePresentationRole>,
    client_routes: &AuthorityClientSurfaceRoutes,
    input_sender: &impl RoutedInputIngress,
    modifiers: &mut FrontendKeyMapper,
    key_repeat: &mut KeyRepeatState,
    key_repeat_map: &FrontendKeyRepeat,
    client_keys: &mut SessionClientKeyState,
    emergency_chord: &mut EmergencyChordState,
    virtual_terminal_chord: &mut VirtualTerminalChordState,
    keyboard_coverage: &mut PhysicalKeyboardCoverage,
    mut shortcuts: Option<&mut WmShortcutRouter>,
    pointer: &mut SessionPointerPlacement,
    pointer_routing_enabled: bool,
    pointer_proof_required: bool,
    pointer_buttons_only: bool,
    routing_mode: PhysicalInputRoutingMode,
    next_input_delivery: &mut u64,
    now_msec: u64,
    mut physical_text_proof: Option<&mut PhysicalTextProof>,
    mut keyboard_focus_handoff: Option<&mut KeyboardFocusHandoffState>,
    mut pointer_focus_handoff: Option<&mut PointerFocusHandoffState>,
    applied_client_focus: Option<SurfaceId>,
    mut floating_gesture: Option<&mut FloatingPointerGestureState>,
    mut application_route_leases: Option<&mut ApplicationRouteLeaseState>,
    mut chrome_captures: Option<&mut sophia_engine::ChromeCaptureState>,
    mut descriptor_captures: Option<&mut sophia_engine::PresentedChromeCaptureState>,
    content: impl Into<ContentRouting<'content>>,
    route_lease_release_sender: Option<&dyn SessionSender<AuthorityRouteLeaseRelease>>,
    input_output: Option<sophia_protocol::OutputId>,
    input_presentation_epoch: u64,
    input_projections: Option<&[sophia_backend_live::LivePresentedInputProjection]>,
    pointer_outputs: Option<&[sophia_engine::HeadlessOutput]>,
    mut reference_capture: Option<&mut sophia_engine::ReferenceSheetCapture>,
    mut launcher: Option<(&mut sophia_engine::LauncherCapture, &mut sophia_engine::LauncherKeyboard)>,
    mut pending_lease_input: Option<&mut PendingLeaseInput>,
    routed_input_coalescer: &mut sophia_engine::RoutedInputCoalescer,
    repaint_due: bool,
    motion_held_since: &mut Option<std::time::Instant>,
    frame_interval: std::time::Duration,
    mut policy_presentation: Option<PolicyPresentedInputRouting<'_>>,
) -> Result<PhysicalInputRouteReport, Box<dyn std::error::Error>> {
    let mut content = content.into();
    let mut report = PhysicalInputRouteReport {
        ingress_saturation: RoutedInputIngressSaturation::default(),
        events: events.len(),
        wm_actions: Vec::new(),
        policy_inputs: Vec::new(),
        presentation_capacity_exceeded: false,
        reference_operations: Vec::new(),
        launcher_events: Vec::new(),
        chrome_activations: Vec::new(),
        descriptor_activations: Vec::new(),
        content_activations: Vec::new(),
        content_dismissals: Vec::new(),
        chrome_captures_started: 0,
        chrome_actions_activated: 0,
        chrome_captures_cancelled: 0,
        chrome_events_consumed: 0,
        wm_pointer_gestures: Vec::new(),
        wm_pointer_interactions: Vec::new(),
        floating_outline: FloatingPointerOutlineUpdate::Unchanged,
        keys_observed: 0,
        typing_withheld: false,
        keys_suppressed_no_focus: 0,
        keys_suppressed_stale_focus: 0,
        shortcut_uncertain_presses: 0,
        pressed: false,
        keys_routed: 0,
        key_targets: Vec::new(),
        routed_key_presses: Vec::new(),
        deferred_key_presses: Vec::new(),
        pointer_events: 0,
        pointer_cursor_target: None,
        pointer_buttons_observed: 0,
        pointer_buttons_suppressed_no_target: 0,
        pointer_buttons_suppressed_by_policy: 0,
        pointer_axes_observed: 0,
        pointer_routed: 0,
        pointer_buttons_routed: 0,
        pointer_lease_waits: 0,
        pointer_lease_rejections: 0,
        pointer_button_targets: Vec::new(),
        pointer_focus_targets: Vec::new(),
        pointer_axes_routed: 0,
        pointer_axis_targets: Vec::new(),
        deliveries: Vec::new(),
        emergency_exit: false,
        return_suppressed: false,
        virtual_terminal: None,
        virtual_terminal_trigger_keycode: None,
        virtual_terminal_modifier_keycodes: [None; 4],
        virtual_terminal_modifier_releases: 0,
        pointer_focus_handoff_expired: false,
        pointer_focus_handoff_stale_drops: 0,
        pointer_focus_handoff_capacity_drops: 0,
        pointer_focus_handoff_released: None,
        keyboard_focus_handoff_expired: false,
        keyboard_focus_handoff_stale_drops: 0,
        keyboard_focus_handoff_capacity_drops: 0,
        keyboard_focus_handoff_released: None,
        pointer_boundary_entries: Vec::new(),
        pointer_boundary_reversals: Vec::new(),
        pointer_output_transitions: Vec::new(),
        devices_added: Vec::new(),
        devices_removed: Vec::new(),
        devices_keyed: Vec::new(),
        device_release_deliveries: Vec::new(),
    };
    if routing_mode == PhysicalInputRoutingMode::Full
        && let (Some(held), Some(state), Some(projections), Some(release_sender)) = (
            pending_lease_input.as_deref_mut(), application_route_leases.as_deref_mut(), input_projections, route_lease_release_sender,
        )
    {
        flush_held_lease_input(held, state, client_routes, projections, input_sender, release_sender,
            next_input_delivery, now_msec, &mut report)?;
    }
    let mut routed_events = VecDeque::new();
    if let Some(handoff) = keyboard_focus_handoff.as_deref_mut() {
        if handoff.cancel_if_target_stale(|target| {
            committed_surfaces
                .iter()
                .any(|committed| committed.surface == target)
                && client_routes.client_for_surface(target).is_some()
        }) {
            report.keyboard_focus_handoff_stale_drops = 1;
        } else {
            report.keyboard_focus_handoff_expired = handoff.expire(now_msec);
        }
        if routing_mode == PhysicalInputRoutingMode::Full
            && let Some(mut ready) = handoff.take_ready(applied_client_focus)
        {
            let released_target = applied_client_focus;
            let released_count = ready.len();
            routed_events.extend(ready.drain(..).map(|(event, layout)| (event, true, layout)));
            report.keyboard_focus_handoff_released =
                released_target.map(|surface| (surface, released_count));
        }
    }
    routed_events.extend(events.into_iter().map(|event| (event, false, None)));
    if let Some(handoff) = pointer_focus_handoff.as_deref_mut() {
        if handoff.cancel_if_target_stale(|target| {
            let present = sophia_engine::scene_contains_input_surface(input_layers, target)
                || input_projections.is_some_and(|projections| {
                    projections.iter().any(|projection| {
                        sophia_engine::scene_contains_input_surface(&projection.layers, target)
                    })
                });
            present
                && client_routes.client_for_surface(target).is_some()
        }) {
            report.pointer_focus_handoff_stale_drops = 1;
        } else {
            report.pointer_focus_handoff_expired = handoff.expire(now_msec);
        }
        if let Some(mut ready) = handoff.take_ready(applied_client_focus) {
            let released_target = applied_client_focus;
            let released_count = ready.len();
            while let Some(request) = ready.pop_front() {
                let is_button = matches!(
                    request.kind,
                    sophia_protocol::InputEventKind::PointerButton { .. }
                );
                let is_axis = matches!(
                    request.kind,
                    sophia_protocol::InputEventKind::PointerAxis { .. }
                );
                let target = request.target_surface;
                let delivery = AuthorityInputDeliveryId::from_raw(*next_input_delivery);
                *next_input_delivery = next_input_delivery
                    .checked_add(1)
                    .ok_or("live-session input delivery ID exhausted")?;
                if !route_leased_input(
                    input_sender,
                    request,
                    delivery,
                    application_route_leases.as_deref_mut(),
                    client_routes,
                    input_output,
                    input_presentation_epoch,
                    &mut report.ingress_saturation,
                )? {
                    continue;
                }
                report.pointer_routed = report.pointer_routed.saturating_add(1);
                if is_button {
                    report.pointer_buttons_routed =
                        report.pointer_buttons_routed.saturating_add(1);
                    report.pointer_button_targets.push(target);
                }
                if is_axis {
                    report.pointer_axes_routed = report.pointer_axes_routed.saturating_add(1);
                    report.pointer_axis_targets.push(target);
                }
                report.deliveries.push(delivery);
            }
            report.pointer_focus_handoff_released =
                released_target.map(|surface| (surface, released_count));
        }
    }
    for (mut event, control_plane_applied, mut seat_layout) in routed_events {
        match event.kind {
            sophia_protocol::InputEventKind::Key { keycode, pressed } => include!("routing/key.rs"),
            sophia_protocol::InputEventKind::DeviceAdded {
                keyboard,
                pointer,
                touch,
                origin,
            } => {
                // A new device may reuse a departed one's ID.
                if let Some(state) = application_route_leases.as_deref_mut() {
                    state.late_boundary_release(event.seat, event.device, None);
                }
                report.devices_added.push(DeviceArrival {
                    device: event.device,
                    keyboard,
                    pointer,
                    touch,
                    origin,
                });
            }
            sophia_protocol::InputEventKind::DeviceRemoved => {
                // Its release may never come, and a held click takes every
                // pointer event on the seat until it does.
                if let Some(state) = content.captures.as_deref_mut() {
                    #[cfg(feature = "experimental-target-pointer")]
                    if let Some(bar) = &mut content.bar_input
                        && let Some(cancel) = state.departing_pointer_input(event.seat,event.device)
                    {
                        bar.deliver(state, event.seat, &cancel, 7)?;
                    }
                    state.remove_device(event.device);
                }
                if let Some(policy) = policy_presentation.as_mut() { policy.capture.remove_device(event.device); }
                // The seat's chords end cancelled even when this keyboard has
                // nothing down now: an earlier trigger of its may still belong
                // to a chord the seat's modifiers hold.
                if let Some(router) = shortcuts.as_deref_mut() {
                    router.remove_device(event.device);
                    router.cancel_seat_chords(event.seat);
                }
                take_shortcut_outputs(shortcuts.as_deref_mut(), &mut report);
                // Motion still buffered precedes the release that ends it.
                if application_route_leases.as_deref().is_some_and(|state| {
                    state
                        .lease(event.seat)
                        .is_some_and(|lease| lease.initiating_device == Some(event.device))
                }) && let Some(flush) = routed_input_coalescer
                    .flush_barrier(sophia_engine::RoutedInputFlushReason::GrabChanged)
                {
                    *motion_held_since = None;
                    deliver_coalesced_inputs(
                        flush,
                        input_sender,
                        next_input_delivery,
                        application_route_leases.as_deref_mut(),
                        client_routes,
                        input_output,
                        input_presentation_epoch,
                        &mut report,
                    )?;
                }
                // Not counted as a routed physical button: the device sent none.
                release_held_pointer_button(
                    Some(event.device),
                    event.seat,
                    application_route_leases.as_deref_mut(),
                    pointer.position(),
                    input_layers,
                    input_projections,
                    input_sender,
                    &mut report.ingress_saturation,
                    next_input_delivery,
                    now_msec,
                    &mut report.device_release_deliveries,
                )?;
                if let Some((capture, keyboard)) = launcher.as_mut() {
                    capture.remove_keyboard(event.device);
                    keyboard.remove_device(event.device);
                }
                let removal = release_departed_device(
                    event.device,
                    client_keys,
                    input_sender,
                    &mut report.ingress_saturation,
                    modifiers,
                    key_repeat,
                    virtual_terminal_chord,
                    emergency_chord,
                    keyboard_coverage,
                    next_input_delivery,
                    now_msec,
                    &mut report.device_release_deliveries,
                )?;
                report.devices_removed.push(removal);
            }
            kind @ (sophia_protocol::InputEventKind::PointerMotion
            | sophia_protocol::InputEventKind::PointerButton { .. }
            | sophia_protocol::InputEventKind::PointerAxis { .. }) => include!("routing/pointer.rs"),
        }
    }
    // The frame boundary, which caps motion delivery at the composition
    // cadence: a client sees the pointer's current position once per composed
    // frame instead of once per packet the device produced.
    //
    // The pacer alone cannot decide this. It reports a repaint due only when
    // one was *requested*, and a session composing from client Present
    // submissions asks for almost none -- one measured run took 870 frames and
    // requested two. Waiting only on the pacer buffered motion that was then
    // coalesced away, and the client received no pointer input at all. So the
    // wait is bounded by the frame interval as well: whatever drives
    // composition, motion is never held longer than the frame it belongs to.
    let motion_waited_a_frame = motion_held_since
        .is_some_and(|since| since.elapsed() >= frame_interval);
    if repaint_due || motion_waited_a_frame {
        // Cleared whether or not anything was buffered: the owner's wait is
        // capped by this timestamp, and a stale one must not outlive the flush.
        *motion_held_since = None;
        if let Some(flush) = routed_input_coalescer.flush_frame() {
            deliver_coalesced_inputs(
                flush,
                input_sender,
                next_input_delivery,
                application_route_leases,
                client_routes,
                input_output,
                input_presentation_epoch,
                &mut report,
            )?;
        }
    }
    Ok(report)
}
