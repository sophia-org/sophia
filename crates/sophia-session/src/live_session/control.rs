struct NativeOperatorDisplay<'a> {
    runtime: &'a mut LiveProductionVisualRuntime,
    native: &'a mut LiveProductionNativeScanout,
    scene: &'a LiveProductionCpuScene,
}

impl crate::operator::OperatorDisplay for NativeOperatorDisplay<'_> {
    fn set_notice(&mut self, notice: Option<sophia_backend_live::LiveSessionNotice>) -> std::io::Result<()> {
        self.runtime.set_session_notice(notice, self.scene, self.native)
            .map_err(|e| std::io::Error::other(e.to_string()))
    }

    fn presented(&mut self) -> Option<sophia_backend_live::PresentedSessionNotice<'_>> {
        self.runtime.presented_session_notice(self.native)
    }
}

/// Trusted in-process owner. Only Session startup can supply one. No
/// configuration, control ticket or application can install an owner.
trait OperatorHost {
    #[cfg(feature = "operator-trial")]
    fn take_armed(&mut self) -> Result<Option<Box<operator_trial::Armed>>, Box<dyn std::error::Error>> {
        Ok(None)
    }
    /// Supplied lock request for a held-input check. Lock entry only.
    #[cfg(feature = "operator-trial")]
    fn take_trial_lock(&mut self) -> bool { false }
    fn unavailable(&mut self) {}
    #[cfg(feature = "operator-trial")]
    fn command_queued(&mut self, _seat: &mut crate::operator::AuthenticatedSeat) {}
    #[cfg(feature = "operator-trial")]
    fn disposable_complete(&self) -> bool { false }
    #[cfg(feature = "operator-trial")]
    fn needs_disposable_capture(&self) -> bool { false }
    fn namespace_capabilities(&self) -> NamespaceCapabilities {
        NamespaceCapabilities::NONE
    }
    fn disposable_display(&self) -> Option<Box<dyn crate::operator::OperatorDisplay>> {
        None
    }
    fn validate(&self, config: &PersistentXtermSessionConfig) -> Result<(), Box<dyn std::error::Error>>;
    fn connect(
        &mut self,
        launches: &mut crate::launch_authentication::LaunchCoordinator,
        namespace: sophia_protocol::NamespaceId,
        registry: &Arc<Mutex<NamespaceRegistry>>,
        wake: sophia_wake::Notifier,
    ) -> Result<crate::operator::AuthenticatedSeat, Box<dyn std::error::Error>>;
    #[cfg(feature = "operator-trial")]
    fn attach_x(&mut self, _broker: &sophia_x_authority::XServerFrontendRouteBroker) {}
    fn window_driver(&mut self) -> Option<&mut sophia_9p_authority::driver::DriverService> {
        None
    }
    #[cfg(feature = "operator-trial")]
    fn launch_turn(
        &mut self,
        _seat: &mut crate::operator::AuthenticatedSeat,
        _config: &PersistentXtermSessionConfig,
        _turn: &mut ApplicationLaunchTurn<'_>,
        _children: &mut Vec<ManagedSessionChild>,
        _stopping: bool,
    ) {}
    #[cfg(feature = "operator-trial")]
    fn attach_native(
        &mut self,
        _control: &mut crate::session_control::FrontendControl,
        _batches: std::sync::mpsc::SyncSender<AuthorityObservedTransactionBatch>,
        _acks: std::sync::mpsc::SyncSender<AuthorityClientControlAck>,
        _portal: sophia_portal::execution_fence::PortalExecutionFence,
    ) {}
    fn composed(
        &mut self,
        _heads: &[sophia_backend_live::LivePresentedInputProjection],
        _frame: Option<&sophia_renderer_live::LiveCpuComposedFrame>,
    ) {}
    fn window_turn(
        &mut self,
        _seat: &mut crate::operator::AuthenticatedSeat,
        _scene: Option<crate::operator::DriverScene<'_>>,
    ) {}
    /// The approved steps in a native window. Without a desktop they end.
    fn demo_turn(
        &mut self,
        _seat: &mut crate::operator::AuthenticatedSeat,
        _windows: &crate::namespace_launch::native_windows::NativeWindows,
        _desktop: Option<&demo_window::DemoDesktop<'_>>,
        _input: &FrontendInput,
    ) {}
    fn service(
        &mut self,
        seat: &mut crate::operator::AuthenticatedSeat,
        lock: &crate::session_lock::SessionLockState,
        catalog: &sophia_protocol::ControlCatalog,
        public: &LivePublicPolicyState,
        shown: Option<sophia_backend_live::PresentedSessionNotice<'_>>,
    );
}

