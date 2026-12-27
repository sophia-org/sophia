use super::*;

/// A device joined the seat, as the backend announced it: an opaque
/// identity and what it can do. Nothing here names hardware.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct DeviceArrival {
    pub(super) device: DeviceId,
    pub(super) keyboard: bool,
    pub(super) pointer: bool,
    pub(super) touch: bool,
    pub(super) origin: sophia_protocol::DeviceOrigin,
}

/// A device left the seat, and how many keys it was still holding: each of
/// those went to its client as a release, since the device that would have
/// released them is gone.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct DeviceRemoval {
    pub(super) device: DeviceId,
    pub(super) released: usize,
}

/// Everything a departed device leaves behind on the session's side of the
/// seat: its held client keys, its repeat, and its share of every chord.
/// Runs in the ordered loop, so a key from another device later in the
/// same batch already sees the departed device's modifiers released.
#[allow(clippy::too_many_arguments)]
pub(super) fn release_departed_device(
    device: DeviceId,
    client_keys: &mut SessionClientKeyState,
    input_sender: &impl RoutedInputIngress,
    ingress_saturation: &mut RoutedInputIngressSaturation,
    modifiers: &mut FrontendKeyMapper,
    key_repeat: &mut KeyRepeatState,
    virtual_terminal_chord: &mut VirtualTerminalChordState,
    emergency_chord: &mut EmergencyChordState,
    keyboard_coverage: &mut PhysicalKeyboardCoverage,
    next_input_delivery: &mut u64,
    time_msec: u64,
    deliveries: &mut Vec<AuthorityInputDeliveryId>,
) -> Result<DeviceRemoval, Box<dyn std::error::Error>> {
    key_repeat.cancel_device(device);
    virtual_terminal_chord.forget_device(device);
    // The session's chord is armed from the start, so a departure can only
    // ever complete an arming that already happened; it cannot trigger.
    let _ = emergency_chord.forget_device(device);
    keyboard_coverage.forget_device(device);
    let mut held = Vec::new();
    client_keys.copy_device_keys(device, &mut held);
    let mut owed = Vec::new();
    let released = flush_copied_client_pressed_keys(
        client_keys,
        &held,
        &mut owed,
        input_sender,
        ingress_saturation,
        modifiers,
        next_input_delivery,
        time_msec,
    )?;
    deliveries.extend(owed);
    Ok(DeviceRemoval { device, released })
}

/// A button that began the seat's lease is still down and its device can no
/// longer say so: the device left, or the session is about to switch away
/// (t390). The client that took the press is owed its ButtonRelease, as a
/// departed keyboard's client is owed its key releases: an ordinary release
/// inside the lease, to the lease's own target, at the pointer's last
/// position. It is not a cancel; over the pressed control it completes a click.
///
/// `device` limits it to the device that pressed; `None` is whichever did.
/// Once per lease: `settle_boundary` ends the debt, as the physical release
/// does when it arrives first, and makes a later physical release droppable.
// shortcut: only the lease's initiating button is released, not another button the device also held; track held buttons per device if that shows up.
#[allow(clippy::too_many_arguments)]
pub(in crate::live_session) fn release_held_pointer_button(
    device: Option<DeviceId>,
    seat: SeatId,
    leases: Option<&mut ApplicationRouteLeaseState>,
    position: Option<sophia_protocol::Point>,
    input_layers: &[LayerSnapshot],
    input_projections: Option<&[sophia_backend_live::LivePresentedInputProjection]>,
    input_sender: &impl RoutedInputIngress,
    ingress_saturation: &mut RoutedInputIngressSaturation,
    next_input_delivery: &mut u64,
    time_msec: u64,
    deliveries: &mut Vec<AuthorityInputDeliveryId>,
) -> Result<bool, Box<dyn std::error::Error>> {
    let Some(state) = leases else {
        return Ok(false);
    };
    let Some(lease) = state.lease(seat) else {
        return Ok(false);
    };
    let (Some(button), Some(held_by), Some(global)) =
        (lease.initiating_button, lease.initiating_device, position)
    else {
        return Ok(false);
    };
    if device.is_some_and(|device| device != held_by) || state.boundary_settled(lease.identity) {
        return Ok(false);
    }
    let device = held_by;
    // The lease's own output, which need not be the one the pointer is on.
    let output = match lease.binding {
        sophia_engine::ApplicationRouteLeaseBinding::Bound { output, .. } => Some(output),
        sophia_engine::ApplicationRouteLeaseBinding::AwaitingPresentation {
            pinned_output, ..
        } => pinned_output,
    };
    let input_layers = input_projections
        .and_then(|projections| projections.iter().find(|p| Some(p.output) == output))
        .map_or(input_layers, |projection| projection.layers.as_slice());
    let event = sophia_protocol::InputEventPacket {
        // As a synthesized key release does, here and in its capacity class.
        serial: *next_input_delivery,
        seat,
        device,
        time_msec,
        kind: sophia_protocol::InputEventKind::PointerButton {
            button,
            pressed: false,
        },
        global_position: Some(global),
        target_surface: None,
        local_position: None,
    };
    let route =
        sophia_engine::route_scene_surface_for_input(&event, input_layers, lease.target_surface);
    let Ok(request) = sophia_engine::routed_input_request_from_physical_event(&event, &route)
    else {
        return Ok(false);
    };
    let delivery = AuthorityInputDeliveryId::from_raw(*next_input_delivery);
    *next_input_delivery = next_input_delivery
        .checked_add(1)
        .ok_or("live-session input delivery ID exhausted")?;
    if !route_bounded_input(
        input_sender,
        AuthorityRoutedInput {
            request,
            route_lease: Some(lease.identity),
            delivery: Some(delivery),
            mode: AuthorityRoutedInputMode::Deliver,
            origin: sophia_protocol::AuthorityRoutedInputOrigin::Physical,
            seat_layout: None,
        },
        sophia_protocol::CapacityClass::TerminatingBoundary,
        ingress_saturation,
    )? {
        return Ok(false);
    }
    state.settle_boundary(lease.identity, true);
    deliveries.push(delivery);
    Ok(true)
}

