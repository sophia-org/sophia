//! Session's single provider slot on a private Darwin role stream.
//! The supervisor of the shared Factotum connection drives its own queue.
//! This owner drives the launch coordinator, the child and the role export.
//! Session fixes the provider profile and retains the same service and retry
//! budget across launches. Its readers have separate connections.
use super::{
    LaunchCoordinator, LaunchPolicy, Phase, Registration, RegistrationOwner,
    files::{EndpointBudget, RoleFileFactory},
};
use sophia_9p::{ConnectionId, Errno, Limits, unix::Server};
use sophia_factotum::launch::Audiences;
use sophia_protocol::{
    ClientAdmissionContext,
    service_files::{ServiceFileLimits, ServiceId},
};
use sophia_runtime::{
    ProcessLaunchSpec, ProcessSupervisor, ProcessSupervisorError, ProtectionDomainRole,
    ProtectionDomainSpec, SupervisedProcessKind,
    authenticated_files::{AuthenticatedFiles, FileAuthenticationFactory},
    service_files::{HostServices, ServiceAccess, ServiceFileExport},
    service_state::{ServiceHealth, ServiceRetry},
};
use std::{
    io,
    os::unix::net::UnixStream,
    path::PathBuf,
    thread::JoinHandle,
    time::{Duration, Instant},
};

#[derive(Debug)]
pub enum Error {
    Registration(super::Error),
    Process(ProcessSupervisorError),
    Io(io::Error),
    Login(Errno),
    Ended,
    TimedOut,
    Silent,
}

impl From<super::Error> for Error {
    fn from(error: super::Error) -> Self {
        Self::Registration(error)
    }
}
impl From<ProcessSupervisorError> for Error {
    fn from(error: ProcessSupervisorError) -> Self {
        Self::Process(error)
    }
}
impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}
impl From<Errno> for Error {
    fn from(error: Errno) -> Self {
        Self::Login(error)
    }
}

type Spawn = JoinHandle<Result<(ProcessSupervisor, UnixStream), ProcessSupervisorError>>;

struct Launch {
    owner: RegistrationOwner,
    server: Server<AuthenticatedFiles<ServiceFileExport>>,
    deadline: Option<Instant>,
    spec: Option<ProcessLaunchSpec>,
    stream: Option<UnixStream>,
    connection: Option<(ConnectionId, RoleFileFactory)>,
}

impl Drop for Launch {
    fn drop(&mut self) {
        self.server.export_mut().files_mut().revoke(Instant::now());
        if let Some((_, factory)) = &mut self.connection
            && let Some(login) = self.server.export_mut().retire(Instant::now())
        {
            let _ = factory.retire(login);
        }
    }
}

enum State {
    Due(Instant),
    Live(Box<Launch>),
    Retiring(Registration, Option<Duration>),
    Stopped,
}

/// One configured provider. Poll on every owner turn, even when its
/// stream is idle. A failed attempt is reported once and retried internally.
pub struct HeadlessSession {
    launches: LaunchCoordinator,
    endpoint: EndpointBudget,
    service: HostServices,
    id: ServiceId,
    program: PathBuf,
    policy: LaunchPolicy,
    retry: ServiceRetry,
    state: State,
    spawning: Option<Spawn>,
    supervisor: Option<ProcessSupervisor>,
}

impl HeadlessSession {
    /// The first launch waits for Factotum. Neither stream nor any environment
    /// variable comes from the supplied program.
    pub fn new(
        launches: LaunchCoordinator,
        service: HostServices,
        program: PathBuf,
        policy: LaunchPolicy,
        now: Instant,
    ) -> Result<Self, Error> {
        Self::for_service(launches, service, ServiceId::System, program, policy, now)
    }

    /// Fix the file grant, host policy and timeout to the same service for
    /// every attempt. No name supplied by the child selects host access.
    pub fn for_service(
        launches: LaunchCoordinator,
        service: HostServices,
        id: ServiceId,
        program: PathBuf,
        policy: LaunchPolicy,
        now: Instant,
    ) -> Result<Self, Error> {
        if policy.role != ProtectionDomainRole::ServiceProvider
            || !program.is_absolute()
            || policy.audience == 0
            || policy.namespace == 0
            || policy.principal == 0
        {
            return Err(super::Error::Invalid.into());
        }
        Ok(Self {
            endpoint: launches.endpoint(),
            launches,
            service,
            id,
            program,
            policy,
            retry: ServiceRetry::default(),
            state: State::Due(now),
            spawning: None,
            supervisor: None,
        })
    }