/// What the catalog was made from.
#[derive(Clone, Copy, Eq, PartialEq)]
struct ControlSignature {
    connection_epoch: u64,
    catalog_serial: u64,
    /// A window manager runs and takes commands.
    ready: bool,
    /// None runs, and none is started until somebody asks.
    stopped: bool,
}

impl ControlSignature {
    fn of(wm: &LiveWmSession) -> Option<Self> {
        let public = wm.public.as_ref()?;
        Some(Self {
            connection_epoch: public.connection_epoch,
            catalog_serial: public.control_catalog_serial,
            ready: public.configured
                && !wm.degraded
                && !Self::replacement_pending(wm)
                && !public.transport_unavailable,
            // Without a window manager Session still restarts one and logs out.
            stopped: wm.degraded,
        })
    }

    fn replacement_pending(wm: &LiveWmSession) -> bool {
        wm.control_restart.is_some()
            || wm.authenticated_restart_pending()
            || (wm.authentication.is_some() && wm.force_transport_restart)
    }

    /// The window manager that an agent's window action goes to.
    fn for_agent(
        this: Option<Self>,
        wm: Option<&mut LiveWmSession>,
    ) -> Result<&mut LivePublicPolicyState, &'static str> {
        wm.filter(|_| this.is_some_and(|signature| signature.ready))
            .and_then(|wm| wm.public.as_deref_mut())
            .ok_or("no window manager")
    }
}

struct LiveControlState {
    #[cfg(feature = "remote-login")]
    remote: Option<Box<remote_login::Owner>>,
    lock_activity_proof: Option<Box<lock_activity_proof::Proof>>,
    #[cfg(feature = "operator-trial")]
    locked: Option<Box<operator_trial::Locked>>,
    notice_installed: bool,
    /// Takes the keyboard and pointer while it is open.
    question: Option<open_question::OpenQuestion>,
    held_command: held_command::HeldCommand,
    operator_keys: std::collections::BTreeSet<(DeviceId, u32)>,
    operator_host: Option<Box<dyn OperatorHost>>,
    operator: Option<crate::operator::AuthenticatedSeat>,
    agent: Option<agent_access::AgentAccess>,
    /// The revision of the profile report that the file has.
    profile_revision: Option<u64>,
    passphrase: Option<passphrase::PassphrasePrompts>,
    /// The entry at login. Later ones wait for the next.
    agent_entry: Option<Result<sophia_config::AgentAccessConfig, String>>,
    service: Option<sophia_runtime::ControlService>,
    catalog: std::sync::Arc<sophia_protocol::ControlCatalog>,
    signature: Option<ControlSignature>,
    next: Option<sophia_runtime::ControlTicket>,
    restarting: Option<(sophia_runtime::ControlTicket, u64, usize)>,
    /// A dispatched `reload-profile`, settled by the reload owner's outcome.
    reloading: Option<(sophia_runtime::ControlTicket, ReloadSettlement)>,
    requests: SessionControlRequests,
    published: bool,
}

/// Session operations control raises for the owner loop, exactly as the
/// corresponding bindings do; taken once per pass.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) struct SessionControlRequests {
    pub(super) reload_profile: bool,
    pub(super) logout: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ReloadSettlement {
    /// Handed to the owner loop; no outcome yet.
    Requested,
    /// Accepted pending WM replacement; settles when the pending reload
    /// clears, as rejected if a rollback happened meanwhile.
    Replacing { rollbacks: u64 },
}

