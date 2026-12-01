// The cursor, once per owner pass: what the pointer is over, what its
// authority is told, and the one place an asset is installed.
{
    let base = &config.cursor_resolution.asset;
    if session_lock.holds_input() || input_routing_mode != PhysicalInputRoutingMode::Full {
        // Locked, suppressed or control-plane only: no application's cursor.
        cursor_service.application.clear();
        cursor_service.looked = None;
    } else {
        let epoch = runtime
            .as_ref()
            .map_or(0, |runtime| runtime.input_presentation_epoch());
        // Whatever takes the pointer before an application would.
        let taken = chrome_captures.capture(seat).is_some()
            || descriptor_captures.capture(seat).is_some()
            || reference_capture.active()
            || launcher_capture.active()
            || pointer_focus_handoff.target().is_some()
            || cursor_service
                .device
                .is_none_or(|device| content_captures.holds_motion(seat, device));
        let lease = application_route_leases.lease(seat);
        let looked = (
            epoch,
            taken,
            lease.map(|lease| lease.identity),
            lease.is_some()
                && application_route_leases.routing_readiness(seat)
                    == Some(sophia_engine::ApplicationRouteLeaseReadiness::ReadyForEvidenceValidation),
        );
        // A pass with motion has the router's own answer. A still pointer is
        // looked up again only when what it could be over has changed.
        if !cursor_service.moved && cursor_service.looked != Some(looked) {
            let target = match (taken, pointer.position(), cursor_service.device, runtime.as_ref()) {
                (false, Some(position), Some(device), Some(runtime)) => {
                    application_cursor::still_pointer_cursor_target(
                        seat,
                        device,
                        position,
                        pointer.output_index(),
                        runtime.input_projections(),
                        &outputs,
                        (runtime.input_layers(), runtime.input_output(), epoch),
                        &layout.client_routes,
                        &application_route_leases,
                    )
                }
                _ => None,
            };
            cursor_service.application.observe(target);
        }
        cursor_service.looked = Some(looked);
        // A query yields to real input: it never waits for room, and one the
        // ingress refuses is asked again on a later pass with the latest point.
        if let Some((generation, target)) = cursor_service.application.untold(cursor_service.moved)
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
                },
            )
            .is_ok()
        {
            cursor_service.application.told(generation, target.local);
        }
    }
    cursor_service.moved = false;
    let desired = match config.cursor_shake_resolution.as_ref() {
        Some(shake) if cursor_service.shake_enlarged && !cursor_shake_refused => &shake.asset,
        _ => cursor_service.application.desired(base),
    }
    .clone();
    if cursor_service.installed.as_ref() != Some(&desired) {
        let mut replace = native_scanout.as_mut().map(|native| {
            move |asset| native.replace_hardware_cursor_asset(asset)
        });
        let installed = application_cursor::install_cursor(
            scene,
            &desired,
            base,
            replace.as_mut().map(|replace| replace as &mut dyn FnMut(_) -> _),
        );
        cursor_service.installed = Some(match installed {
            Ok(()) => desired,
            Err(error) => {
                // The card declines this raster every time it is asked, so
                // it is said once and not offered again.
                crate::session_eprintln!(
                    "sophia_live_cursor schema=1 status=declined shake={} detail={error}",
                    cursor_service.shake_enlarged,
                );
                if cursor_service.shake_enlarged {
                    cursor_shake_refused = true;
                    cursor_service.shake_enlarged = false;
                } else {
                    cursor_service.application.refuse();
                }
                base.clone()
            }
        });
        cursor_updates.dirty = pointer.position().is_some();
    }
}
