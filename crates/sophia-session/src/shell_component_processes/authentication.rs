//! Authentication advances alongside process custody, never inside a blocking
//! spawn or negotiation loop. The Session owner services the shared coordinator.
use super::*;
use crate::launch_authentication::files::EndpointBudget;
use crate::launch_authentication::spawn::SpawnLease;
use crate::launch_authentication::startup::{Recipe, Startup};
use crate::launch_authentication::{LaunchCoordinator, LaunchPolicy, Phase, Registration};
use sophia_protocol::service_files::ServiceFileLimits;
use sophia_runtime::service_files::{ServiceFileTransport, ServiceGrant, ServiceTurn};
use std::time::Instant;

pub(super) struct ComponentAuthentication {
    recipe: Recipe,
    endpoint: EndpointBudget,
    pending: Option<Startup>,
    registration: Option<Registration>,
    lease: Option<SpawnLease>,
    policy: ShellContentAdmissionPolicy,
    stopping: bool,
    services: Option<ServiceReader>,
    #[cfg(all(
        feature = "experimental-panel-loan",
        target_os = "linux",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    pub(super) sheet_authority: Option<crate::launch_authentication::WorkerAuthority>,
}

/// A component's second endpoint. Losing it never ends the component.
struct ServiceReader {
    #[cfg(all(
        any(test, feature = "experimental-linux-shell"),
        feature = "native-pixel-pull",
        target_os = "linux",
        target_arch = "x86_64"
    ))]
    socket: ReservedSocket,
    transport: ServiceFileTransport,
    endpoint: EndpointBudget,
}

impl ServiceReader {
    fn turn(&mut self, slot: usize, now: Instant) {
        match self.transport.poll(now) {
            Ok(ServiceTurn::Waiting | ServiceTurn::Connected) => {}
            Ok(ServiceTurn::Ended) => crate::session_println!(
                "sophia_shell_component_services schema=1 status=disconnected slot={slot}"
            ),
            Err(error) => crate::session_eprintln!(
                "sophia_shell_component_services schema=1 status=connection_failed slot={slot} error={error}"
            ),
        }
    }
}

#[path = "../../tests/support/authenticated_shell_process.rs"]
mod tests;

impl ComponentAuthentication {
    pub(super) fn retained(&self) -> bool {
        self.pending.is_some() || self.registration.is_some() || self.lease.is_some()
    }

    pub(super) fn needs_visit(&self) -> bool {
        self.pending.is_some() || (self.stopping && self.retained())
    }

    #[cfg(all(
        feature = "native-pixel-pull",
        target_os = "linux",
        target_arch = "x86_64"
    ))]
    pub(super) fn withdraw_reader(&mut self) -> Option<ServiceFileTransport> {
        let mut transport = self.services.take()?.transport;
        transport.withdraw_for_shutdown(Instant::now());
        Some(transport)
    }

    pub(super) fn stop(&mut self) {
        self.stopping = true;
        if let Some(services) = self.services.as_mut() {
            services.transport.revoke(Instant::now());
        }
        #[cfg(all(
            feature = "experimental-panel-loan",
            target_os = "linux",
            target_pointer_width = "64",
            target_has_atomic = "64"
        ))]
        {
            self.sheet_authority = None;
        }
    }

    /// Show the component its reader endpoint, and nothing when it has none.
    pub(super) fn offer_services(
        &self,
        mut spec: ProcessLaunchSpec,
    ) -> Result<ProcessLaunchSpec, String> {
        let Some(services) = &self.services else {
            return Ok(spec);
        };
        let socket = services.transport.socket_path();
        let directory = socket.parent().ok_or("service endpoint has no directory")?;
        let domain = spec
            .protection_domain
            .take()
            .ok_or("component requires protected launch")?
            .path(ProtectionPath::read_only(directory))
            .map_err(|e| e.to_string())?;
        Ok(spec
            .protection_domain(domain)
            .env(SOPHIA_SERVICE_9P_SOCKET_ENV, socket))
    }

    pub(super) fn start(
        &mut self,
        spec: ProcessLaunchSpec,
        policy: ShellContentAdmissionPolicy,
    ) -> Result<&mut Startup, String> {
        if self.retained() {
            return Err("component authentication custody remains".into());
        }
        self.policy = policy;
        self.stopping = false;
        let reader = self.services.as_ref().map(|s| s.endpoint.clone());
        let startup = Startup::new(
            ProcessSupervisor::new(SupervisedProcessKind::Shell, spec),
            SupervisorCommand::StartProcess {
                process: SupervisedProcessKind::Shell,
                delay: Duration::ZERO,
            },
            self.endpoint.clone(),
            Recipe {
                policy: self.recipe.policy,
                uname: self.recipe.uname.clone(),
                aname: self.recipe.aname.clone(),
            },
            Instant::now(),
        )?;
        Ok(self.pending.insert(startup.with_reader(reader)))
    }
}

