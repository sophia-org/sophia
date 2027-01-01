use super::*;

/// Held events belong to one exact lease. They never become a fresh selection
/// when that lease disappears or is replaced.
#[derive(Default)]
pub(super) struct PendingLeaseInput {
    held: Option<HeldLeaseInput>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum HeldLeaseInputError {
    OutputChanged,
    Expired,
    Capacity,
}

struct HeldLeaseInput {
    identity: sophia_protocol::ApplicationRouteLeaseIdentity,
    output: sophia_protocol::OutputId,
    deadline_msec: u64,
    events: VecDeque<sophia_protocol::InputEventPacket>,
}

impl PendingLeaseInput {
    /// Held input expires on the owner's clock, not on a producer's ring.
    pub(super) fn holds_input(&self) -> bool {
        self.held.is_some()
    }

    pub(super) fn cancel(&mut self, identity: sophia_protocol::ApplicationRouteLeaseIdentity) {
        if self
            .held
            .as_ref()
            .is_some_and(|held| held.identity == identity)
        {
            self.held = None;
        }
    }

    pub(super) fn retain_current(&mut self, state: &ApplicationRouteLeaseState) {
        if self.held.as_ref().is_some_and(|held| {
            state.lease(held.identity.seat).is_none_or(|lease| {
                lease.identity != held.identity
                    || matches!(lease.phase, ApplicationRouteLeasePhase::Releasing { .. })
            })
        }) {
            self.held = None;
        }
    }

    pub(super) fn expired(
        &self,
        now_msec: u64,
    ) -> Option<sophia_protocol::ApplicationRouteLeaseIdentity> {
        self.held
            .as_ref()
            .filter(|held| now_msec >= held.deadline_msec)
            .map(|held| held.identity)
    }

