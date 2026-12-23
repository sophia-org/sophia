// One-use headless trial. The simulated heads retire this Session's cover.
{
    if scripting.locked.is_none() && let Some(host) = scripting.operator_host.as_mut()
        && let Some(armed) = host.take_armed()?
    {
        let [one] = outputs.as_slice() else { return Err("remote trial needs one output".into()) };
        if logout_requested || config.native_scanout || native_scanout.is_some() || config.lock_provider.is_some()
            || config.input_seat.is_some() || !config.input_devices.is_empty()
            || !scripting.operator.as_ref().is_some_and(|s| s.is_disposable())
            || session_lock.holds_input()
        {
            return Err("remote trial needs an unused disposable seat".into());
        }
        portal_fence.block();
        let Ok(crate::session_lock::SessionLockStart::Started(_)) = session_lock.lock() else {
            return Err("remote trial could not lock".into());
        };
        input_sender.set_synthetic_admitted(false);
        advance_application_epoch!()?;
        session_lock_input_epoch = application_route_leases.control_epoch();
        scripting.locked = Some(armed.cover(&session_lock, session_lock_input_epoch, *one,
            runtime.as_mut().ok_or("missing trial runtime")?, scene)?);
    }
    if let Some(owner) = &mut scripting.locked {
        if logout_requested || wm_session.as_ref().and_then(|wm| wm.public.as_ref())
            .is_none_or(|p| p.reducer.presentation_publication().is_some())
        {
            owner.stop();
        }
        if owner.turn(operator_trial::LockedTurn {
            lock: &session_lock, catalog: &scripting.catalog,
            input: input_sender, runtime: runtime.as_mut().ok_or("trial runtime lost")?,
            scene, routes: &layout.client_routes, focus: &focus,
        })? {
            scripting.locked.take();
        } else if owner.advance_after_loss() {
            advance_application_epoch!()?;
        }
    }
}
