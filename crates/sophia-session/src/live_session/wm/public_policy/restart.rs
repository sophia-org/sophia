/// Restarts after 0, 0.5 and 1 s; the failure after the third gives up.
const WM_RESTART_POLICY: RestartPolicy = RestartPolicy {
    max_attempts: 3,
    initial_backoff: Duration::from_millis(500),
    max_backoff: Duration::from_secs(1),
};

/// How long a window manager runs with an accepted configuration before its
/// failures count from the first again, so that failures hours apart do not add
/// up. As for the shell's components. Accepting alone is not enough: one that
/// is accepted and crashes each time would restart without end.
const WM_HEALTHY_TENURE: Duration = Duration::from_secs(60);

const RESTARTS_USED_UP: &str = "public WM restarts are used up";

/// With the reason why there was a restart at all, if it was the configuration.
fn restart_failure(error: &str, rejection: Option<&str>) -> String {
    match rejection {
        Some(rejection) => format!("{error}; the window manager's configuration was rejected: {rejection}"),
        None => error.to_owned(),
    }
}

impl LivePublicPolicyState {
    /// Nothing that was asked of a window manager is asked of the next one.
    fn forget_requests(&mut self) {
        self.cycle_submitted = false;
        self.in_flight_request = None;
        self.in_flight_source = None;
        self.staged = None;
        self.prepared = None;
        self.pending_operation = None;
        self.expected_operation_slot = None;
        self.deferred_command = None;
        self.queue.clear();
        self.pending_dirty_outputs.clear();
    }
}

type CommittedSessionAction = (TransactionId, WmSessionAction, Option<SurfaceId>);

/// See `input_without_a_monitor`.
#[derive(Debug, PartialEq)]
enum InputWithoutMonitor {
    Pass,
    Logout(CommittedSessionAction),
    Dropped,
}

impl LiveWmSession {
    /// What this end of the process is to the restart budget.
    fn restart_event(&mut self) -> SupervisorEvent {
        let healthy = self.accepted_at.take().is_some_and(|at| at.elapsed() >= WM_HEALTHY_TENURE);
        if std::mem::take(&mut self.restart_asked) {
            return SupervisorEvent::StartRequested;
        }
        if healthy {
            let (state, _) = update_supervisor(
                self.supervisor_state.clone(), SupervisorEvent::ProcessHealthy, self.restart_policy,
            );
            self.supervisor_state = state;
        }
        SupervisorEvent::ProcessExited
    }

    /// Windows, focus and input stay as they are, and nobody starts a window
    /// manager until somebody asks for it.
    fn go_on_without_window_manager(&mut self, error: &str) {
        self.degraded = true;
        self.force_transport_restart = false;
        if let Some(public) = self.public.as_mut() {
            public.forget_requests();
        }
        let restarts = self.supervisor_state.restart_attempts;
        self.profile_report.window_manager_stopped(restarts, error);
        crate::session_eprintln!(
            "sophia_live_wm schema=4 status=degraded failure_code={} restarts={restarts} preserved_layout=true",
            crate::diagnostics::WM_STOPPED,
        );
        // No `sophia_` record, so the stored log keeps none of the names.
        crate::session_eprintln!("Session: no window manager runs: {error}");
    }

    /// The outputs changed and the window manager, which runs, did not say
    /// where the windows go. They stay where they were until it does.
    fn go_on_without_an_answer(&mut self) {
        self.profile_report.window_manager_silent();
        crate::session_eprintln!("sophia_live_wm schema=4 status=silent preserved_layout=true");
    }

    /// What a key of the last accepted profile does while no window manager
    /// runs that would ask Session for it. Only what brings one back or ends
    /// the session; the others stay withheld.
    fn session_key_without_window_manager(
        &mut self,
        action: WmActionId,
    ) -> Result<Option<CommittedSessionAction>, Box<dyn std::error::Error>> {
        if !self.degraded {
            return Ok(None);
        }
        match self.session_key(action) {
            Some(WmSessionAction::RestartWm | WmSessionAction::Logout) => self.take_session_key(action),
            _ => Ok(None),
        }
    }

    /// What Session itself does for a key of the last accepted profile.
    fn session_key(&self, action: WmActionId) -> Option<WmSessionAction> {
        let public = self.public.as_ref()?;
        let slot = public.accepted_configuration.as_ref().and_then(|configuration| {
            configuration.actions.iter().find(|known| known.action == action)?.session_operation_slot
        });
        public
            .session_operations
            .iter()
            .find(|operation| Some(operation.slot) == slot)
            .and_then(|operation| public.operation_actions.get(&operation.token).copied())
    }

    /// The same, to be carried out now without asking the window manager.
    fn take_session_key(
        &mut self,
        action: WmActionId,
    ) -> Result<Option<CommittedSessionAction>, Box<dyn std::error::Error>> {
        let Some(session_action) = self.session_key(action) else {
            return Ok(None);
        };
        let public = self.public.as_mut().ok_or("session key has no transaction owner")?;
        Ok(Some((public.mint_transaction()?, session_action, None)))
    }