    pub(super) fn defer(
        &mut self,
        lease: sophia_engine::ApplicationRouteLease,
        output: sophia_protocol::OutputId,
        now_msec: u64,
        event: sophia_protocol::InputEventPacket,
    ) -> Result<(), HeldLeaseInputError> {
        if self
            .held
            .as_ref()
            .is_some_and(|held| held.identity != lease.identity)
        {
            self.held = None;
        }
        let deadline = match lease.binding() {
            sophia_engine::ApplicationRouteLeaseBinding::AwaitingPresentation {
                deadline_msec,
                ..
            } => deadline_msec,
            sophia_engine::ApplicationRouteLeaseBinding::Bound { .. } => {
                now_msec.saturating_add(sophia_engine::POINTER_FOCUS_HANDOFF_TIMEOUT_MSEC)
            }
        };
        let held = self.held.get_or_insert_with(|| HeldLeaseInput {
            identity: lease.identity,
            output,
            deadline_msec: deadline
                .min(now_msec.saturating_add(sophia_engine::POINTER_FOCUS_HANDOFF_TIMEOUT_MSEC)),
            events: VecDeque::new(),
        });
        if held.output != output {
            self.held = None;
            return Err(HeldLeaseInputError::OutputChanged);
        }
        if now_msec >= held.deadline_msec {
            self.held = None;
            return Err(HeldLeaseInputError::Expired);
        }
        if matches!(event.kind, sophia_protocol::InputEventKind::PointerMotion)
            && let Some(last) = held.events.back_mut()
            && matches!(last.kind, sophia_protocol::InputEventKind::PointerMotion)
            && last.device == event.device
        {
            *last = event;
            return Ok(());
        }
        if held.events.len() >= sophia_engine::POINTER_FOCUS_HANDOFF_CAPACITY {
            self.held = None;
            return Err(HeldLeaseInputError::Capacity);
        }
        held.events.push_back(event);
        Ok(())
    }
}

/// Application hit testing alone cannot establish scope: compositor targets
/// and their occlusion rectangles are deliberately absent from app layers.
#[allow(clippy::too_many_arguments)]
pub(super) fn presented_application_scope(
    event: &sophia_protocol::InputEventPacket,
    layers: &[LayerSnapshot],
    chrome_targets: &[sophia_engine::IndicatorChromeHitTarget],
    chrome_occlusion: Option<sophia_protocol::Rect>,
    descriptor_targets: &[sophia_engine::PresentedChromeTarget],
    descriptor_occlusion: Option<sophia_protocol::Rect>,
    _tab_occlusions: &[sophia_protocol::Rect],
    client_routes: &AuthorityClientSurfaceRoutes,
) -> Option<ApplicationRouteScope> {
    let point = event.global_position?;
    if chrome_occlusion.is_some_and(|rect| point_is_inside_rect(point, rect))
        || descriptor_occlusion.is_some_and(|rect| point_is_inside_rect(point, rect))
        || chrome_targets
            .iter()
            .any(|target| point_is_inside_rect(point, target.geometry))
        || descriptor_targets
            .iter()
            .any(|target| point_is_inside_rect(point, target.geometry))
    {
        return None;
    }
    // Tab chrome is composed below applications. An eligible app hit above
    // it wins; an exposed tab has no app hit. Use the hit test, not rectangle
    // overlap, so transforms and input holes retain the same precedence.
    let surface = sophia_engine::hit_test_scene_surface_for_input(event, layers).target_surface?;
    let admission = client_routes.admission_for_surface(surface)?;
    Some(ApplicationRouteScope {
        profile: admission.namespace.profile,
        authority: admission.namespace.id,
    })
}

pub(super) fn cancel_application_lease(
    state: &mut ApplicationRouteLeaseState,
    client_routes: &AuthorityClientSurfaceRoutes,
    sender: &dyn SessionSender<AuthorityRouteLeaseRelease>,
    held: &mut PendingLeaseInput,
    identity: sophia_protocol::ApplicationRouteLeaseIdentity,
    now_msec: u64,
) -> Result<(), Box<dyn std::error::Error>> {
    held.cancel(identity);
    if state.lease(identity.seat).is_some_and(|lease| {
        lease.identity == identity
            && !matches!(lease.phase, ApplicationRouteLeasePhase::Releasing { .. })
    }) {
        request_application_route_lease_release(
            state,
            client_routes,
            sender,
            identity.seat,
            now_msec,
        )?;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub(super) fn reconcile_lease_presentation(
    state: &mut ApplicationRouteLeaseState,
    client_routes: &AuthorityClientSurfaceRoutes,
    sender: &dyn SessionSender<AuthorityRouteLeaseRelease>,
    held: &mut PendingLeaseInput,
    seat: SeatId,
    pointer_output: Option<sophia_protocol::OutputId>,
    projections: &[sophia_backend_live::LivePresentedInputProjection],
    now_msec: u64,
) -> Result<(), Box<dyn std::error::Error>> {
    held.retain_current(state);
    let expired = match state.observe_binding_deadline(seat, now_msec) {
        sophia_engine::ApplicationRouteLeaseBindingTimeout::Expired(lease) => Some(lease.identity),
        _ => held.expired(now_msec),
    };
    if let Some(identity) = expired {
        record_application_lease_refusal("binding_timeout");
        cancel_application_lease(state, client_routes, sender, held, identity, now_msec)?;
        return Ok(());
    }
    let Some(lease) = state.lease(seat) else {
        return Ok(());
    };
    if matches!(lease.phase, ApplicationRouteLeasePhase::Releasing { .. }) {
        return Ok(());
    }
    let (output, revision, awaiting) = match lease.binding() {
        sophia_engine::ApplicationRouteLeaseBinding::AwaitingPresentation {
            pinned_output, ..
        } => (pinned_output.or(pointer_output), 0, true),
        sophia_engine::ApplicationRouteLeaseBinding::Bound { output, revision } => {
            (Some(output), revision, false)
        }
    };
    let Some(output) = output else { return Ok(()) };
    let projection = projections
        .iter()
        .find(|projection| projection.output == output);
    if !awaiting && projection.is_some_and(|projection| projection.epoch == revision) {
        return Ok(());
    }
    let eligible = projection.is_some_and(|projection| {
        sophia_engine::scene_contains_input_surface(&projection.layers, lease.target_surface)
    });
    if eligible && awaiting {
        state
            .bind_presentation(
                lease.identity,
                output,
                projection.expect("eligible projection").epoch,
            )
            .map_err(|error| format!("failed to bind eligible application lease: {error:?}"))?;
    } else if !eligible && !awaiting {
        cancel_application_lease(state, client_routes, sender, held, lease.identity, now_msec)?;
    }
    Ok(())
}

/// The device whose button authorizes the drag. Libinput can report a
/// ThinkPad's top button on the TrackPoint and its motion on the pad. Only
/// motion from the same seat's libinput devices can share that press. The
/// packet keeps its own device throughout delivery. Session's synthetic
/// sources have reserved IDs outside the libinput roster.
pub(super) fn lease_boundary_device(
    lease: sophia_engine::ApplicationRouteLease,
    event: &sophia_protocol::InputEventPacket,
) -> Option<sophia_protocol::DeviceId> {
    use sophia_backend_live::NATIVE_LIBINPUT_FIRST_MINTED_DEVICE_RAW as FIRST;
    if event.seat != lease.identity.seat {
        return None;
    }
    let owner = lease.initiating_device.unwrap_or(event.device);
    let seat_motion = lease.origin == sophia_engine::ApplicationRouteLeaseOrigin::PointerBoundary
        && lease.initiating_button.is_some()
        && matches!(event.kind, sophia_protocol::InputEventKind::PointerMotion)
        && owner.raw() >= FIRST
        && event.device.raw() >= FIRST;
    (owner == event.device || seat_motion).then_some(owner)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn authorize_presented_lease(
    state: &mut ApplicationRouteLeaseState,
    lease: sophia_engine::ApplicationRouteLease,
    event: &sophia_protocol::InputEventPacket,
    client_routes: &AuthorityClientSurfaceRoutes,
    scope: ApplicationRouteScope,
    output: sophia_protocol::OutputId,
    revision: u64,
    layers: &[LayerSnapshot],
) -> Result<sophia_engine::ApplicationRouteLease, sophia_engine::ApplicationRouteLeaseError> {
    let evidence =
        presented_lease_evidence(lease, event, client_routes, scope, output, revision, layers)?;
    state.authorize(lease.identity, evidence)
}

/// What the presented scene says about a lease's target, for `authorize`
/// and for the read-only `would_authorize` alike.
pub(super) fn presented_lease_evidence(
    lease: sophia_engine::ApplicationRouteLease,
    event: &sophia_protocol::InputEventPacket,
    client_routes: &AuthorityClientSurfaceRoutes,
    scope: ApplicationRouteScope,
    output: sophia_protocol::OutputId,
    revision: u64,
    layers: &[LayerSnapshot],
) -> Result<sophia_engine::ApplicationRouteTargetEvidence, sophia_engine::ApplicationRouteLeaseError>
{
    let owner = client_routes
        .admission_for_surface(lease.target_surface)
        .ok_or(sophia_engine::ApplicationRouteLeaseError::IdentityMismatch)?;
    Ok(sophia_engine::ApplicationRouteTargetEvidence {
        resolved_scope: scope,
        target_surface: lease.target_surface,
        target_admission: owner.client_id,
        target_eligible: sophia_engine::scene_contains_input_surface(layers, lease.target_surface),
        presentation_revision: revision,
        output,
        device: lease_boundary_device(lease, event)
            .ok_or(sophia_engine::ApplicationRouteLeaseError::WrongDevice)?,
        authority_session_epoch: owner.auth_provenance.session_generation,
    })
}

#[allow(clippy::too_many_arguments)]
pub(super) fn flush_held_lease_input<S: RoutedInputIngress>(
    held: &mut PendingLeaseInput,
    state: &mut ApplicationRouteLeaseState,
    client_routes: &AuthorityClientSurfaceRoutes,
    projections: &[sophia_backend_live::LivePresentedInputProjection],
    sender: &S,
    release_sender: &dyn SessionSender<AuthorityRouteLeaseRelease>,
    next_delivery: &mut u64,
    now_msec: u64,
    report: &mut PhysicalInputRouteReport,
) -> Result<(), Box<dyn std::error::Error>> {
    held.retain_current(state);
    let Some(pending) = held.held.as_ref() else {
        return Ok(());
    };
    if state.routing_readiness(pending.identity.seat)
        != Some(sophia_engine::ApplicationRouteLeaseReadiness::ReadyForEvidenceValidation)
    {
        return Ok(());
    }
    let mut pending = held.held.take().expect("held lease input");
    if now_msec >= pending.deadline_msec {
        cancel_application_lease(
            state,
            client_routes,
            release_sender,
            held,
            pending.identity,
            now_msec,
        )?;
        return Ok(());
    }
    while let Some(event) = pending.events.pop_front() {
        let Some(lease) = state
            .lease(pending.identity.seat)
            .filter(|lease| lease.identity == pending.identity)
        else {
            break;
        };
        let projection = projections
            .iter()
            .find(|projection| projection.output == pending.output);
        let validated = projection.and_then(|projection| {
            let scope = presented_application_scope(
                &event,
                &projection.layers,
                &projection.chrome_targets,
                projection.chrome_occlusion,
                &projection.descriptor_targets,
                projection.descriptor_occlusion,
                &projection.tab_occlusions,
                client_routes,
            )?;
            authorize_presented_lease(
                state,
                lease,
                &event,
                client_routes,
                scope,
                projection.output,
                projection.epoch,
                &projection.layers,
            )
            .ok()?;
            let route = sophia_engine::route_scene_surface_for_input(
                &event,
                &projection.layers,
                lease.target_surface,
            );
            Some((projection, route.local_position?))
        });
        let Some((projection, local_position)) = validated else {
            report.pointer_lease_rejections += 1;
            record_application_lease_refusal("held_evidence");
            cancel_application_lease(
                state,
                client_routes,
                release_sender,
                held,
                pending.identity,
                now_msec,
            )?;
            break;
        };
        let request = sophia_protocol::RoutedInputRequest {
            serial: event.serial,
            seat: event.seat,
            device: event.device,
            time_msec: event.time_msec,
            target_surface: lease.target_surface,
            global_position: event.global_position.expect("validated spatial input"),
            local_position,
            kind: event.kind,
        };
        let delivery = AuthorityInputDeliveryId::from_raw(*next_delivery);
        *next_delivery = next_delivery
            .checked_add(1)
            .ok_or("live-session input delivery ID exhausted")?;
        if !route_leased_input(
            sender,
            request,
            delivery,
            Some(&mut *state),
            client_routes,
            Some(projection.output),
            projection.epoch,
            &mut report.ingress_saturation,
        )? {
            cancel_application_lease(
                state,
                client_routes,
                release_sender,
                held,
                pending.identity,
                now_msec,
            )?;
            break;
        }
        report.pointer_routed += 1;
        match event.kind {
            sophia_protocol::InputEventKind::PointerButton { .. } => {
                report.pointer_buttons_routed += 1;
                report.pointer_button_targets.push(lease.target_surface);
            }
            sophia_protocol::InputEventKind::PointerAxis { .. } => {
                report.pointer_axes_routed += 1;
                report.pointer_axis_targets.push(lease.target_surface);
            }
            _ => {}
        }
        report.deliveries.push(delivery);
    }
    Ok(())
}

pub(super) fn record_application_lease_refusal(reason: &'static str) {
    crate::session_println!("sophia_live_input_lease schema=2 status=refused reason={reason}");
}

pub(super) fn application_lease_refusal_reason(
    error: sophia_engine::ApplicationRouteLeaseError,
) -> &'static str {
    use sophia_engine::ApplicationRouteLeaseError::*;
    match error {
        OutsideScope => "outside_scope",
        StalePresentation => "target_evidence",
        WrongDevice => "device",
        StaleControlEpoch => "control_epoch",
        StaleAuthoritySession => "authority_session",
        NotRoutable(_) | InvalidPhase => "readiness",
        _ => "identity",
    }
}

pub(super) fn is_native_window(client_routes: &AuthorityClientSurfaceRoutes, surface: SurfaceId) -> bool {
    client_routes
        .client_for_surface(surface)
        .is_some_and(crate::namespace_launch::native_windows::NativeWindows::is_native)
}

/// No frontend answers for a native window, which has the event already: a
/// press that began a lease confirms it, and its release ends it.
pub(super) fn settle_native_lease(
    state: &mut ApplicationRouteLeaseState,
    identity: sophia_protocol::ApplicationRouteLeaseIdentity,
    began: bool,
    kind: sophia_protocol::InputEventKind,
) {
    let Some(lease) = state.lease(identity.seat) else {
        return;
    };
    // Either is refused only for another lease than this one.
    if began {
        let _ = state.confirm(
            identity,
            lease.target_surface,
            lease.admission,
            lease.authority_session_epoch,
        );
    } else if matches!(
        kind,
        sophia_protocol::InputEventKind::PointerButton { pressed: false, .. }
    ) {
        let _ = state.frontend_release(identity, lease.admission);
    }
}

pub(in crate::live_session) fn request_application_route_lease_release(
    state: &mut ApplicationRouteLeaseState,
    client_routes: &AuthorityClientSurfaceRoutes,
    sender: &dyn SessionSender<AuthorityRouteLeaseRelease>,
    seat: sophia_protocol::SeatId,
    now_msec: u64,
) -> Result<(), Box<dyn std::error::Error>> {
    let lease = state
        .request_release(seat, now_msec)
        .map_err(|error| format!("failed to request application lease release: {error:?}"))?;
    let admission = client_routes
        .admission_for_surface(lease.target_surface)
        .filter(|admission| {
            !is_native_window(client_routes, lease.target_surface)
                && admission.client_id == lease.admission
                && admission.auth_provenance.session_generation == lease.authority_session_epoch
        });
    let Some(admission) = admission else {
        // A native window's lease is only Session's own. Any other route the
        // authority already retired: its exact old ownership cannot be
        // addressed through a replacement client or surface.
        let _ = state.acknowledge_release(lease.identity, lease.admission);
        return Ok(());
    };
    match sender.try_send(AuthorityRouteLeaseRelease { identity: lease.identity, run_start: lease.run_start, admission }) {
        Ok(()) => {}
        Err(std::sync::mpsc::TrySendError::Full(_)) => {
            // Releasing is already non-routable. The existing bounded release
            // deadline quarantines this admission if the notice cannot fit.
            crate::session_println!("sophia_live_input_lease schema=1 status=release_deferred reason=capacity");
        }
        Err(std::sync::mpsc::TrySendError::Disconnected(_)) => {
            let _ = state.acknowledge_release(lease.identity, lease.admission);
        }
    }
    Ok(())
}

/// The lease a request is sent under: a press begins one, and the button that
/// began it names it again.
pub(super) fn application_route_lease_for_request(
    request: &sophia_protocol::RoutedInputRequest,
    client_routes: &AuthorityClientSurfaceRoutes,
    state: &mut ApplicationRouteLeaseState,
    input_output: Option<sophia_protocol::OutputId>,
    input_presentation_epoch: u64,
) -> Result<Option<sophia_protocol::ApplicationRouteLeaseIdentity>, Box<dyn std::error::Error>> {
    let admission = client_routes.admission_for_surface(request.target_surface);
    // A press after a finished click of the same client gets a lease of its
    // own, whichever button it is. The frontend may still have a grab for the
    // click, because another button is down; it then hands that grab on to the
    // new lease. Another client's press may not take over that grab.
    // shortcut: a quick press on another client of the same namespace, sent
    // before the click's release is read, can go to the target of the click's
    // client or lose its lease; choose target and lease anew then (t519).
    let follows_click = matches!(
        request.kind,
        sophia_protocol::InputEventKind::PointerButton { pressed: true, .. }
    ) && input_output.is_some()
        && input_presentation_epoch != 0
        && state.finished_click(request.seat).is_some_and(|click| {
            admission.is_some_and(|admission| {
                click.admission == admission.client_id
                    && click.authority_session_epoch == admission.auth_provenance.session_generation
            })
        });
    if let Some(lease) = state.lease(request.seat).filter(|_| !follows_click) {
        let is_initiating_boundary = matches!(
            request.kind,
            sophia_protocol::InputEventKind::PointerButton { button, .. }
                if lease.initiating_button == Some(button)
                    && lease.initiating_device == Some(request.device)
        );
        return Ok(is_initiating_boundary.then_some(lease.identity));
    }
    let sophia_protocol::InputEventKind::PointerButton {
        button,
        pressed: true,
    } = request.kind
    else {
        return Ok(None);
    };
    let Some(admission) = admission else {
        return Ok(None);
    };
    let Some(output) = input_output else {
        return Ok(None);
    };
    if input_presentation_epoch == 0 {
        return Ok(None);
    }
    let candidate = ApplicationRouteLeaseCandidate {
        seat: request.seat,
        origin: sophia_engine::ApplicationRouteLeaseOrigin::PointerBoundary,
        target_surface: request.target_surface,
        admission: admission.client_id,
        scope: ApplicationRouteScope {
            profile: admission.namespace.profile,
            authority: admission.namespace.id,
        },
        authority_session_epoch: admission.auth_provenance.session_generation,
        binding: sophia_engine::ApplicationRouteLeaseBinding::Bound { output, revision: input_presentation_epoch },
        initiating_device: Some(request.device),
        initiating_button: Some(button),
    };
    let lease = if follows_click {
        state.follow_finished_click(candidate)
    } else {
        state.begin_provisional(candidate)
    }
        .map_err(|error| format!("failed to begin application route lease: {error:?}"))?;
    Ok(Some(lease.identity))
}