    pub fn stopped(&self) -> bool {
        matches!(self.state, State::Stopped)
    }

    pub fn registration(&self) -> Option<Registration> {
        match &self.state {
            State::Live(launch) => Some(launch.owner.registration()),
            _ => None,
        }
    }

    pub fn retry_at(&self) -> Option<Instant> {
        match self.state {
            State::Due(at) => Some(at),
            _ => None,
        }
    }

    fn start(&mut self, now: Instant) -> Result<(), Error> {
        let files = ServiceFileExport::new(
            &ServiceAccess::Provider(self.id),
            ServiceFileLimits::default(),
            self.service.clone(),
        )?;
        let limits =
            Limits::new(65_536, 512, 16, 32, 131_072, 1).map_err(|_| super::Error::Invalid)?;
        let server = Server::new(AuthenticatedFiles::pending(files), limits)?;
        let policy = self.policy;
        let audiences = Audiences::new(&[policy.audience]).map_err(|_| super::Error::Invalid)?;
        let owner = self.launches.reserve_owned(policy, audiences, now)?;
        self.state = State::Live(Box::new(Launch {
            owner,
            server,
            deadline: Some(now + Duration::from_secs(10)),
            spec: Some(
                ProcessLaunchSpec::new(self.program.clone())
                    .process_group()
                    .protection_domain(ProtectionDomainSpec::procage_service(self.id)),
            ),
            stream: None,
            connection: None,
        }));
        Ok(())
    }

    /// Continue polling after an error. Retirement and retry are separate
    /// turns, and losing Factotum while idle never spends a retry.
    pub fn poll(&mut self, now: Instant) -> Result<(), Error> {
        let coordinator = self.launches.poll(now);
        match self.state {
            State::Retiring(id, delay) => {
                // This launch has already failed or been cancelled. Reap a
                // late child without reporting the same attempt twice.
                let _ = self.collect_spawn();
                if let Some(child) = &mut self.supervisor {
                    child.request_termination()?;
                    if child.poll_termination()? {
                        self.supervisor = None;
                    }
                }
                if self.spawning.is_none()
                    && self.supervisor.is_none()
                    && self.launches.phase(id).is_none()
                {
                    self.state = delay.map_or(State::Stopped, |wait| State::Due(now + wait));
                }
                coordinator.map_err(Into::into)
            }
            State::Live(_) => {
                let result = coordinator
                    .map_err(Error::from)
                    .and_then(|()| self.advance(now));
                if let Err(reason) = &result {
                    let delay = self.failed(now, reason);
                    self.retire(delay)?;
                }
                result
            }
            State::Due(at) if now >= at && self.launches.ready() => {
                coordinator?;
                if let Err(error) = self.start(now) {
                    self.state = self
                        .failed(now, &error)
                        .map_or(State::Stopped, |wait| State::Due(now + wait));
                    return Err(error);
                }
                Ok(())
            }
            _ => coordinator.map_err(Into::into),
        }
    }

    fn failed(&mut self, now: Instant, reason: &Error) -> Option<Duration> {
        let delay = self.retry.failed(now);
        if delay.is_none() {
            tracing::error!(
                schema = 1,
                status = "stopped",
                service = match self.id { ServiceId::System => "system", ServiceId::Battery => "battery", ServiceId::Volume => "volume", ServiceId::Network => "network", ServiceId::Session => "session", ServiceId::Power => "power", ServiceId::Theme => "theme", ServiceId::Settings => "settings" },
                until = "next_session",
                error = ?reason,
                "sophia_live_service_provider"
            );
        }
        delay
    }

