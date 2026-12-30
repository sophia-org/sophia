//! The provider of the `system` service (t110): the process the operator chose
//! to translate host facts, in a protection domain of its own.
//!
//! A launch that exits, loses its connection, never negotiates or falls silent
//! is one failure. Session reaps it before it starts another, waits longer each
//! time and stops trying after the fourth until the next session. Readers and
//! the desktop carry on without it. The rules are those of
//! `docs/sophia-service-files.md`.
use std::path::Path;
use std::time::{Duration, Instant};

use sophia_protocol::service_files::{ServiceFileLimits, ServiceId, ServiceProfile};
use sophia_runtime::service_files::{ServiceFileTransport, ServiceTurn, SystemService};
use sophia_runtime::service_state::{ServiceHealth, ServiceRetry};
use sophia_runtime::{
    ProcessLaunchSpec, ProcessSupervisor, ProtectionDomainRole, ProtectionDomainSpec,
    ProtectionPath, SOPHIA_SERVICE_9P_SOCKET_ENV, SupervisedProcessKind, SupervisorCommand,
};

use crate::launch_authentication::{
    LaunchCoordinator, LaunchPolicy, Registration,
    files::EndpointBudget,
    spawn::SpawnLease,
    startup::{Recipe, SERVICE_PROVIDER_AUDIENCE, Startup},
};

pub(super) struct ServiceProvider {
    service: SystemService,
    transport: ServiceFileTransport,
    spec: ProcessLaunchSpec,
    policy: LaunchPolicy,
    endpoint: EndpointBudget,
    retry: ServiceRetry,
    state: State,
}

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
    pub(super) fn prepare(
        selection: &sophia_config::ServiceProviderConfig,
        directory: &Path,
        bubblewrap: &Path,
        namespace: sophia_protocol::NamespaceId,
        endpoint: EndpointBudget,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let service = SystemService::new(false);
        let transport = ServiceFileTransport::bind(
            directory,
            rustix::process::geteuid().as_raw(),
            ServiceProfile::Provider(ServiceId::System),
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
            service,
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
            state: State::Due(Instant::now()),
        })
    }

    pub(super) fn service(&self) -> &SystemService {
        &self.service
    }

    /// A lock withdraws the facts in this call, before anything else runs.
    pub(super) fn set_locked(&self, locked: bool, now: Instant) {
        self.service.state().set_locked(locked, now);
    }

    pub(super) fn visit_poll_fds<'a>(&'a self, visit: impl FnMut(rustix::event::PollFd<'a>)) {
        self.transport.visit_poll_fds(visit);
    }

    /// One bounded turn that never waits.
    pub(super) fn poll(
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
                    let ready = self.service.state().demand().is_some();
                    if ready && !negotiated {
                        self.retry.negotiated(now);
                        crate::session_println!(
                            "sophia_live_service_provider schema=1 status=ready service=system"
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
        let startup = Startup::new(
            ProcessSupervisor::new(process, self.spec.clone()),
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
            Ok(startup) => {
                crate::session_println!(
                    "sophia_live_service_provider schema=1 status=launching service=system"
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
        match self.service.state().expire(now) {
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
                "sophia_live_service_provider schema=1 status=termination_failed service=system error={error}"
            );
        }
        State::Retiring(child, self.failed(reason, now))
    }

    /// Count one failed launch. `None` means that it was the last.
    fn failed(&mut self, reason: &str, now: Instant) -> Option<Duration> {
        let delay = self.retry.failed(now);
        match delay {
            Some(delay) => crate::session_eprintln!(
                "sophia_live_service_provider schema=1 status=failed service=system restart_after_ms={} error={reason}",
                delay.as_millis(),
            ),
            None => crate::session_eprintln!(
                "sophia_live_service_provider schema=1 status=stopped service=system until=next_session error={reason}"
            ),
        }
        delay
    }
}

#[path = "../../tests/support/service_provider.rs"]
mod tests;
