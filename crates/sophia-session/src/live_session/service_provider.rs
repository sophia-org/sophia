//! The providers of host services (t110): the processes the operator chose to
//! translate host facts, each in a protection domain of its own.
//!
//! A launch that exits, loses its connection, never negotiates or falls silent
//! is one failure. Session reaps it before it starts another, waits longer each
//! time and stops trying after the fourth until the next session. Readers and
//! the desktop carry on without it. The rules are those of
//! `docs/sophia-service-files.md`.
use std::path::Path;
use std::time::{Duration, Instant};

use sophia_config::ServiceName;
use sophia_protocol::service_files::{ServiceFileLimits, ServiceId};
use sophia_runtime::service_files::{
    HostServices, ServiceAccess, ServiceFileTransport, ServiceGrant, ServiceTurn,
};
use sophia_runtime::service_state::{ServiceHealth, ServiceRetry};
use sophia_runtime::{
    HostNetwork, ProcessLaunchSpec, ProcessSupervisor, ProtectionDomainRole, ProtectionDomainSpec,
    ProtectionPath, SOPHIA_SERVICE_9P_SOCKET_ENV, SupervisedProcessKind, SupervisorCommand,
};

use crate::launch_authentication::{
    LaunchCoordinator, LaunchPolicy, Registration,
    files::EndpointBudget,
    spawn::SpawnLease,
    startup::{Recipe, SERVICE_PROVIDER_AUDIENCE, Startup},
};

mod battery;
mod volume;

fn service_id(name: ServiceName) -> ServiceId {
    match name {
        ServiceName::System => ServiceId::System,
        ServiceName::Battery => ServiceId::Battery,
        ServiceName::Volume => ServiceId::Volume,
        ServiceName::Network => ServiceId::Network,
        ServiceName::Session => ServiceId::Session,
        ServiceName::Theme => ServiceId::Theme,
        ServiceName::Settings => ServiceId::Settings,
    }
}

/// The part of the host services that a configuration names.
pub(super) fn grant(
    host: &HostServices,
    services: &[ServiceName],
    actions: &[ServiceName],
) -> ServiceGrant {
    let ids = |names: &[ServiceName]| names.iter().copied().map(service_id).collect();
    ServiceGrant {
        host: host.clone(),
        services: ids(services),
        actions: ids(actions),
    }
}

/// Every configured provider, and the state they share with readers. A failure
/// of one leaves the others running.
pub(super) struct ServiceProviders {
    host: HostServices,
    providers: Vec<ServiceProvider>,
}

impl ServiceProviders {
    /// Each provider gets a namespace, and an endpoint directory beside `base`.
    pub(super) fn prepare(
        selections: &[sophia_config::ServiceProviderConfig],
        base: &Path,
        bubblewrap: &Path,
        mut namespace: impl FnMut() -> Result<sophia_protocol::NamespaceId, &'static str>,
        endpoint: impl Fn() -> EndpointBudget,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let host = HostServices::new(false);
        let providers = selections
            .iter()
            .map(|selection| {
                let name = selection.service.as_str();
                ServiceProvider::prepare(
                    selection,
                    host.clone(),
                    &base.with_extension(format!("service-{name}")),
                    bubblewrap,
                    namespace()?,
                    endpoint(),
                )
            })
            .collect::<Result<_, _>>()?;
        Ok(Self { host, providers })
    }

    pub(super) fn host(&self) -> &HostServices {
        &self.host
    }

    /// A lock withdraws every fact in this call, before anything else runs.
    pub(super) fn set_locked(&self, locked: bool, now: Instant) {
        self.host.state().set_locked(locked, now);
    }

    pub(super) fn visit_poll_fds<'a>(&'a self, mut visit: impl FnMut(rustix::event::PollFd<'a>)) {
        for provider in &self.providers {
            provider.transport.visit_poll_fds(&mut visit);
        }
    }

    /// One bounded turn of each provider, which never waits.
    pub(super) fn poll(
        &mut self,
        now: Instant,
        launches: &mut LaunchCoordinator,
        wake: sophia_wake::Notifier,
    ) {
        for provider in &mut self.providers {
            provider.poll(now, launches, wake.clone());
        }
    }
}

impl Drop for ServiceProviders {
    fn drop(&mut self) {
        // Withdraw every grant before waiting for even the first process.
        let now = Instant::now();
        for provider in &mut self.providers {
            provider.transport.withdraw_for_shutdown(now);
        }
    }
}

