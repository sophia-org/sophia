use super::*;
use crate::session_lock_input::{SessionLockInput, SessionLockKeyOutcome};

/// Forget desktop key state before its releases become private lock input.
/// Cancelling chords alone keeps the router's down-key ledger. No lock-time
/// event may be replayed into either desktop keyboard to repair that ledger.
pub(super) fn reset_desktop_keyboard_for_lock(
    seat: SeatId,
    shortcuts: Option<&mut WmShortcutRouter>,
    modifiers: &mut FrontendKeyMapper,
    launcher_keyboard: &mut sophia_engine::LauncherKeyboard,
) {
    if let Some(shortcuts) = shortcuts {
        shortcuts.clear_seat(seat);
    }
    // Release both sides even when a shortcut or capture consumed the press
    // before it entered the client ledger. Keep CapsLock and NumLock intact.
    for keycode in [42, 54, 29, 97, 56, 100] {
        let _ = modifiers.map_evdev_key(keycode, false);
    }
    launcher_keyboard.reset_pressed();
}

/// Physical input while the session lock holds the seat.
///
/// Keys go to the lock alone, after the VT and emergency recognizers, and
/// pointer input goes nowhere. A release can settle a button held before
/// lock. The report omits key counts and times, which could describe the
/// secret. Devices still arrive and leave as they do
/// unlocked, so a departing keyboard releases what it held in every
/// recognizer. Nothing here reaches the X frontend, the WM, a shell or a
/// launcher.
#[allow(clippy::too_many_arguments)]
pub(super) fn route_locked_input(
    events: Vec<sophia_protocol::InputEventPacket>,
    lock: &mut SessionLockInput,
    client_keys: &mut SessionClientKeyState,
    input_sender: &impl RoutedInputIngress,
    modifiers: &mut FrontendKeyMapper,
    key_repeat: &mut KeyRepeatState,
    emergency_chord: &mut EmergencyChordState,
    virtual_terminal_chord: &mut VirtualTerminalChordState,
    keyboard_coverage: &mut PhysicalKeyboardCoverage,
    content_captures: &mut sophia_engine::ContentCaptureState,
    next_input_delivery: &mut u64,
    now_msec: u64,
) -> Result<PhysicalInputRouteReport, Box<dyn std::error::Error>> {
    let mut report = PhysicalInputRouteReport::default();
    for event in events {
        if !matches!(event.kind, sophia_protocol::InputEventKind::Key { .. }) {
            report.events = report.events.saturating_add(1);
        }
        match event.kind {
            sophia_protocol::InputEventKind::Key { keycode, pressed } => {
                match lock.observe_key(
                    event.device,
                    keycode,
                    pressed,
                    event.time_msec,
                    emergency_chord,
                    virtual_terminal_chord,
                ) {
                    SessionLockKeyOutcome::Consumed => {}
                    SessionLockKeyOutcome::EmergencyExit => report.emergency_exit = true,
                    SessionLockKeyOutcome::VirtualTerminal {
                        terminal,
                        trigger,
                        modifiers,
                    } => {
                        keyboard_coverage.observe_virtual_terminal(terminal);
                        report.virtual_terminal = Some(terminal);
                        report.virtual_terminal_trigger_keycode = Some(trigger);
                        report.virtual_terminal_modifier_keycodes = modifiers;
                    }
                }
            }
            sophia_protocol::InputEventKind::DeviceAdded {
                keyboard,
                pointer,
                touch,
                origin,
            } => report.devices_added.push(DeviceArrival {
                device: event.device,
                keyboard,
                pointer,
                touch,
                origin,
            }),
            sophia_protocol::InputEventKind::DeviceRemoved => {
                content_captures.remove_device(event.device);
                lock.remove_device(event.device);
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
            sophia_protocol::InputEventKind::PointerMotion
            | sophia_protocol::InputEventKind::PointerButton { .. }
            | sophia_protocol::InputEventKind::PointerAxis { .. } => {
                if let sophia_protocol::InputEventKind::PointerButton {
                    button,
                    pressed: false,
                } = event.kind
                {
                    content_captures.observe_covered_release(event.seat, event.device, button);
                }
                report.pointer_events = report.pointer_events.saturating_add(1);
            }
        }
    }
    Ok(report)
}
