// The cursor, once per owner pass and after its whole input drain: what the
// pointer is over, what its authority is told, and the one place an asset
// is installed.
{
    let base = &config.cursor_resolution.asset;
    let position = pointer.position();
    let device = cursor_service.device;
    let empty_layers = [];
    let empty_projections = [];
    let (fallback, projections) = runtime.as_ref().map_or(
        ((&empty_layers[..], None, 0), &empty_projections[..]),
        |runtime| {
            (
                (
                    runtime.input_layers(),
                    runtime.input_output(),
                    runtime.input_presentation_epoch(),
                ),
                runtime.input_projections(),
            )
        },
    );
    // The projection of the output the pointer is on, as the router takes
    // it: its layers, its identity and its own revision.
    let (layers, _, _, _, _, _, output, revision) = input_projection_for_pointer(
        Some(projections),
        Some(&outputs),
        pointer.output_index(),
        fallback.0,
        fallback.1,
        fallback.2,
    );
    let lease = application_route_leases.lease(seat);
    // A WM presentation over the point takes motion unless an application
    // already owns the sequence, exactly as the router decides it.
    let policy_takes = lease.is_none()
        && wm_session
            .as_mut()
            .and_then(|wm| wm.public.as_mut())
            .is_some_and(|public| {
                PolicyPresentedInputRouting {
                    state: &public.presentation_input,
                    capture: &mut public.presentation_capture,
                    protected_actions: Default::default(),
                }
                .pointer_hit(output, position, Some(projections))
                    != sophia_engine::PolicyPointerHit::Pass
            });
    let facts = application_cursor::CursorPass {
        protected: session_lock.holds_input()
            || input_routing_mode != PhysicalInputRoutingMode::Full,
        taken: policy_takes
            || chrome_captures.capture(seat).is_some()
            || descriptor_captures.capture(seat).is_some()
            || reference_capture.active()
            || launcher_capture.active()
            || floating_pointer_gesture.engaged()
            || pointer_focus_handoff.target().is_some()
            || device.is_none_or(|device| content_captures.holds_motion(seat, device)),
        scene: (
            output,
            revision,
            lease.map(|lease| lease.identity),
            lease.is_some()
                && application_route_leases.routing_readiness(seat)
                    == Some(sophia_engine::ApplicationRouteLeaseReadiness::ReadyForEvidenceValidation),
        ),
        motion_held: routed_input_motion_held_since.is_some(),
    };
    // A hidden surface keeps its route and may still be in the old projection.
    let presented = |surface| {
        layout.input_eligible(surface)
            && layout.client_routes.admission_for_surface(surface).is_some()
            && sophia_engine::scene_contains_input_surface(layers, surface)
    };
    let still = || {
        application_cursor::still_pointer_cursor_target(
            seat,
            device?,
            position?,
            pointer.output_index(),
            projections,
            &outputs,
            fallback,
            &layout.client_routes,
            &application_route_leases,
        )
    };
    if let Some(targets) = drag_targets {
        targets.observe(
            session_quiescence.is_none() && render_owners.seat_active
                && !output_topology_owner.input_quarantined()
                && pointer.output_index().is_some_and(|index| index < outputs.len()),
            &facts,
            || still().filter(|hit| presented(hit.surface)),
        );
    }
    let at_rest = cursor_service.pass(facts, presented, still);
    // A query yields to real input: it never waits for room, and one the
    // ingress refuses is asked again on a later pass with the latest point.
    if let Some((generation, target)) = cursor_service.application.untold(at_rest)
        && RoutedInputIngress::try_send(
            input_sender,
            AuthorityRoutedInput {
                request: sophia_protocol::RoutedInputRequest {
                    serial: 0,
                    seat: target.seat,
                    device: target.device,
                    time_msec: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
                    target_surface: target.surface,
                    global_position: target.global,
                    local_position: target.local,
                    kind: sophia_protocol::InputEventKind::PointerMotion,
                },
                route_lease: None,
                delivery: None,
                mode: AuthorityRoutedInputMode::PointerCursorContext { generation },
                origin: sophia_protocol::AuthorityRoutedInputOrigin::Physical,
                seat_layout: None,
            },
        )
        .is_ok()
    {
        cursor_service.application.told(generation, at_rest);
    }
    let wanted = cursor_service.wanted(
        base,
        config.cursor_shake_resolution.as_ref().map(|shake| &shake.asset),
        |asset| {
            native_scanout.as_ref().is_none_or(|native| {
                native.hardware_cursor_admits_size(asset.width(), asset.height())
            })
        },
    );
    if let Some(wanted) = wanted {
        let mut replace = native_scanout
            .as_mut()
            .map(|native| move |asset| native.replace_hardware_cursor_asset(asset));
        let outcome = application_cursor::install_cursor(
            scene,
            &wanted,
            base,
            replace.as_mut().map(|replace| replace as &mut dyn FnMut(_) -> _),
        );
        // A refusal is not a session failure, and is said once: the asset
        // is not offered again until the hardware is reconfigured.
        if let Some(report) = cursor_service.installed(wanted, base, outcome) {
            crate::session_eprintln!("sophia_live_cursor schema=1 {report}");
        }
        cursor_updates.dirty = pointer.position().is_some();
    }
}