impl LiveControlState {
    fn disposable_display(&self, config: &PersistentXtermSessionConfig) -> Option<Box<dyn crate::operator::OperatorDisplay>> {
        if config.native_scanout || config.input_seat.is_some() || !config.input_devices.is_empty()
            || !self.operator.as_ref()?.is_disposable()
        {
            return None;
        }
        self.operator_host.as_ref()?.disposable_display()
    }

    fn start(config: &mut PersistentXtermSessionConfig) -> Self {
        let agent = agent_access::AgentSettings::read(config);
        if let Some(Err(reason)) = &agent {
            crate::session_eprintln!("sophia_agent schema=1 unavailable reason={reason}");
        }
        let for_agent = matches!(agent, Some(Ok(_)));
        let service = if config.control_access == sophia_config::DesktopControlAccess::HostAdmin {
            let result = std::env::var_os("XDG_RUNTIME_DIR")
                .ok_or_else(|| {
                    std::io::Error::other("XDG_RUNTIME_DIR is required for host control")
                })
                .and_then(|path| config.control_transport.bind(std::path::Path::new(&path), for_agent));
            match result {
                Ok(service) => {
                    config.control_socket = Some(service.socket_path().to_path_buf());
                    crate::session_println!(
                        "sophia_control schema=1 status=enabled access=host-admin transport={} socket={}",
                        config.control_transport.name(),
                        service.socket_path().display()
                    );
                    Some(service)
                }
                Err(error) => {
                    crate::session_eprintln!(
                        "sophia_control schema=1 status=disabled reason={error}"
                    );
                    None
                }
            }
        } else {
            None
        };
        let mut this = Self::with_service(service);
        this.agent_entry.clone_from(&config.session_profile.candidate().agent_access);
        this.passphrase = passphrase::PassphrasePrompts::start(config);
        this
    }

    /// Access starts off. Its driver gets a new namespace, so that no application
    /// and no X group with XTEST has the same number.
    fn admit_agent(
        &mut self,
        config: &PersistentXtermSessionConfig,
        registry: &Mutex<NamespaceRegistry>,
        groups: &BTreeMap<sophia_protocol::AuthorityListenerId, sophia_protocol::NamespaceId>,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let record = self.service.as_ref().and_then(|service| service.agent_record());
        let (Some(record), Some(Ok(settings))) = (record, agent_access::AgentSettings::read(config))
        else {
            return Ok(());
        };
        let kept = settings.never_groups.iter();
        let kept = kept.map(|group| groups.get(&sophia_protocol::AuthorityListenerId(*group)).copied());
        let Some(kept) = kept.collect::<Option<BTreeSet<_>>>() else {
            crate::session_eprintln!("sophia_agent schema=1 unavailable reason=no-x-group");
            return Ok(());
        };
        let open = groups.values().filter(|group| settings.x11 && !kept.contains(group));
        let open = open.copied().collect();
        let mut registry = registry.lock().map_err(|_| "Sophia namespace registry lock was poisoned")?;
        let namespace =
            registry.create_namespace(NamespaceProfile::ClassicShared, NamespaceCapabilities::NONE);
        let driver =
            registry.admit(namespace.id, sophia_protocol::ClientAuthenticationMethod::PeerCredentials)?;
        self.agent = Some(agent_access::AgentAccess::new(settings, kept, open, driver, record.clone()));
        Ok(())
    }

    fn note_agent_reload(&self, config: &PersistentXtermSessionConfig) {
        if config.session_profile.candidate().agent_access != self.agent_entry {
            crate::session_println!("sophia_agent schema=1 config changed effective=next-login");
        }
    }

