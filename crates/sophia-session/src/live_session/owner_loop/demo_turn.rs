// The approved steps of a login's agent, once their notice is on every screen.
if let (Some(host), Some(operator)) = (&mut scripting.operator_host, &mut scripting.operator)
    && !operator.is_disposable()
{
    let viewports = runtime.as_ref().map(|runtime| runtime.logical_viewports());
    let desktop = runtime.as_ref().zip(viewports.as_deref()).and_then(|(runtime, viewports)| {
        let public = wm_session.as_ref()?.public.as_ref()?;
        if session_lock.holds_input()
            || public.reducer.presentation_publication().is_some()
            || !operator.needs_notice()
        {
            return None;
        }
        Some(demo_window::DemoDesktop {
            routes: &layout.client_routes,
            focused: &focus,
            committed: runtime.committed_surfaces(),
            heads: runtime.input_projections(),
            viewports,
            leases: &application_route_leases,
        })
    });
    host.demo_turn(operator, application_launches.native_windows(), desktop.as_ref(), input_sender);
}
