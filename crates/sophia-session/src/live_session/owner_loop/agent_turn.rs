// An agent that the person let in by their key chord. After the lock and logout
// decisions of this pass, which end it.
{
    let LiveControlState { agent, service, catalog, signature, .. } = &mut *scripting;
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
        let x_windows = agent_access::x_windows::XWindows {
            routes: &layout.client_routes,
            managed: &|surface| {
                let toplevel = sophia_protocol::LayoutNodeKind::Toplevel;
                layout.is_policy_managed(surface)
                    && layout.layout_facts(surface).is_some_and(|facts| facts.kind == toplevel)
            },
        };
        agent.turn(service.as_ref(), ends, &config.applications.applications, windows, &x_windows, desktop.as_ref(), input_sender);
        // Whatever ends access has done so in the line above.
        agent.act(focus.focused_surface(seat), windows, &layout.client_routes, |act| {
            let public = ControlSignature::for_agent(*signature, wm_session.as_mut())?;
            match act {
                agent_access::Act::Policy(name) => {
                    if public.named_action(name).is_none() {
                        return Ok(agent_access::Handed::Unknown);
                    }
                    let command = sophia_protocol::ControlCommand {
                        owner: sophia_protocol::ControlOwner::Policy,
                        name: name.to_owned(),
                    };
                    let ticket = sophia_runtime::ControlTicket::by_session(catalog.generation, command)
                        .map_err(|error| error.to_string())?;
                    public.queue_action(ticket.clone());
                    Ok(agent_access::Handed::Waits(ticket))
                }
                // As the person's own shortcut, but for this window and not the focused one.
                agent_access::Act::Close(surface) => {
                    let client = layout.client_routes.client_for_surface(surface);
                    let transaction = public.mint_transaction().map_err(|error| error.to_string())?;
                    session_controls
                        .enqueue(
                            AuthorityClientControlCommand {
                                client: client.ok_or("no route")?,
                                command: AuthorityControlCommand::CloseSurface { transaction, surface },
                            },
                            Instant::now(),
                        )
                        .map_err(|error| format!("{error:?}"))?;
                    Ok(agent_access::Handed::Done)
                }
            }
        });
        let public = wm_session.as_ref().and_then(|wm| wm.public.as_ref());
        let mut screens = match (native_scanout.as_mut(), runtime.as_mut(), public) {
            (Some(native), Some(runtime), Some(public)) => Some(agent_access::picture::NativeScreens {
                native,
                runtime,
                scene,
                focused: public.reducer.scene().active_output,
            }),
            _ => None,
        };
        agent.picture(windows, &layout.client_routes, service.as_ref(), screens.as_mut());
    }
}