    fn advance(&mut self, now: Instant) -> Result<(), Error> {
        self.collect_spawn()?;
        let State::Live(launch) = &mut self.state else {
            return Ok(());
        };
        let id = launch.owner.registration();
        if launch.deadline.is_some_and(|at| now >= at) {
            return Err(Error::TimedOut);
        }
        match self.launches.phase(id) {
            Some(Phase::Registering) => return Ok(()),
            Some(Phase::Ready) => {
                let spec = launch.spec.take().ok_or(Error::Ended)?;
                let channel = self.launches.take_channel(id, now)?;
                self.spawning = Some(
                    std::thread::Builder::new()
                        .name("sophia-provider".into())
                        .spawn(move || {
                            let mut child = ProcessSupervisor::new(
                                SupervisedProcessKind::ServiceProvider,
                                spec,
                            );
                            let stream = child.start_with_private_role(channel)?;
                            Ok((child, stream))
                        })?,
                );
                return Ok(());
            }
            Some(Phase::Spawning | Phase::Activating) => {
                let Some(child) = &mut self.supervisor else {
                    return Ok(());
                };
                if !self.launches.activate(id, child, now)? {
                    return Ok(());
                }
                let worker = self.launches.worker_authority(id, child, now)?;
                let mut factory =
                    self.endpoint
                        .bind(worker, b"service".to_vec(), b"provider".to_vec())?;
                let connection = launch
                    .server
                    .adopt(launch.stream.take().ok_or(Error::Ended)?)
                    .map_err(|refused| refused.error)?;
                let login = factory.create(connection, now, launch.server.wake())?;
                launch.server.export_mut().install(login)?;
                launch.connection = Some((connection, factory));
            }
            Some(Phase::Active) => {}
            Some(Phase::Retiring) | None => return Err(Error::Ended),
        }
        launch.server.export_mut().poll(now)?;
        let files = launch.server.export_mut().files_mut();
        if files.advance(now)? {
            launch.server.wake().wake();
        }
        let files = launch.server.export().files();
        if files.is_revoked() {
            return Err(Error::Ended);
        }
        // A late candidate must not rescue a provider whose failure deadline
        // already passed. Check before servicing any buffered client writes.
        if files.negotiated() && self.service.state().expire(self.id, now) == ServiceHealth::Failed
        {
            return Err(Error::Silent);
        }
        if !launch.server.turn(Some(Duration::ZERO))?
            || launch.server.connection_count() != 1
            || launch.server.export().files().is_revoked()
        {
            return Err(Error::Ended);
        }
        if launch.server.export().files().negotiated() && launch.deadline.take().is_some() {
            self.retry.negotiated(now);
        }
        Ok(())
    }

    fn collect_spawn(&mut self) -> Result<(), Error> {
        if self.spawning.as_ref().is_some_and(JoinHandle::is_finished) {
            let spawn = self.spawning.take().expect("finished spawn");
            let (child, stream) = spawn
                .join()
                .map_err(|_| io::Error::other("provider spawn panicked"))??;
            self.supervisor = Some(child);
            if let State::Live(launch) = &mut self.state {
                launch.stream = Some(stream);
            }
        }
        Ok(())
    }

    /// Verify this connection's current afid custody before reporting identity.
    pub fn admitted(&mut self, now: Instant) -> Result<Option<ClientAdmissionContext>, Error> {
        let State::Live(launch) = &mut self.state else {
            return Ok(None);
        };
        let Some((connection, _)) = launch.connection else {
            return Ok(None);
        };
        let export = launch.server.export_mut();
        if !export.admitted() {
            return Ok(None);
        }
        Ok(Some(export.check_side_channel(connection, now)?))
    }

    /// Logout cancels even a pending retry. A spawn in flight retains its
    /// slot until the returned child is reaped.
    pub fn stop(&mut self) -> Result<(), Error> {
        self.retire(None)
    }

    fn retire(&mut self, delay: Option<Duration>) -> Result<(), Error> {
        let id = match &self.state {
            State::Live(launch) => launch.owner.registration(),
            State::Retiring(id, _) => *id,
            _ => {
                self.state = State::Stopped;
                return Ok(());
            }
        };
        // Drop the export and its registration guard before signalling.
        self.state = State::Retiring(id, delay);
        if let Some(child) = &mut self.supervisor {
            child.request_termination()?;
        }
        Ok(())
    }
}

impl Drop for HeadlessSession {
    fn drop(&mut self) {
        let _ = self.stop();
        // Final teardown may wait. Never detach a spawn that can return a child.
        if let Some(spawn) = self.spawning.take() {
            let _ = spawn.join();
        }
    }
}
