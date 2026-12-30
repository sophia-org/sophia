// Readiness and deadline selection for a Session owner with no runnable work.
{
    // A worker replaced during this pass gets the wake before the
    // owner sleeps on it. Attaching rings once, ending this wait.
    if let Some(wm) = wm_session.as_ref() {
        wm.attach_owner_wake(&owner_notifier);
    }
    let held: OwnerHeldWork = include!("owner_held_work.rs");
    let now = Instant::now();
    use owner_wake::WaitReason as R;
    let mut plan = authority_wait_plan(
        physical_input.is_some(),
        !config.normal_session,
        held,
        routed_input_motion_held_since
            .map(|since| (since + primary_frame_interval).saturating_duration_since(now)),
        cursor_updates.dirty,
        session_controls.pending_len() != 0
            || explicit_pointer_grabs.pending() != 0,
    );
    #[cfg(feature = "experimental-shell-capture")]
    if let Some(wait) = native_scanout.as_ref().and_then(|native| native.shell_capture_maintenance_wait()) {
        plan.cap(wait, R::NativeDeadline);
    }
    plan.cap(
        runtime.as_ref().map_or(plan.timeout, |r| {
            r.frame_deadline_cap_wait(now, plan.timeout)
        }),
        R::FrameDeadline,
    );
    plan.cap(present_clocks.cap_wait(now, plan.timeout), R::Present);
    if let Some(deadline) = native_wait.deadline {
        plan.cap(deadline.saturating_duration_since(now), R::NativeDeadline);
    }
    // Held, hold decisions and sequence timeouts use the same owner clock
    // as routing and per-turn service. Only an actual deadline caps idle;
    // the registry or an open chord alone never requires polling.
    let shortcut = shortcut_wait_cap(
        wm_session.as_ref().and_then(|wm| wm.shortcuts.as_ref()),
        u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
        plan.timeout,
    );
    plan.cap(shortcut, R::Shortcut);
    if let Some(wait) = scripting.held_command.wait(
        u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
    ) {
        plan.cap(wait, R::Shortcut);
    }
    // Shell wires are served inline and cannot ring, so their own
    // readiness ends this wait. Each is subscribed only when the
    // next pass turns it: components are visited only while a
    // runtime exists. Records queued after a wire's last turn have
    // no descriptor and keep the short budget.
    let mut shell_wires = smallvec::SmallVec::<[rustix::event::PollFd<'_>; 64]>::new();
    let active_components = shell_components.as_ref().filter(|_| runtime.is_some());
    let mut component_waits = None;
    if let Some(shell) = metadata_shell.as_ref() {
        shell.visit_poll_fds(|fd| shell_wires.push(fd));
        plan.cap(shell.authentication_wait(now), R::ShellAuthentication);
    }
    if let Some(components) = active_components {
        component_waits = Some(components.subscribe_wait(&mut shell_wires));
        plan.cap(components.authentication_wait(now), R::ShellAuthentication);
    }
    cap_shell_output_wait(&mut plan, shell_feedback_due,
        shell_output_pending(metadata_shell.as_ref(), active_components));
    let mut relay_waits = smallvec::SmallVec::<[_; sophia_factotum::launch::MAX_DELEGATIONS]>::new();
    authenticated_launches.visit_relay_waits(shell_wires.len(), |fd| shell_wires.push(fd), |wait| relay_waits.push(wait));
    shell_wires.extend(metadata_broker.as_ref().and_then(LiveMetadataBroker::exit_wait_fd));
    let exit_waits = crate::live_session::supervisor_exit_wait::subscribe(
        wm_session.as_ref().and_then(LiveWmSession::steady_supervisor).into_iter().chain(
            shell_components.as_ref().into_iter().flat_map(|components| components.steady_supervisors()),
        ),
        &mut shell_wires,
    );
    // Last, since those before are known by their place.
    if let Some(agent) = &scripting.agent {
        agent.visit_poll_fds(|fd| shell_wires.push(fd));
        if let Some(wait) = agent.wait(now) {
            plan.cap(wait, R::Service);
        }
    }
    // Their deadlines are seconds long, which the maintenance budget covers.
    if let Some(services) = services.as_ref() {
        services.visit_poll_fds(|fd| shell_wires.push(fd));
    }
    if let Some(components) = active_components {
        components.visit_service_poll_fds(|fd| shell_wires.push(fd));
    }
    if let Some(wait) = layout.lock_focus.wait(now) {
        plan.cap(wait, R::Service);
    }
    if let Some(deadline) = authenticated_launches.relay_deadline() {
        plan.cap(deadline.saturating_duration_since(now), R::ShellAuthentication);
    }
    plan.cap(
        paced_repaint_wait_cap(primary_frame_pacer, paced_repaint_runnable, now, plan.timeout),
        R::Pacer,
    );
    owner_wake.plan_wait(plan);
    owner_wake.record_native_wait(held.frames, !native_wait.descriptors.is_empty());
    owner_wake.receive_observed(
        authority_receiver,
        plan.timeout,
        shell_wires,
        native_wait.descriptors.into_iter()
            .map(|fd| rustix::event::PollFd::from_borrowed_fd(fd, rustix::event::PollFlags::IN)),
        native_scanout.as_ref().map(LiveProductionNativeScanout::completion_progress),
        |fds, native| {
            next_quiet_card = native_wait.single_card.and_then(|card| card.observe(native));
            if let Some(waits) = component_waits { owner_wake.note_wait_causes(waits.observe(fds)); }
            for registration in relay_waits.drain(..) { registration.observe(fds); }
            exit_waits.observe(fds);
        },
    )?
}