    /// What an input still does while no monitor is there, when nobody sees what
    /// it would change: a key locks or logs out, and an open chord may end.
    /// Every other one is refused, so nothing of it acts or repeats later.
    fn input_without_a_monitor(
        &mut self,
        input: PhysicalPolicyInput,
    ) -> Result<InputWithoutMonitor, Box<dyn std::error::Error>> {
        let action = match input {
            PhysicalPolicyInput::Chord(sophia_engine::WmChordEvent::Ended { .. }) => {
                return Ok(InputWithoutMonitor::Pass);
            }
            PhysicalPolicyInput::Action(action) => action,
            PhysicalPolicyInput::ChordAction(chorded) => {
                if let Some(ended) = chorded.refuse(self.shortcuts.as_mut()) {
                    self.enqueue_chord_event(ended)?;
                }
                chorded.action
            }
            _ => return Ok(InputWithoutMonitor::Dropped),
        };
        if physical_action_route(action) == PhysicalActionRoute::Lock {
            return Ok(InputWithoutMonitor::Pass);
        }
        if self.session_key(action) != Some(WmSessionAction::Logout) {
            return Ok(InputWithoutMonitor::Dropped);
        }
        Ok(self
            .take_session_key(action)?
            .map_or(InputWithoutMonitor::Dropped, InputWithoutMonitor::Logout))
    }

    /// The supervisor while the next `poll_public_restart` reaches its
    /// ordinary reap with no restart, proof or authentication in progress.
    fn steady_supervisor(&self) -> Option<&ProcessSupervisor> {
        let steady = !self.authenticated_restart_pending()
            && self.control_restart.is_none()
            && !self.degraded
            && !self.force_transport_restart
            && self.public.as_ref().is_none_or(|public| {
                public.proof_restart_checkpoint_before.is_none()
            });
        steady.then_some(&self.supervisor)
    }

