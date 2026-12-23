// One-use headless trials. The simulated heads retire the remote trial's cover.
{
    // A disposable seat with no devices, native output or lock already in force.
    let unfit = logout_requested || config.native_scanout || native_scanout.is_some() || config.lock_provider.is_some()
        || config.input_seat.is_some() || !config.input_devices.is_empty()
        || !scripting.operator.as_ref().is_some_and(|s| s.is_disposable())
        || session_lock.holds_input();
    if scripting.operator_host.as_mut().is_some_and(|host| host.take_trial_lock()) {
        if unfit || outputs.len() != 1 {
            return Err("hold trial needs an unlocked disposable seat".into());
        }
        // Lock entry only. No cover is presented and nothing here can unlock.
        if take_seat_for_lock!("hold_trial", trial_display).is_none()
            || !session_lock.holds_input() || input_sender.frontend_sender().synthetic_admitted()
        {
            return Err("hold trial could not lock".into());
        }
        crate::session_eprintln!("operator_trial hold_lock=entered cover=none synthetic=closed");
    }
    if scripting.locked.is_none() && let Some(host) = scripting.operator_host.as_mut()
        && let Some(armed) = host.take_armed()?
    {
        let [one] = outputs.as_slice() else { return Err("remote trial needs one output".into()) };
        if unfit {
            return Err("remote trial needs an unused disposable seat".into());
        }
        let Some((epoch, _)) = take_seat_for_lock!("remote_trial", trial_display) else {
            return Err("remote trial could not lock".into());
        };
        let cover = sophia_engine::SessionLockCover::fill(epoch, SESSION_LOCK_FILL);
        scripting.locked = Some(armed.cover(cover, session_lock_input_epoch, *one,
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