    fn with_service(service: Option<sophia_runtime::ControlService>) -> Self {
        Self {
            #[cfg(feature = "operator-trial")]
            locked: None,
            #[cfg(feature = "remote-login")]
            remote: None,
            lock_activity_proof: None,
            notice_installed: false,
            question: None,
            held_command: Default::default(),
            operator_keys: Default::default(),
            operator_host: None,
            operator: None,
            agent: None,
            profile_revision: None,
            passphrase: None,
            agent_entry: None,
            service,
            catalog: std::sync::Arc::new(sophia_protocol::ControlCatalog {
                generation: 1,
                commands: Vec::new(),
            }),
            signature: None,
            next: None,
            restarting: None,
            reloading: None,
            requests: SessionControlRequests::default(),
            published: false,
        }
    }

    /// The control worker rings the owner after queuing a ticket and after a
    /// claim's admission recheck. The service lives as long as the session.
    pub(super) fn set_owner_wake(&self, notifier: &sophia_wake::Notifier) {
        if let Some(operator) = &self.operator {
            operator.set_owner_wake(notifier.clone());
        }
        if let Some(service) = self.service.as_ref() {
            service.set_owner_wake(notifier.clone());
        }
        if let Some(passphrase) = &self.passphrase {
            passphrase.set_owner_wake(notifier.clone());
        }
    }

    /// Neither an undispatched ticket nor the private proof exchange rings
    /// the owner. Keep the short service budget until review begins.
    pub(super) fn owner_work_pending(&self) -> bool {
        #[cfg(feature = "remote-login")]
        if self.remote.as_ref().is_some_and(|owner| owner.needs_service()) {
            return true;
        }
        #[cfg(feature = "operator-trial")]
        if self.locked.is_some() {
            return true;
        }
        self.next.is_some() || self.operator.as_ref().is_some_and(|s| {
            !s.is_disposable() && ((s.admission_pending() && !s.needs_notice()) || s.button_pending())
        })
    }

    fn interrupt_operator(&mut self, reason: crate::diagnostics::assistant::Stage) {
        #[cfg(feature = "remote-login")]
        // The initial output transaction advances the seat epoch before
        // there is any remote review, connection or authority to revoke.
        if let Some(owner) = &mut self.remote
            && !(owner.waiting() && matches!(reason, crate::diagnostics::assistant::Stage::SeatChanged))
        {
            owner.stop();
        }
        #[cfg(feature = "operator-trial")]
        if let Some(owner) = &mut self.locked {
            owner.stop();
        }
        if let Some(agent) = &mut self.agent {
            agent.interrupt();
        }
        if let Some(host) = &mut self.operator_host {
            host.unavailable();
        }
        if let Some(operator) = &mut self.operator {
            operator.interrupt_with(reason);
        }
    }

    fn operator_policy_unavailable(&mut self) {
        #[cfg(feature = "remote-login")]
        if let Some(owner) = &mut self.remote {
            owner.stop();
        }
        #[cfg(feature = "operator-trial")]
        if let Some(owner) = &mut self.locked {
            owner.stop();
        }
        if self.operator.as_ref().is_some_and(|s| !s.is_disposable()) {
            // Losing the WM invalidates the catalog, not the receipt for a
            // later clean shutdown. Never restore an interrupted grant.
            self.interrupt_operator(crate::diagnostics::assistant::Stage::DisplayUnavailable);
            self.signature = None;
        } else {
            self.operator.take();
        }
    }

    pub(super) fn take_session_requests(&mut self) -> SessionControlRequests {
        std::mem::take(&mut self.requests)
    }

