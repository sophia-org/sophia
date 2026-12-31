use super::*;

/// Physical input while Session asks its question.
///
/// Keys and buttons go to the question alone, after the VT and emergency
/// recognizers. The pointer still moves, so that a person can click an answer.
/// Only the local poller's events arrive here, never one that a client made.
#[allow(clippy::too_many_arguments)]
pub(super) fn route_question_input(
    events: Vec<sophia_protocol::InputEventPacket>,
    open: &mut open_question::OpenQuestion,
    client_keys: &mut SessionClientKeyState,
    input_sender: &impl RoutedInputIngress,
    modifiers: &mut FrontendKeyMapper,
    key_repeat: &mut KeyRepeatState,
    emergency_chord: &mut EmergencyChordState,
    virtual_terminal_chord: &mut VirtualTerminalChordState,
    keyboard_coverage: &mut PhysicalKeyboardCoverage,
    content_captures: &mut sophia_engine::ContentCaptureState,
    pointer: &mut SessionPointerPlacement,
    next_input_delivery: &mut u64,
    now_msec: u64,
) -> Result<PhysicalInputRouteReport, Box<dyn std::error::Error>> {
    use sophia_protocol::InputEventKind;
    let mut report = PhysicalInputRouteReport::default();
    for mut event in events {
        report.events = report.events.saturating_add(1);
        match event.kind {
            InputEventKind::Key { keycode, pressed } => {
                match virtual_terminal_chord.observe_at_device(
                    event.device,
                    keycode,
                    pressed,
                    event.time_msec,
                ) {
                    VirtualTerminalChordAction::Pass => {}
                    VirtualTerminalChordAction::Consume => continue,
                    VirtualTerminalChordAction::Activate(terminal) => {
                        keyboard_coverage.observe_virtual_terminal(terminal);
                        report.virtual_terminal = Some(terminal);
                        report.virtual_terminal_trigger_keycode = Some(keycode);
                        report.virtual_terminal_modifier_keycodes =
                            virtual_terminal_chord.pressed_modifier_keycodes_for(event.device);
                        continue;
                    }
                }
                if emergency_chord.observe_at_device(event.device, keycode, pressed)
                    == EmergencyChordAction::Triggered
                {
                    report.emergency_exit = true;
                    continue;
                }
                open.question.key(event.device, keycode, pressed);
            }
            InputEventKind::PointerMotion => {
                report.pointer_events = report.pointer_events.saturating_add(1);
                report.pointer_cursor_target = Some((event.device, None));
                let (_, placement) =
                    place_pointer_event_for_routing(&mut event, None, &[], pointer, false, Some(content_captures));
                record_pointer_boundary_placement(&mut report, event.kind, placement);
            }
            InputEventKind::PointerButton { button, pressed } => {
                report.pointer_events = report.pointer_events.saturating_add(1);
                report.pointer_buttons_observed = report.pointer_buttons_observed.saturating_add(1);
                if !pressed {
                    content_captures.observe_covered_release(event.seat, event.device, button);
                }
                open.question.button(
                    event.device,
                    button,
                    pressed,
                    pointer.position(),
                    &open.screens,
                );
            }
            InputEventKind::PointerAxis { .. } => {
                report.pointer_events = report.pointer_events.saturating_add(1);
                report.pointer_axes_observed = report.pointer_axes_observed.saturating_add(1);
            }
            InputEventKind::DeviceAdded {
                keyboard,
                pointer,
                touch,
                origin,
            } => {
                if origin == sophia_protocol::DeviceOrigin::Hardware {
                    open.question.add_hardware(event.device);
                }
                report.devices_added.push(DeviceArrival {
                    device: event.device,
                    keyboard,
                    pointer,
                    touch,
                    origin,
                });
            }
            InputEventKind::DeviceRemoved => {
                content_captures.remove_device(event.device);
                open.question.remove_device(event.device);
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
        }
    }
    Ok(report)
}