struct ServiceProvider {
    name: ServiceName,
    service: HostServices,
    // Fields drop in order. Reap the child before closing its stream at
    // logout. A failed launch still revokes the connection at once in retire.
    state: State,
    transport: ServiceFileTransport,
    spec: ProcessLaunchSpec,
    policy: LaunchPolicy,
    endpoint: EndpointBudget,
    retry: ServiceRetry,
}

/// How often to look for a sound server that has not started.
const SOUND_SERVER: Duration = Duration::from_secs(2);

/// The process is dropped, and so reaped, before the thread that holds its lease.
struct Child {
    supervisor: ProcessSupervisor,
    _lease: SpawnLease,
}

enum State {
    Due(Instant),
    Starting(Box<Startup>),
    Running {
        child: Child,
        registration: Registration,
        negotiated: bool,
    },
    /// The next launch waits for this one to be reaped, and then for the delay.
    Retiring(Child, Option<Duration>),
    Stopped,
}

impl ServiceProvider {
    fn prepare(
        selection: &sophia_config::ServiceProviderConfig,
        service: HostServices,
        directory: &Path,
        bubblewrap: &Path,
        namespace: sophia_protocol::NamespaceId,
        endpoint: EndpointBudget,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let transport = ServiceFileTransport::bind(
            directory,
            rustix::process::geteuid().as_raw(),
            ServiceAccess::Provider(service_id(selection.service)),
            ServiceFileLimits::default(),
            service.clone(),
        )?;
        let domain = ProtectionDomainSpec::bubblewrap([ProtectionDomainRole::ServiceProvider])?
            .bubblewrap_path(bubblewrap)
            .path(ProtectionPath::read_only(directory))?;
        let spec = ProcessLaunchSpec::new(&selection.executable)
            .env(SOPHIA_SERVICE_9P_SOCKET_ENV, transport.socket_path())
            .process_group()
            .protection_domain(domain);
        Ok(Self {
            name: selection.service,
            service,
            state: State::Due(Instant::now()),
            transport,
            spec,
            policy: LaunchPolicy {
                principal: SERVICE_PROVIDER_AUDIENCE,
                namespace: namespace.raw(),
                audience: SERVICE_PROVIDER_AUDIENCE,
                role: ProtectionDomainRole::ServiceProvider,
            },
            endpoint,
            retry: ServiceRetry::default(),
        })
    }

    /// One bounded turn that never waits.
    fn poll(
        &mut self,
        now: Instant,
        launches: &mut LaunchCoordinator,
        wake: sophia_wake::Notifier,
    ) {
        self.state = match std::mem::replace(&mut self.state, State::Stopped) {
            // Without Factotum nothing can launch, which is no fault of the provider.
            State::Due(at) if now >= at && launches.ready() => self.launch(now),
            State::Starting(mut startup) => match startup.poll(launches, wake, now) {
                Ok(None) => State::Starting(startup),
                Ok(Some(started)) => {
                    let authorized =
                        self.transport
                            .authorize(&started.supervisor, started.factory, now);
                    let child = Child {
                        supervisor: started.supervisor,
                        _lease: started.lease,
                    };
                    match authorized {
                        Ok(()) => State::Running {
                            child,
                            registration: started.registration,
                            negotiated: false,
                        },
                        Err(error) => {
                            let reason = error.to_string();
                            self.retire(child, started.registration, &reason, now, launches)
                        }
                    }
                }
                // The startup has already reaped its process.
                Err(error) if startup.finished() => match self.failed(&error, now) {
                    Some(delay) => State::Due(now + delay),
                    None => State::Stopped,
                },
                Err(_) => State::Starting(startup),
            },
            State::Running {
                mut child,
                registration,
                negotiated,
            } => match self.serve(&mut child, now) {
                Err(reason) => self.retire(child, registration, &reason, now, launches),
                Ok(()) => {
                    // Demand exists for as long as a provider has negotiated.
                    let ready = self.service.state().demand(service_id(self.name)).is_some();
                    if ready && !negotiated {
                        self.retry.negotiated(now);
                        crate::session_println!(
                            "sophia_live_service_provider schema=1 status=ready service={}",
                            self.name.as_str()
                        );
                    }
                    State::Running {
                        child,
                        registration,
                        negotiated: ready,
                    }
                }
            },
            State::Retiring(mut child, delay) => match (child.supervisor.poll_termination(), delay)
            {
                (Ok(true), Some(delay)) => State::Due(now + delay),
                (Ok(true), None) => State::Stopped,
                _ => State::Retiring(child, delay),
            },
            idle => idle,
        };
    }