    /// Startup can wait for a monitor before a policy peer exists. Host-admin
    /// logout still works through the usual claim/revalidation protocol.
    fn service_before_outputs(&mut self) {
        use sophia_protocol::{ControlCommand, ControlOutcome, ControlOwner};
        let Some(service) = self.service.as_ref() else {
            return;
        };
        if !self.published {
            self.catalog = Arc::new(sophia_protocol::ControlCatalog {
                generation: self.catalog.generation,
                commands: vec![ControlCommand {
                    owner: ControlOwner::Session,
                    name: "logout".into(),
                }],
            });
            self.published = service.publish(self.catalog.clone(), &[]);
        }
        if self.next.is_none() {
            self.next = service.try_request();
        }
        let Some(ticket) = self.next.take() else {
            return;
        };
        if ticket.cancelled() {
            return;
        }
        if ticket.generation != self.catalog.generation {
            ticket.finish(ControlOutcome::Stale);
        } else if ticket.command.owner != ControlOwner::Session || ticket.command.name != "logout" {
            ticket.finish(ControlOutcome::Unavailable);
        } else if ticket.claim() {
            self.requests.logout = true;
            ticket.finish(ControlOutcome::Completed);
        } else if !ticket.cancelled() {
            self.next = Some(ticket);
        }
    }

    /// The reload owner's outcome for the reload a control ticket asked for.
    /// A binding or file change can request another reload during replacement.
    pub(super) fn settle_reload(
        &mut self,
        outcome: DesktopProfileReloadOutcome,
        wm: &LiveWmSession,
    ) {
        use sophia_protocol::ControlOutcome as O;
        let Some((ticket, phase @ ReloadSettlement::Requested)) = &mut self.reloading else {
            return;
        };
        let result = match outcome {
            DesktopProfileReloadOutcome::Deferred => return,
            DesktopProfileReloadOutcome::Unchanged => O::Unchanged,
            DesktopProfileReloadOutcome::Declined => O::Rejected,
            DesktopProfileReloadOutcome::Applied => O::Completed,
            DesktopProfileReloadOutcome::RestartRequired => {
                *phase = ReloadSettlement::Replacing {
                    rollbacks: wm.desktop_reload_rollbacks,
                };
                return;
            }
        };
        ticket.finish(result);
        self.reloading = None;
    }

    /// Settle the previous replacement before another can start in this turn.
    pub(super) fn settle_replacement(&mut self, wm: &LiveWmSession) {
        use sophia_protocol::ControlOutcome as O;
        if wm.desktop_reload.is_none()
            && let Some((ticket, ReloadSettlement::Replacing { rollbacks })) = &self.reloading
        {
            ticket.finish(if wm.desktop_reload_rollbacks == *rollbacks {
                O::Completed
            } else {
                O::Rejected
            });
            self.reloading = None;
        }
    }

