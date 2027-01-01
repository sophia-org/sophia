//! Progress connected services and collect their readiness interests.
use super::*;

impl ShellComponentSession {
    /// One bounded process/negotiation visit. Services are constructed only for
    /// the actual successful role negotiation, not from an advertised profile.
    pub fn poll(&mut self, bytes: usize) -> Result<ComponentProcessVisit> {
        let visit = self.processes.visit(bytes);
        self.finish_poll(visit, ShellComponentProcesses::turn_connected)
    }

    pub(crate) fn visit_service_poll_fds<'a>(
        &'a self,
        visit: impl FnMut(rustix::event::PollFd<'a>),
    ) {
        self.processes.visit_service_poll_fds(visit);
    }

    pub fn poll_authenticated(
        &mut self,
        bytes: usize,
        launches: &mut crate::launch_authentication::LaunchCoordinator,
        wake: sophia_wake::Notifier,
    ) -> Result<ComponentProcessVisit> {
        let visit =
            self.processes
                .visit_authenticated(bytes, launches, wake, std::time::Instant::now());
        self.finish_poll(visit, ShellComponentProcesses::turn_connected)
    }

    /// `poll_authenticated` with every slot's image service hooked over its
    /// combined row (gate 4 C3): the visit at the pass's one Instant, then
    /// `turn_combined_images` at the site `turn_connected` has, with that
    /// site's handling.
    #[cfg(all(
        feature = "experimental-combined-frame-job",
        feature = "experimental-native-frame-transaction",
        feature = "native-session"
    ))]
    pub(crate) fn poll_authenticated_combined<N: sophia_backend_live::ShellContentNative>(
        &mut self,
        bytes: usize,
        launches: &mut crate::launch_authentication::LaunchCoordinator,
        wake: sophia_wake::Notifier,
        turn: &mut crate::shell_component_connections::combined_row::CombinedTurn<'_, N>,
    ) -> Result<ComponentProcessVisit> {
        let visit = self
            .processes
            .visit_authenticated(bytes, launches, wake, turn.instant);
        self.finish_poll(visit, |processes| processes.turn_combined_images(turn))
    }

    /// Each slot's content layer for the combined turn (gate 4 C3): Shell for
    /// a slot whose Ready service is the bar, the layer its content service
    /// submits on without a catalog; `None` for every other slot, which takes
    /// today's path. A per-pass role hint read before the poll: a slot's role
    /// is its plan's, which the poll does not change, and it grants nothing.
    #[cfg(all(
        feature = "experimental-combined-frame-job",
        feature = "experimental-native-frame-transaction",
        feature = "native-session"
    ))]
    pub(crate) fn content_layers(
        &self,
    ) -> [Option<sophia_backend_live::LiveShellContentLayer>; MAX_SHELL_COMPONENTS] {
        std::array::from_fn(|slot| {
            self.ready[slot].as_ref().and_then(|ready| {
                matches!(ready.service, ShellComponentService::Bar(_))
                    .then_some(sophia_backend_live::LiveShellContentLayer::Shell)
            })
        })
    }

    /// Every slot's combined-row walk (gate 4 C3); each slot's failure.
    #[cfg(all(
        feature = "experimental-combined-frame-job",
        feature = "experimental-native-frame-transaction",
        feature = "native-session"
    ))]
    pub(crate) fn turn_combined_walk<N: sophia_backend_live::ShellContentNative>(
        &mut self,
        native: &mut N,
        instant: std::time::Instant,
        #[cfg(all(
            feature = "experimental-combined-frame-job",
            feature = "experimental-native-frame-transaction",
            feature = "native-session",
            feature = "diagnostic-combined-witness"
        ))]
        witness: crate::shell_component_connections::combined_row::WitnessPass,
    ) -> [Option<(ComponentConnectionKey, ShellTransportError)>; MAX_SHELL_COMPONENTS] {
        self.processes.turn_combined_walk(
            native,
            instant,
            #[cfg(all(
                feature = "experimental-combined-frame-job",
                feature = "experimental-native-frame-transaction",
                feature = "native-session",
                feature = "diagnostic-combined-witness"
            ))]
            witness,
        )
    }

    /// Gate 4 C3b: the next component pass number, `None` once exhausted;
    /// the counter then stays saturated.
    #[cfg(all(
        feature = "experimental-combined-frame-job",
        feature = "experimental-native-frame-transaction",
        feature = "native-session",
        feature = "diagnostic-combined-witness"
    ))]
    pub(crate) fn begin_combined_pass(&mut self) -> Option<u64> {
        let next = self.witness_cpass.checked_add(1);
        self.witness_cpass = next.unwrap_or(u64::MAX);
        next
    }

    /// Gate 4 C3b: the last pass number begun, `None` once exhausted.
    #[cfg(all(
        feature = "experimental-combined-frame-job",
        feature = "experimental-native-frame-transaction",
        feature = "native-session",
        feature = "diagnostic-combined-witness"
    ))]
    pub(crate) fn witness_cpass(&self) -> Option<u64> {
        (self.witness_cpass != u64::MAX).then_some(self.witness_cpass)
    }

    /// Gate 4 C3b: the slots the hooked images step is expected to visit.
    #[cfg(all(
        feature = "experimental-combined-frame-job",
        feature = "experimental-native-frame-transaction",
        feature = "native-session",
        feature = "diagnostic-combined-witness"
    ))]
    pub(crate) fn witness_expected_slots(&self) -> Vec<usize> {
        self.processes.witness_expected_slots()
    }

    /// Gate 4 C3b: the closing inventory; the number of slots it covers.
    #[cfg(all(
        feature = "experimental-combined-frame-job",
        feature = "experimental-native-frame-transaction",
        feature = "native-session",
        feature = "diagnostic-combined-witness"
    ))]
    pub(crate) fn witness_inventory(&self) -> usize {
        self.processes.witness_inventory()
    }

    /// `turn` is the visit's one image-service turn of every connected wire,
    /// `turn_connected` today; it runs at exactly one of the two sites below
    /// when the visit reaches it.
    pub(super) fn finish_poll(
        &mut self,
        visit: ComponentProcessVisit,
        turn: impl FnOnce(
            &mut ShellComponentProcesses,
        ) -> [Option<(ComponentConnectionKey, ShellTransportError)>;
            MAX_SHELL_COMPONENTS],
    ) -> Result<ComponentProcessVisit> {
        // A stopped renderer can finish after the replacement has started.
        // Its worker wakes this same owner. Never schedule an idle poll.
        #[cfg(all(
            feature = "experimental-panel-loan",
            target_os = "linux",
            target_pointer_width = "64",
            target_has_atomic = "64"
        ))]
        for ready in self.ready.iter_mut().flatten() {
            if let ShellComponentService::Bar(bar) = &mut ready.service {
                bar.content.observe_sheet_retirement();
            }
        }
        for event in visit.processes.iter().flatten() {
            let key = match event {
                ComponentProcessEvent::ProcessRetired(key, _)
                | ComponentProcessEvent::Failed(key, _) => *key,
            };
            #[cfg(all(
                feature = "experimental-panel-loan",
                target_os = "linux",
                target_pointer_width = "64",
                target_has_atomic = "64"
            ))]
            self.stop_sheet(key);
            self.portal_edge.take_if(|(current, _)| *current == key);
            self.revoked.record(key.grant)?;
            if self.started_at[key.slot].is_some() {
                self.space_retry(key.slot)?;
            }
        }
        for (key, result) in visit.negotiations.iter().flatten() {
            if !self.available || self.stopping {
                self.stop(*key)?;
            } else if result.is_err() {
                self.stop_after_failure(*key)?;
            }
        }
        if !self.available || self.stopping {
            // Keep draining submitted image validation. A bar retained across
            // a topology pause still owns a wire, so a failure must revoke it.
            for (key, error) in turn(&mut self.processes).into_iter().flatten() {
                #[cfg(feature = "experimental-output-bindings")]
                if self.output_pause == Some(key) {
                    self.stop_after_failure(key)?;
                }
                crate::session_eprintln!(
                    "sophia_shell_component schema=1 status=image_drain_failed slot={} reason={error}",
                    key.slot
                );
            }
            return Ok(visit);
        }
        // Reconcile actual connected owners, not only this visit's events. An
        // earlier role failure must not lose a neighbor's successful negotiation.
        for slot in 0..self.plans.len() {
            let Some(key) = self.processes.attempt(slot) else {
                continue;
            };
            if self.processes.phase(key)? != ComponentConnectionPhase::Connected
                || self.ready[slot]
                    .as_ref()
                    .is_some_and(|ready| ready.key == key)
            {
                continue;
            }
            #[cfg(feature = "experimental-panel-transfer")]
            if self.fail_before_service(key)? {
                continue;
            }
            let selection = self.plans[key.slot].selection();
            let role = selection.role;
            let reservation = selection.reservation;
            let limit = reservation.map_or(self.panel_limit, |p| p.max_thickness);
            let input = matches!(
                self.policy,
                ShellContentAdmissionPolicy::Granted {
                    discrete_input: true
                }
            );
            let service = self
                .processes
                .with_connection(key, |transport| match role {
                    ShellComponentRole::Descriptor => {
                        Err(sophia_runtime::ShellTransportError::MissingCapability)
                    }
                    ShellComponentRole::Dock => {
                        CatalogComponentService::new(transport, limit, reservation)
                            .map(|service| ShellComponentService::Dock(Box::new(service)))
                    }
                    ShellComponentRole::Bar | ShellComponentRole::Edge => {
                        PanelComponentService::new(transport, limit, input).map(|service| {
                            let service = Box::new(service.with_selection(selection));
                            if role == ShellComponentRole::Edge {
                                ShellComponentService::Edge(service)
                            } else {
                                ShellComponentService::Bar(service)
                            }
                        })
                    }
                    ShellComponentRole::ApplicationLauncher => {
                        NativeLauncherContentService::new(transport).map(|content| {
                            ShellComponentService::Launcher {
                                content: Box::new(content),
                                actions: NativeLauncherActionService::default(),
                            }
                        })
                    }
                })?;
            match service {
                Ok(mut service) => {
                    if let Some(old) = &mut self.ready[key.slot] {
                        use ShellComponentService::{Bar, Dock, Edge};
                        match (&mut service, &mut old.service) {
                            (Bar(new), Bar(old)) | (Edge(new), Edge(old)) => {
                                new.content.inherit_work_area(&mut old.content)
                            }
                            (Dock(new), Dock(old)) => {
                                new.content.inherit_work_area(&mut old.content)
                            }
                            _ => {}
                        }
                    }
                    self.ready[key.slot] = Some(Ready { key, service });
                }
                Err(error) => {
                    self.stop_after_failure(key)?;
                    return Err(error.into());
                }
            }
        }
        // Every connected wire turns once per visit, so the readiness the
        // owner's wait subscribed is consumed even when no role service has
        // work for that wire. A failure ends that component as a service
        // failure would.
        for (key, error) in turn(&mut self.processes).into_iter().flatten() {
            self.fail_service_at(key, "wire", &error)?;
        }
        Ok(visit)
    }

    #[cfg(all(
        feature = "experimental-panel-loan",
        target_os = "linux",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    fn verifier_wait(&self) -> Option<rustix::event::PollFd<'_>> {
        if !self.available || self.stopping {
            return None;
        }
        self.ready
            .iter()
            .flatten()
            .find_map(|ready| match &ready.service {
                ShellComponentService::Bar(bar) => bar.panel_sheet_wait_fd(),
                _ => None,
            })
    }

    /// Readiness of wires and validation workers. Revoked wires disappear
    /// while paused or stopping, but workers retain their completion wakeups.
    pub fn poll_fds(&self) -> Vec<rustix::event::PollFd<'_>> {
        let mut fds = Vec::new();
        self.visit_poll_fds(|fd| fds.push(fd));
        fds
    }

    pub fn visit_poll_fds<'a>(&'a self, visit: impl FnMut(rustix::event::PollFd<'a>)) {
        #[cfg(all(
            feature = "experimental-panel-loan",
            target_os = "linux",
            target_pointer_width = "64",
            target_has_atomic = "64"
        ))]
        let visit = {
            let mut visit = visit;
            if let Some(fd) = self.verifier_wait() {
                visit(fd);
            }
            visit
        };
        self.processes.visit_poll_fds(visit)
    }

    pub fn subscribe_wait<'a>(
        &'a self,
        fds: &mut smallvec::SmallVec<[rustix::event::PollFd<'a>; 64]>,
    ) -> crate::shell_component_connections::ComponentWaits<'a> {
        // ComponentWaits indexes its own entries from the length on entry.
        #[cfg(all(
            feature = "experimental-panel-loan",
            target_os = "linux",
            target_pointer_width = "64",
            target_has_atomic = "64"
        ))]
        if let Some(fd) = self.verifier_wait() {
            fds.push(fd);
        }
        self.processes.subscribe_wait(fds)
    }

    pub(crate) fn steady_supervisors(
        &self,
    ) -> impl Iterator<Item = &sophia_runtime::ProcessSupervisor> {
        self.processes.steady_supervisors()
    }

    pub(crate) fn connections(
        &self,
    ) -> &crate::shell_component_connections::ShellComponentConnections {
        self.processes.connections()
    }

    pub(crate) fn fd_readiness(&self) -> crate::shell_component_connections::ComponentFdReadiness {
        self.processes.fd_readiness()
    }

    pub fn discard_readiness(&self) {
        self.processes.discard_readiness();
    }

    /// Whether a connected wire holds records the next visit can move.
    pub fn output_pending(&self) -> bool {
        self.available && !self.stopping && self.processes.output_pending()
    }

    pub(crate) fn outcome_ack_pending(&self) -> bool {
        self.available
            && !self.stopping
            && self
                .connections()
                .connected_transports()
                .any(|t| t.outcome_ack_pending())
    }

    pub fn authentication_wait(&self, now: std::time::Instant) -> std::time::Duration {
        // Pausing cancels authority but still owns pending spawn/reap work.
        let wait = self.processes.authentication_wait(now);
        // A stopped attempt keeps its service. Only a served one still waits.
        let wait = self
            .ready
            .iter()
            .flatten()
            .filter(|ready| {
                self.available
                    && !self.stopping
                    && self.processes.phase(ready.key).ok()
                        == Some(ComponentConnectionPhase::Connected)
            })
            .filter_map(|ready| match &ready.service {
                ShellComponentService::Bar(bar) => bar.placement_deadline(),
                _ => None,
            })
            .map(|at| at.saturating_duration_since(now))
            .fold(wait, std::cmp::min);
        #[cfg(all(
            feature = "experimental-panel-loan",
            target_os = "linux",
            target_pointer_width = "64",
            target_has_atomic = "64"
        ))]
        let wait = self
            .ready
            .iter()
            .flatten()
            .filter_map(|ready| {
                let ShellComponentService::Bar(bar) = &ready.service else {
                    return None;
                };
                bar.panel_sheet_deadline()
                    .map(|at| at.saturating_duration_since(now))
            })
            .fold(wait, std::cmp::min);
        #[cfg(feature = "experimental-panel-transfer")]
        if let Some(pilot) = &self.pilot
            && self.available
            && !self.stopping
        {
            return pilot.limit_wait(now, wait);
        }
        wait
    }
}