/// A requested switch to another VT, before its receipt drain (t390): motion
/// still buffered goes first, then the held button's release, which is tracked
/// behind the release barrier as the key releases are. The epoch advance that
/// follows the drain would otherwise overtake it.
#[allow(clippy::too_many_arguments)]
pub(in crate::live_session) fn release_held_pointer_button_before_switch(
    seat: SeatId,
    leases: &mut ApplicationRouteLeaseState,
    position: Option<sophia_protocol::Point>,
    input_layers: &[LayerSnapshot],
    input_projections: Option<&[sophia_backend_live::LivePresentedInputProjection]>,
    coalescer: &mut sophia_engine::RoutedInputCoalescer,
    motion_held_since: &mut Option<std::time::Instant>,
    client_routes: &AuthorityClientSurfaceRoutes,
    input_output: Option<sophia_protocol::OutputId>,
    input_presentation_epoch: u64,
    input_sender: &FrontendInput,
    saturation: &mut RoutedInputIngressSaturation,
    input_delivery: &mut InputDeliveryState,
    release_barrier: &mut BTreeSet<AuthorityInputDeliveryId>,
    time_msec: u64,
) -> Result<(), Box<dyn std::error::Error>> {
    if leases.lease(seat).is_none_or(|lease| {
        lease.initiating_button.is_none() || leases.boundary_settled(lease.identity)
    }) {
        return Ok(());
    }
    let mut report = PhysicalInputRouteReport::default();
    if let Some(flush) =
        coalescer.flush_barrier(sophia_engine::RoutedInputFlushReason::GrabChanged)
    {
        *motion_held_since = None;
        deliver_coalesced_inputs(
            flush,
            input_sender,
            &mut input_delivery.next,
            Some(&mut *leases),
            client_routes,
            input_output,
            input_presentation_epoch,
            &mut report,
        )?;
    }
    let mut release = Vec::new();
    release_held_pointer_button(
        None,
        seat,
        Some(leases),
        position,
        input_layers,
        input_projections,
        input_sender,
        &mut report.ingress_saturation,
        &mut input_delivery.next,
        time_msec,
        &mut release,
    )?;
    saturation.merge(report.ingress_saturation);
    input_delivery.events_expected = input_delivery
        .events_expected
        .saturating_add(report.deliveries.len() + release.len());
    input_delivery.track(input_sender, report.deliveries.iter().copied(), false)?;
    input_delivery.track(input_sender, release.iter().copied(), true)?;
    release_barrier.extend(release);
    Ok(())
}

/// Says what the pass did to the seat's devices, once per fact: every
/// arrival with what it can do, every departure with what it released, and
/// the first key from each device. Only opaque identities appear here.
pub(super) fn announce_device_lifecycle(
    report: &PhysicalInputRouteReport,
    udev_managed: bool,
    devices_keyed: &mut std::collections::BTreeSet<DeviceId>,
) -> std::io::Result<()> {
    if report.devices_added.is_empty()
        && report.devices_removed.is_empty()
        && report.devices_keyed.is_empty()
    {
        return Ok(());
    }
    let source = if udev_managed { "udev" } else { "paths" };
    for arrival in &report.devices_added {
        crate::session_println!(
            "sophia_live_session_input_device schema=1 status=added device={} keyboard={} pointer={} touch={} virtual={} source={source}",
            arrival.device.raw(),
            arrival.keyboard,
            arrival.pointer,
            arrival.touch,
            arrival.origin != sophia_protocol::DeviceOrigin::Hardware,
        );
    }
    for removal in &report.devices_removed {
        crate::session_println!(
            "sophia_live_session_input_device schema=1 status=removed device={} released={}",
            removal.device.raw(),
            removal.released,
        );
        if removal.released != 0 {
            crate::session_println!(
                "sophia_live_session_keys schema=1 status=released reason=device_removed device={} count={}",
                removal.device.raw(),
                removal.released,
            );
        }
    }
    for device in &report.devices_keyed {
        if devices_keyed.insert(*device) {
            crate::session_println!(
                "sophia_live_session_input_device schema=1 status=key_observed device={}",
                device.raw(),
            );
        }
    }
    use std::io::Write as _;
    std::io::stdout().flush()
}