    fn service(
        &mut self,
        wm: Option<&mut LiveWmSession>,
        layout: &PersistentLiveLayout,
        output: sophia_engine::HeadlessOutput,
        lock: &crate::session_lock::SessionLockState,
        stopping: bool,
        screen: Option<&mut dyn crate::operator::OperatorDisplay>,
    ) {
        use sophia_protocol::{ControlCommand, ControlOutcome as O, ControlOwner};
        #[cfg(feature = "remote-login")]
        let remote = self.remote.is_some();
        #[cfg(not(feature = "remote-login"))]
        let remote = false;
        if self.operator.is_none() && self.service.is_none() && !remote {
            return;
        }
        if stopping || self.service.as_ref().is_some_and(|service| !service.is_running()) {
            if stopping {
                // Revoke now. Retain policy until clean shutdown is known.
                self.interrupt_operator(crate::diagnostics::assistant::Stage::SessionStopping);
                self.operator_host.take();
            } else {
                self.operator_policy_unavailable();
            }
            if let Some(ticket) = self.next.take() {
                ticket.finish(O::Unavailable);
            }
            if let Some((ticket, _, _)) = self.restarting.take() {
                ticket.finish(O::Indeterminate);
            }
            if let Some((ticket, _)) = self.reloading.take() {
                ticket.finish(O::Indeterminate);
            }
            // Service shutdown has no peer-dependent wait; revoke all queued tickets.
            self.service.take();
            return;
        }
        let Some(wm) = wm else {
            self.operator_policy_unavailable();
            return;
        };
        self.settle_replacement(wm);
        if let Some(service) = &self.service
            && self.profile_revision != Some(wm.profile_report.revision)
        {
            self.profile_revision = Some(wm.profile_report.revision);
            service.set_profile(wm.profile_report.text());
        }
        let signature = ControlSignature::of(wm);
        let replacement_pending = ControlSignature::replacement_pending(wm);
        let (Some(signature), Some(public)) = (signature, wm.public.as_mut()) else {
            self.operator_policy_unavailable();
            return;
        };
        let ControlSignature { ready, stopped, .. } = signature;
        #[cfg(feature = "operator-trial")]
        if !ready && let Some(owner) = &mut self.locked {
            owner.stop();
        }
        if self.signature.as_ref() != Some(&signature) {
            let Some(generation) = self.catalog.generation.checked_add(1) else {
                self.service.take();
                self.operator_policy_unavailable();
                return;
            };
            let mut commands = if ready {
                public
                    .actions
                    .iter()
                    .filter(|action| action.session_operation_slot.is_none())
                    .map(|action| ControlCommand {
                        owner: ControlOwner::Policy,
                        name: action.name.clone(),
                    })
                    .collect::<Vec<_>>()
            } else {
                Vec::new()
            };
            if ready || stopped {
                commands.extend(
                    sophia_protocol::CONTROL_SESSION_OPERATIONS
                        .iter()
                        .filter(|name| ready || **name != "reload-profile")
                        .map(|name| ControlCommand {
                            owner: ControlOwner::Session,
                            name: (*name).to_owned(),
                        }),
                );
            }
            commands.sort();
            self.catalog = std::sync::Arc::new(sophia_protocol::ControlCatalog {
                generation,
                commands,
            });
            public.control_generation = generation;
            self.signature = Some(signature);
            self.published = false;
        }
        if let Some(operator) = &mut self.operator {
            operator.observe(lock, self.catalog.generation);
            if let Some(host) = &mut self.operator_host {
                if let Some(screen) = screen.filter(|_| ready && !lock.holds_input()) {
                    let shown = if operator.needs_notice() {
                        self.notice_installed = true;
                        operator.present_on(screen)
                    } else {
                        Ok(None)
                    };
                    match shown {
                        Ok(receipt) => host.service(operator, lock, &self.catalog, public, receipt),
                        Err(_) => {
                            operator.report_assistant(crate::diagnostics::assistant::Stage::DisplayUnavailable);
                            host.unavailable();
                            operator.interrupt_with(crate::diagnostics::assistant::Stage::DisplayUnavailable);
                        }
                    }
                } else {
                    if operator.button_pending() || operator.admission_pending() {
                        operator.report_assistant(crate::diagnostics::assistant::Stage::DisplayUnavailable);
                    }
                    host.unavailable();
                    operator.interrupt_with(crate::diagnostics::assistant::Stage::DisplayUnavailable);
                }
            }
        }
        if !self.published && let Some(service) = &self.service {
            self.published = service.publish(
                self.catalog.clone(),
                &wm.supervisor.peer_id().into_iter().collect::<Vec<_>>(),
            );
        }
        if let Some((ticket, epoch, committed)) = self.restarting.take() {
            if wm.degraded || (!replacement_pending && public.connection_epoch != epoch) {
                ticket.finish(O::Indeterminate);
            } else if ready && public.connection_epoch == epoch && wm.committed > committed {
                ticket.finish(O::Completed);
            } else {
                self.restarting = Some((ticket, epoch, committed));
            }
            return;
        }
        if self.next.is_none() {
            self.next = self.service.as_ref().and_then(|service| service.try_request())
                .or_else(|| self.operator.as_mut()?.try_request(lock, self.catalog.generation));
        }
        let Some(ticket) = self.next.take() else {
            return;
        };
        if ticket.cancelled() {
            return;
        }
        if ticket.operator().is_some() && ticket.command.owner != ControlOwner::Policy {
            ticket.finish(O::Denied);
            return;
        }
        if ticket.generation != self.catalog.generation {
            ticket.finish(O::Stale);
            return;
        }
        let served = ready
            || (stopped
                && ticket.command.owner == ControlOwner::Session
                && ticket.command.name != "reload-profile");
        if !served {
            ticket.finish(O::Unavailable);
            return;
        }
        match ticket.command.owner {
            ControlOwner::Policy => {
                let _queued = public.queue_action(ticket);
                #[cfg(feature = "operator-trial")]
                if _queued
                    && let (Some(host), Some(seat)) = (&mut self.operator_host, &mut self.operator)
                {
                    host.command_queued(seat);
                }
            }
            ControlOwner::Session if ticket.command.name == "reload-profile" => {
                // One control reload at a time; the reload owner serializes the rest.
                if self.reloading.is_some() {
                    ticket.finish(O::Overloaded);
                    return;
                }
                if !ticket.claim() {
                    if !ticket.cancelled() {
                        self.next = Some(ticket);
                    }
                    return;
                }
                self.requests.reload_profile = true;
                self.reloading = Some((ticket, ReloadSettlement::Requested));
            }
            ControlOwner::Session if ticket.command.name == "logout" => {
                if !ticket.claim() {
                    if !ticket.cancelled() {
                        self.next = Some(ticket);
                    }
                    return;
                }
                // Completed means logout began; the session then quiesces and
                // this connection ends with it.
                self.requests.logout = true;
                ticket.finish(O::Completed);
            }
            ControlOwner::Session => {
                if ticket.command.name != "restart-wm" {
                    ticket.finish(O::Rejected);
                    return;
                }
                // A lifecycle barrier follows already queued policy work.
                // Without a window manager there is none that could end.
                if !stopped
                    && (layout.pending.is_some()
                        || public.in_flight_request.is_some()
                        || !public.queue.is_empty()
                        || public.output_effect_dispatched
                        || public.output_topology_effect_pending()
                        || !public.ordinary_policy_settlement_idle()
                        || !public.control_tickets.is_empty())
                {
                    self.next = Some(ticket);
                    return;
                }
                if !ticket.claim() {
                    if !ticket.cancelled() {
                        self.next = Some(ticket);
                    }
                    return;
                }
                let committed = wm.committed;
                match wm.begin_control_restart(output) {
                    Ok(epoch) => self.restarting = Some((ticket, epoch, committed)),
                    Err(error) => {
                        ticket.finish(O::Indeterminate);
                        crate::session_eprintln!(
                            "sophia_control schema=1 status=restart_failed reason={error}"
                        );
                    }
                }
            }
        }
    }
}

