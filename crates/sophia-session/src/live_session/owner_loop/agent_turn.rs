// An agent that the person let in by their key chord. After the lock and logout
// decisions of this pass, which end it.
{
    let LiveControlState { agent, service, .. } = &mut *scripting;
    if let Some(agent) = agent {
        let ends = if logout_requested || session_quiescence.is_some() {
            Some("logout")
        } else if session_lock.holds_input() {
            Some("lock")
        } else {
            None
        };
        let viewports = runtime.as_ref().map(|runtime| runtime.logical_viewports());
        let desktop = runtime.as_ref().zip(viewports.as_deref()).and_then(|(runtime, viewports)| {
            let public = wm_session.as_ref()?.public.as_ref()?;
            if !agent.is_on() || public.reducer.presentation_publication().is_some() {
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
        let windows = application_launches.native_windows();
        agent.turn(service.as_ref(), ends, &config.applications.applications, windows, desktop.as_ref(), input_sender);
    }
}
