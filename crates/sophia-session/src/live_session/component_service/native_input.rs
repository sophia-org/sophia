//! Physical capture uses only the currently connected native transport focus.
use super::*;
use sophia_config::ShellComponentRole;

pub(in crate::live_session) fn synchronize_native_capture(
    components: &mut ShellComponentSession,
    catalog: &component_catalog::ComponentCatalog,
    capture: &mut sophia_engine::LauncherCapture,
    keyboard: &mut sophia_engine::LauncherKeyboard,
    repeat: &mut KeyRepeatState,
) -> Result<(), Box<dyn std::error::Error>> {
    // The catalog owns the request even before a launcher connects. It
    // settles at presentation, but the focus record may still need credit.
    let mut waiting = catalog.opening_pending();
    let mut binding = None;
    for (key, role) in components.connected_roles().into_iter().flatten() {
        if role == ShellComponentRole::ApplicationLauncher {
            binding = components.with_service(key, |service, transport| {
                let ShellComponentService::Launcher { content, .. } = service else {
                    return None;
                };
                // Closing can outlast the keyboard, even when Closed has no credit.
                let (opening, _) = transport.native_launcher_state()?;
                if !content.holds_opening(opening.opening) {
                    return None;
                }
                waiting = true;
                transport.native_launcher_focus()
            })?;
        }
    }
    keyboard.synchronize_native_focus(capture, binding);
    capture.wait_for_native_focus(waiting);
    if capture.blocks_application_keys() {
        repeat.cancel_all();
    }
    Ok(())
}

/// Whether a launcher has been told to open and has not closed. No other
/// component may hold a popout meanwhile.
pub(super) fn launcher_open(
    components: &mut ShellComponentSession,
) -> Result<bool, Box<dyn std::error::Error>> {
    let mut open = false;
    for (key, role) in components.connected_roles().into_iter().flatten() {
        if role == ShellComponentRole::ApplicationLauncher {
            open |= components
                .with_service(key, |_, transport| transport.native_launcher_state())?
                .is_some();
        }
    }
    Ok(open)
}

pub(in crate::live_session) fn dispatch_native_input(
    components: &mut ShellComponentSession,
    catalog: &mut component_catalog::ComponentCatalog,
    event: &sophia_engine::LauncherInputEvent,
) -> Result<bool, Box<dyn std::error::Error>> {
    let sophia_engine::LauncherInput::Native { binding, .. } = &event.input else {
        return Err("independent launcher received a legacy capture".into());
    };
    let Some((key, _)) = components
        .connected_roles()
        .into_iter()
        .flatten()
        .find(|(key, role)| {
            *role == ShellComponentRole::ApplicationLauncher && key.grant == binding.grant
        })
    else {
        return Ok(false);
    };
    let transaction = catalog.mint_transaction()?;
    let clock = rustix::time::clock_gettime(rustix::time::ClockId::Monotonic);
    let now_usec = u64::try_from(clock.tv_sec)?
        .checked_mul(1_000_000)
        .and_then(|s| s.checked_add(u64::try_from(clock.tv_nsec).ok()? / 1000))
        .ok_or("native capture clock overflow")?;
    let result = components.with_service(key, |service, transport| {
        let ShellComponentService::Launcher { content, .. } = service else {
            return Err(sophia_runtime::ShellTransportError::WrongActivation);
        };
        content.dispatch_capture(transport, event, transaction, now_usec)
    })?;
    match result {
        Ok(accepted) => Ok(accepted),
        Err(error) => {
            crate::session_eprintln!(
                "sophia_native_launcher schema=1 status=input_failed slot={} cause={} reason={error}",
                key.slot,
                crate::component_start_cause::service("input", Some(&error)),
            );
            components.stop_after_failure(key)?;
            Ok(false)
        }
    }
}