impl LivePublicPolicyState {
    /// An action of the window manager that a program may name. Those behind which
    /// an operation of Session stands are not among them.
    fn named_action(&self, name: &str) -> Option<sophia_protocol::WmActionId> {
        let mut actions = self.actions.iter();
        actions
            .find(|a| a.name == name && a.session_operation_slot.is_none())
            .map(|a| a.action)
    }

    /// True if the action waits for the window manager. The ticket is finished
    /// otherwise, and later with the outcome.
    fn queue_action(&mut self, ticket: sophia_runtime::ControlTicket) -> bool {
        use sophia_protocol::ControlOutcome as O;
        let Some(action) = self.named_action(&ticket.command.name) else {
            ticket.finish(O::Rejected);
            return false;
        };
        if self.queue.len() >= WM_OWNER_REQUEST_CAPACITY {
            ticket.finish(O::Overloaded);
            return false;
        }
        let Ok(serial) = self.mint_transaction() else {
            ticket.finish(O::Unavailable);
            return false;
        };
        let cause = LivePublicPolicyCause {
            source: LiveWmProposalSource::Action(action),
            cause: sophia_protocol::PolicyRequestCause::Action {
                activation_serial: serial.raw(),
                action,
            },
            affected_outputs: self.all_outputs(self.active_output),
        };
        if self.queue_cause(cause) != LiveWmRequestAdmission::Admitted {
            ticket.finish(O::Overloaded);
            return false;
        }
        self.control_tickets.insert(serial.raw(), ticket);
        true
    }
}