    fn poll_public_restart(
        &mut self,
        layout: &mut PersistentLiveLayout,
        output: sophia_engine::HeadlessOutput,
    ) -> Result<Option<LiveWmProposal>, Box<dyn std::error::Error>> {
        if self.authenticated_restart_pending() { return Ok(None); }
        if self.control_restart.is_some() {
            self.poll_control_restart(layout, output);
            return Ok(None);
        }
        if self.degraded {
            // Nobody answers these, and a full queue ends the session. A new
            // window manager is asked for everything again.
            if let Some(public) = self.public.as_mut() {
                public.queue.clear();
            }
            return Ok(None);
        }
        self.poll_public_proof_restart()?;
        let restart_requested = self.force_transport_restart;
        // Output has its own supervisor and physical settlement lifetime.
        let settlement_pending = layout.pending.as_ref()
            .is_some_and(|pending| pending.policy_settlement.is_some());
        // Steady service is rechecked here: the wait's registration cannot
        // excuse a reap once a restart, proof or settlement has begun.
        let process_exited = if self.steady_supervisor().is_some() && !settlement_pending {
            self.supervisor.poll_after_owner_wait()?
        } else {
            self.supervisor.poll()?
        }
        .is_some();
        match public_policy_restart_decision(
            restart_requested,
            process_exited,
            settlement_pending,
        ) {
            PublicPolicyRestartDecision::Idle => return Ok(None),
            PublicPolicyRestartDecision::AbortSettlement => {
                if let Some(public) = self.public.as_mut() {
                    public.fence_inspection(0, self.supervisor.peer_id());
                }
                if !process_exited {
                    if self.authentication.is_some() {
                        self.supervisor.request_termination()?;
                    } else {
                        self.supervisor.terminate()?;
                    }
                }
                let public = self.public.as_mut().expect("public WM state is present");
                public.worker.take();
                public.transport_unavailable = true;
                public.deferred_command = None;
                self.force_transport_restart = true;
                layout.force_pending_timeout();
                crate::session_println!(
                    "sophia_live_wm schema=4 status=settlement_aborting adapter={} reason=transport_lost preserved_layout=true",
                    public.wm_transport.wire_name(),
                );
                return Ok(None);
            }
            PublicPolicyRestartDecision::Restart => {}
        }
        if self.authentication.is_some() && !process_exited {
            self.supervisor.request_termination()?;
            if !self.supervisor.poll_termination()? {
                return Ok(None);
            }
        }
        if let Some(public) = self.public.as_mut() {
            public.fence_inspection(0, self.supervisor.peer_id());
        }
        if restart_requested && !process_exited {
            self.supervisor.terminate()?;
        }
        if self.desktop_reload.as_ref().is_some_and(|pending| pending.replacement_spec.is_none()) {
            self.pending_policy_launch_spec = self.rollback_desktop_reload();
        }
        let replacement = self.pending_policy_launch_spec.take().or_else(|| {
            self.desktop_reload.as_mut().and_then(|pending| pending.replacement_spec.take())
        });
        if let Some(spec) = replacement {
            self.supervisor = ProcessSupervisor::new(SupervisedProcessKind::WindowManager, spec);
        }
        // It is the reason for this restart and for no later one.
        let rejection = self.configuration_rejection.take();
        let mut public = self.public.take().expect("public WM state is present");
        public.worker.take();
        self.pending_policy_configuration = None;
        self.control_lifetime.take();
        for (_, ticket) in std::mem::take(&mut public.control_tickets) {
            ticket.finish(if ticket.dispatched() { sophia_protocol::ControlOutcome::Indeterminate } else { sophia_protocol::ControlOutcome::Stale });
        }
        let _ = public.reducer.disconnect(public.connection_epoch);
        // Retain the key ledger until replacement acceptance; never synthesize releases.

        self.force_transport_restart = false;
        self.restarts = self.restarts.saturating_add(1);
        let next_epoch = public.next_connection_epoch;
        public.next_connection_epoch = public
            .next_connection_epoch
            .checked_add(1)
            .ok_or("public WM connection epoch exhausted")?;
        let mut transport = bind_public_policy_transport(&public.directory, public.profile_key, public.wm_transport)?;
        let event = self.restart_event();
        let (state, command) = update_supervisor(
            self.supervisor_state.clone(),
            event,
            self.restart_policy,
        );
        self.supervisor_state = state;
        if let Some(auth) = self.authentication.as_mut() {
            let placeholder = ProcessSupervisor::new(self.supervisor.process(), self.supervisor.launch_spec().clone());
            let supervisor = std::mem::replace(&mut self.supervisor, placeholder);
            auth.pending = Some(WmAuthenticatedReplacement {
                supervisor: Some(supervisor), command, transport: Some(transport),
                epoch: next_epoch, startup: None, rejection,
            });
            public.transport_unavailable = true;
            public.configured = false;
            self.public = Some(public);
            return Ok(None);
        }
        let started = self.supervisor.apply(command).map_err(|error| format!("{error:?}"));
        let started = match started.and_then(|started| started.ok_or_else(|| RESTARTS_USED_UP.into())) {
            Ok(started) => started,
            Err(error) => {
                let error = restart_failure(&error, rejection.as_deref());
                if self.desktop_reload.is_some() {
                    self.public = Some(public);
                    self.pending_policy_launch_spec = self.rollback_desktop_reload();
                    self.force_transport_restart = true;
                    return Ok(None);
                }
                if self.committed == 0 {
                    return Err(error.into());
                }
                self.public = Some(public);
                self.go_on_without_window_manager(&error);
                return Ok(None);
            }
        };
        transport.authorize(&self.supervisor)?;
        let (state, _) = update_supervisor(self.supervisor_state.clone(), started, self.restart_policy);
        self.supervisor_state = state;
        let worker = start_public_policy_worker(
            transport, next_epoch, public.profile_key, public.native_presentation_capable,
            &self.supervisor, public.wm_filesystem_qids.clone(),
        )?;
        self.finish_public_restart(public, worker, next_epoch, layout, output)?;
        Ok(None)
    }

    fn finish_public_restart(
        &mut self,
        mut public: Box<LivePublicPolicyState>,
        worker: PolicyTransportWorker,
        next_epoch: u64,
        layout: &mut PersistentLiveLayout,
        output: sophia_engine::HeadlessOutput,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let pid = self.supervisor.peer_id().ok_or("restarted public WM has no supervised PID")?;
        crate::diagnostics::capture_process_identity("wm", pid, next_epoch);
        public.reducer.connect(next_epoch)?;
        public.worker = Some(worker);
        public.connection_epoch = next_epoch;
        // The old epoch's chords, credits and records go with it, once, here.
        self.chord_ledger.clear();
        if let Some(router) = self.shortcuts.as_mut() {
            router.reset_chords();
        }
        public.presentation_capture.revoke();
        public.presentation_input.revoke();
        public.presentation_receipts.clear();
        public.presentation_withdrawals.clear();
        public.presentation_withdrawal_pending = true;
        public.configured = false;
        public.negotiated = false;
        public.transport_ready = false;
        public.forget_requests();
        public.transport_unavailable = false;
        public.fence_inspection(next_epoch, self.supervisor.peer_id());
        public.actions.clear();
        // The restarted policy has answered nothing. Its predecessor's settled
        // answers do not bind it, and the epoch key alone would not release them
        // until the first commit of the new connection.
        layout.rearm_manage_settlements();
        let affected_outputs = public.all_outputs(output.id);
        public.queue.push_back(LivePublicPolicyCause {
            source: LiveWmProposalSource::Relayout,
            cause: sophia_protocol::PolicyRequestCause::SceneChanged,
            affected_outputs,
        });
        self.public = Some(public);
        crate::session_println!(
            "sophia_live_wm schema=4 status=restarted adapter={} epoch={next_epoch} restarts={} preserved_layout=true",
            self.policy_wire_name(), self.restarts
        );
        Ok(())
    }
}