impl ShellComponentProcesses {
    /// Look up the reader on this attempt's own authentication record. A reader
    /// never becomes another inherited launch companion.
    #[cfg(all(
        any(test, feature = "experimental-linux-shell"),
        feature = "native-pixel-pull",
        target_os = "linux",
        target_arch = "x86_64"
    ))]
    pub(crate) fn reserved_shell_reader(
        &self,
        key: ComponentConnectionKey,
        principal: u64,
        role: &str,
    ) -> Result<Option<&ReservedSocket>, &'static str> {
        let slot = self
            .slots
            .get(key.slot)
            .filter(|slot| slot.key == Some(key) && !slot.retained())
            .ok_or("shell attempt is not available")?;
        let auth = slot
            .authentication
            .as_ref()
            .ok_or("shell authentication is absent")?;
        let recipe = &auth.recipe;
        if recipe.policy.role != ProtectionDomainRole::MetadataShell
            || recipe.policy.principal != principal
            || recipe.policy.audience != principal
            || recipe.uname != b"shell"
            || recipe.aname != role.as_bytes()
        {
            return Err("shell launch identity does not match the component");
        }
        auth.services
            .as_ref()
            .map(|reader| reader.socket.checked(reader.transport.socket_path()))
            .transpose()
            .map_err(|_| "shell reader socket changed")
    }

    pub(crate) fn authenticated_supervisor(
        &self,
        key: ComponentConnectionKey,
    ) -> Option<&ProcessSupervisor> {
        let slot = self.slots.get(key.slot)?;
        let auth = slot.authentication.as_ref()?;
        if slot.key != Some(key)
            || auth.stopping
            || auth.registration.is_none()
            || !self.steady(key)
        {
            return None;
        }
        slot.process.as_ref()
    }

    /// Hand off the launch observation once. The worker must keep checking liveness.
    #[cfg(all(
        feature = "experimental-panel-loan",
        target_os = "linux",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    pub(crate) fn take_sheet_authority(
        &mut self,
        key: ComponentConnectionKey,
    ) -> Option<crate::launch_authentication::WorkerAuthority> {
        if !self.connected_sheet(key).ok()? {
            return None;
        }
        self.authenticated_supervisor(key)?;
        let authority = self.slots[key.slot]
            .authentication
            .as_mut()?
            .sheet_authority
            .take()?;
        authority.live().ok()?.then_some(authority)
    }

    /// Session-selected policy, fixed before the first attempt. Replacements
    /// reuse the endpoint budget but always reserve a fresh launch generation.
    pub(crate) fn authenticate(
        &mut self,
        slot: usize,
        policy: LaunchPolicy,
        role_name: &str,
        endpoint: EndpointBudget,
    ) -> Result<(), String> {
        let slot = self.slots.get_mut(slot).ok_or("unknown shell slot")?;
        if slot.key.is_some() || slot.authentication.is_some() {
            return Err("shell authentication must be selected before launch".into());
        }
        slot.authentication = Some(ComponentAuthentication {
            recipe: Recipe {
                policy,
                uname: b"shell".to_vec(),
                aname: role_name.as_bytes().to_vec(),
            },
            endpoint,
            pending: None,
            registration: None,
            lease: None,
            policy: ShellContentAdmissionPolicy::Denied,
            stopping: false,
            services: None,
            #[cfg(all(
                feature = "experimental-panel-loan",
                target_os = "linux",
                target_pointer_width = "64",
                target_has_atomic = "64"
            ))]
            sheet_authority: None,
        });
        Ok(())
    }

    /// Give an authenticated slot a reader endpoint in `directory`, before its
    /// first launch.
    pub(crate) fn grant_services(
        &mut self,
        slot: usize,
        grant: ServiceGrant,
        directory: &Path,
        endpoint: EndpointBudget,
    ) -> Result<(), String> {
        let slot = self.slots.get_mut(slot).ok_or("unknown shell slot")?;
        let auth = slot
            .authentication
            .as_mut()
            .filter(|_| slot.key.is_none())
            .ok_or("services require authentication selected before launch")?;
        let transport = ServiceFileTransport::bind(
            directory,
            rustix::process::geteuid().as_raw(),
            grant.access(),
            ServiceFileLimits::default(),
            grant.host,
        )
        .map_err(|e| e.to_string())?;
        auth.services = Some(ServiceReader {
            #[cfg(all(
                any(test, feature = "experimental-linux-shell"),
                feature = "native-pixel-pull",
                target_os = "linux",
                target_arch = "x86_64"
            ))]
            socket: ReservedSocket::reader(transport.socket_path())
                .map_err(|error| error.to_string())?,
            transport,
            endpoint,
        });
        Ok(())
    }

    pub(crate) fn visit_service_poll_fds<'a>(
        &'a self,
        mut visit: impl FnMut(rustix::event::PollFd<'a>),
    ) {
        for auth in self.slots.iter().filter_map(|s| s.authentication.as_ref()) {
            if let Some(services) = &auth.services {
                services.transport.visit_poll_fds(&mut visit);
            }
        }
    }

    pub(crate) fn visit_authenticated(
        &mut self,
        bytes: usize,
        launches: &mut LaunchCoordinator,
        wake: sophia_wake::Notifier,
        now: Instant,
    ) -> ComponentProcessVisit {
        let mut failures = Vec::new();
        for index in 0..self.slots.len() {
            let slot = &mut self.slots[index];
            let (Some(key), Some(auth)) = (slot.key, slot.authentication.as_mut()) else {
                continue;
            };
            if auth
                .registration
                .is_some_and(|r| launches.phase(r) != Some(Phase::Active))
                && !auth.stopping
            {
                auth.stop();
                failures.push(ComponentProcessEvent::Failed(
                    key,
                    "shell launch authority revoked".into(),
                ));
            }
            if auth.stopping {
                if let Some(registration) = auth.registration.take() {
                    let _ = launches.revoke(registration, now);
                }
                if let Some(pending) = auth.pending.as_mut() {
                    if let Err(error) = pending.poll_stop(launches, now) {
                        failures.push(ComponentProcessEvent::Failed(key, error));
                    }
                    if pending.finished() {
                        auth.pending = None;
                    }
                }
                let _ = self.connections.close(key);
                if let Err(error) = slot.stop_process() {
                    failures.push(ComponentProcessEvent::Failed(key, error.to_string()));
                }
                continue;
            }
            if let Some(pending) = auth.pending.as_mut() {
                match pending.poll(launches, wake.clone(), now) {
                    Ok(None) => {}
                    Ok(Some(started)) => {
                        auth.pending = None;
                        auth.registration = Some(started.registration);
                        auth.lease = Some(started.lease);
                        let process = slot.process.insert(started.supervisor);
                        #[cfg(not(all(
                            target_os = "linux",
                            target_arch = "x86_64",
                            feature = "native-pixel-pull"
                        )))]
                        let result: Result<(), String> = Ok(());
                        #[cfg(all(
                            target_os = "linux",
                            target_arch = "x86_64",
                            feature = "native-pixel-pull"
                        ))]
                        let result = match (self.native.is_some(), started.pull) {
                            (true, Some((lane, limit))) => {
                                slot.limit = Some(limit);
                                self.connections.bind_native_pull(key, lane)
                            }
                            (false, None) => Ok(()),
                            _ => Err("shell pixel launch custody missing".to_owned()),
                        };
                        let result = result.and_then(|()| {
                            process
                                .protection_evidence()
                                .ok_or_else(|| "missing authenticated shell custody".to_string())
                                .and_then(|evidence| {
                                    self.connections
                                        .begin_authenticated_negotiation(
                                            key,
                                            evidence,
                                            Duration::from_secs(5),
                                            auth.policy,
                                            started.factory,
                                        )
                                        .map_err(|e| e.to_string())
                                })
                        });
                        if let Err(error) = result {
                            auth.stop();
                            let _ = launches.revoke(started.registration, now);
                            let _ = slot.stop_process();
                            failures.push(ComponentProcessEvent::Failed(key, error));
                        } else {
                            #[cfg(all(
                                feature = "experimental-panel-loan",
                                target_os = "linux",
                                target_pointer_width = "64",
                                target_has_atomic = "64"
                            ))]
                            {
                                auth.sheet_authority = started.sheet_authority;
                            }
                            if let (Some(services), Some(login)) =
                                (auth.services.as_mut(), started.reader)
                                && let Err(error) =
                                    services.transport.authorize(process, login, now)
                            {
                                crate::session_eprintln!(
                                    "sophia_shell_component_services schema=1 status=unavailable slot={index} error={error}"
                                );
                            }
                            crate::session_println!(
                                "sophia_shell_component schema=1 status=negotiating slot={} connection_epoch={}",
                                key.slot,
                                key.grant.connection_epoch
                            );
                        }
                    }
                    Err(error) => {
                        if pending.finished() {
                            auth.pending = None;
                        }
                        auth.stop();
                        let _ = self.connections.close(key);
                        failures.push(ComponentProcessEvent::Failed(key, error));
                    }
                }
            }
        }
        for (index, slot) in self.slots.iter_mut().enumerate() {
            if let Some(services) = slot
                .authentication
                .as_mut()
                .and_then(|auth| auth.services.as_mut())
            {
                services.turn(index, now);
            }
        }
        let mut visit = self.visit(bytes);
        // A failed startup has no supervisor for visit() to report. Preserve
        // failures of other slots, including negotiation and reap failures.
        for failure in failures {
            let key = |event: &ComponentProcessEvent| match event {
                ComponentProcessEvent::Failed(key, _)
                | ComponentProcessEvent::ProcessRetired(key, _) => *key,
            };
            if visit
                .processes
                .iter()
                .flatten()
                .any(|event| key(event) == key(&failure))
            {
                continue;
            }
            if let Some(empty) = visit.processes.iter_mut().find(|e| e.is_none()) {
                *empty = Some(failure);
            }
        }
        for slot in &mut self.slots {
            let Some(auth) = slot.authentication.as_mut() else {
                continue;
            };
            if slot.process.is_none() && auth.pending.is_none() {
                if let Some(registration) = auth.registration.take() {
                    let _ = launches.revoke(registration, now);
                }
                auth.lease.take();
                if let Some(services) = auth.services.as_mut() {
                    services.transport.revoke(now);
                }
            }
        }
        visit
    }
}