    fn launch(&mut self, now: Instant) -> State {
        let process = SupervisedProcessKind::ServiceProvider;
        let mut spec = self.spec.clone();
        // Batteries come and go, so each launch looks for them again.
        if self.name == ServiceName::Battery
            && let Some(domain) = spec.protection_domain.take()
        {
            match battery::grant(domain, Path::new(battery::SUPPLIES)) {
                Ok(domain) => spec.protection_domain = Some(domain),
                Err(error) => {
                    return match self.failed(&error, now) {
                        Some(delay) => State::Due(now + delay),
                        None => State::Stopped,
                    };
                }
            }
        }
        // The sound server may start after Session. That is no failed launch.
        if self.name == ServiceName::Volume {
            let granted = match volume::directory() {
                Some(directory) => volume::grant(spec, &directory),
                None => Ok(None),
            };
            spec = match granted {
                Ok(Some(spec)) => spec,
                Ok(None) => return State::Due(now + SOUND_SERVER),
                Err(error) => {
                    return match self.failed(&error, now) {
                        Some(delay) => State::Due(now + delay),
                        None => State::Stopped,
                    };
                }
            };
        }
        // A fresh socket each time, so that no answer meant for an earlier launch waits
        // in it.
        let network = match self.name {
            ServiceName::Network => match HostNetwork::open() {
                Ok(socket) => Some(socket),
                Err(error) => {
                    return match self.failed(&error.to_string(), now) {
                        Some(delay) => State::Due(now + delay),
                        None => State::Stopped,
                    };
                }
            },
            _ => None,
        };
        let startup = Startup::new(
            ProcessSupervisor::new(process, spec),
            SupervisorCommand::StartProcess {
                process,
                delay: Duration::ZERO,
            },
            self.endpoint.clone(),
            Recipe {
                policy: self.policy,
                uname: b"service".to_vec(),
                aname: b"provider".to_vec(),
            },
            now,
        );
        match startup {
            Ok(mut startup) => {
                startup.host_network = network;
                crate::session_println!(
                    "sophia_live_service_provider schema=1 status=launching service={}",
                    self.name.as_str()
                );
                State::Starting(Box::new(startup))
            }
            Err(error) => match self.failed(&error, now) {
                Some(delay) => State::Due(now + delay),
                None => State::Stopped,
            },
        }
    }

    /// The error is why this launch has failed.
    fn serve(&mut self, child: &mut Child, now: Instant) -> Result<(), String> {
        if child
            .supervisor
            .poll()
            .map_err(|e| e.to_string())?
            .is_some()
        {
            return Err("exited".into());
        }
        match self.transport.poll(now) {
            Ok(ServiceTurn::Ended) => return Err("connection ended or never negotiated".into()),
            Ok(ServiceTurn::Waiting | ServiceTurn::Connected) => {}
            Err(error) => return Err(error.to_string()),
        }
        match self.service.state().expire(service_id(self.name), now) {
            ServiceHealth::Failed => Err("silent".into()),
            ServiceHealth::Running => Ok(()),
        }
    }

    fn retire(
        &mut self,
        mut child: Child,
        registration: Registration,
        reason: &str,
        now: Instant,
        launches: &mut LaunchCoordinator,
    ) -> State {
        self.transport.revoke(now);
        // Stale means its shared connection has already been retired.
        let _ = launches.revoke(registration, now);
        if let Err(error) = child.supervisor.request_termination() {
            crate::session_eprintln!(
                "sophia_live_service_provider schema=1 status=termination_failed service={} error={error}",
                self.name.as_str()
            );
        }
        State::Retiring(child, self.failed(reason, now))
    }

    /// Count one failed launch. `None` means that it was the last.
    fn failed(&mut self, reason: &str, now: Instant) -> Option<Duration> {
        let delay = self.retry.failed(now);
        match delay {
            Some(delay) => crate::session_eprintln!(
                "sophia_live_service_provider schema=1 status=failed service={} restart_after_ms={} error={reason}",
                self.name.as_str(),
                delay.as_millis(),
            ),
            None => crate::session_eprintln!(
                "sophia_live_service_provider schema=1 status=stopped service={} until=next_session error={reason}",
                self.name.as_str()
            ),
        }
        delay
    }
}

#[path = "../../tests/support/service_provider.rs"]
mod tests;
