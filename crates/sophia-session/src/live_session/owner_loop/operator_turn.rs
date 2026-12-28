// Disposable driver work after indicator and revocation checks in wm_phase.
if let (Some(host), Some(operator)) = (&mut scripting.operator_host, &mut scripting.operator)
    && operator.is_disposable()
    && (trial_display.is_some() || native_scanout.is_some())
{
    let driver_scene = runtime.as_ref().and_then(|runtime| {
        let public = wm_session.as_ref()?.public.as_ref()?;
        if session_lock.holds_input() || public.reducer.presentation_publication().is_some() {
            return None;
        }
        let head = crate::operator::DriverScene::single_head(runtime.input_projections())?;
        Some(crate::operator::DriverScene {
            routes: &layout.client_routes,
            focused: &focus,
            committed: runtime.committed_surfaces(),
            head,
            keyboard_grab: None,
            pointer_grab: None,
            shared_groups: false,
        })
    });
    #[cfg(feature = "operator-trial")]
    if operator.needs_notice() && host.needs_disposable_capture()
        && driver_scene.is_some() && native_scanout.is_none()
        && let (Some(runtime), [output]) = (runtime.as_ref(), outputs.as_slice())
    {
        let frame = runtime.compose_disposable_capture(scene, *output)?;
        host.composed(runtime.input_projections(), Some(&frame));
    }
    host.window_turn(operator, driver_scene);
    #[cfg(feature = "operator-trial")]
    if host.disposable_complete() {
        logout_requested = true;
    } else if native_scanout.is_some() && host.take_trial_lock() {
        begin_session_lock!("seat_check");
    }
}
