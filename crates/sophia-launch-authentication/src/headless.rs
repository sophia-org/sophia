//! Session's single provider slot on a private Darwin role stream.
//! The supervisor of the shared Factotum connection drives its own queue.
//! This owner drives the launch coordinator, the child and the role export.
//! The caller supplies the export and decides whether to restart.
use super::{
    LaunchCoordinator, LaunchPolicy, Phase, Registration, RegistrationOwner,
    files::{EndpointBudget, RoleFileFactory},
};
use sophia_9p::{ConnectionId, Errno, Limits, unix::Server};
use sophia_factotum::launch::Audiences;
use sophia_protocol::ClientAdmissionContext;
use sophia_runtime::{
    ProcessLaunchSpec, ProcessSupervisor, ProcessSupervisorError, ProtectionDomainRole,
    ProtectionDomainSpec, SupervisedProcessKind,
    authenticated_files::{AuthenticatedFiles, FileAuthenticationFactory, ProtectedFiles},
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
    Busy,
    Registration(super::Error),
    Process(ProcessSupervisorError),
    Io(io::Error),
    Login(Errno),
    Ended,
    TimedOut,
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

struct Launch<E: ProtectedFiles> {
    owner: RegistrationOwner,
    server: Server<AuthenticatedFiles<E>>,
    deadline: Instant,
    spec: Option<ProcessLaunchSpec>,
    stream: Option<UnixStream>,
    connection: Option<(ConnectionId, RoleFileFactory)>,
}

impl<E: ProtectedFiles> Drop for Launch<E> {
    fn drop(&mut self) {
        if let Some((_, factory)) = &mut self.connection
            && let Some(login) = self.server.export_mut().retire(Instant::now())
        {
            let _ = factory.retire(login);
        }
    }
}

pub struct HeadlessSession<E: ProtectedFiles> {
    launches: LaunchCoordinator,
    endpoint: EndpointBudget,
    launch: Option<Launch<E>>,
    spawning: Option<Spawn>,
    supervisor: Option<ProcessSupervisor>,
    retiring: Option<Registration>,
}

impl<E: ProtectedFiles> HeadlessSession<E> {
    /// Keep the same coordinator and endpoint budget across every replacement.
    pub fn new(launches: LaunchCoordinator) -> Self {
        Self {
            endpoint: launches.endpoint(),
            launches,
            launch: None,
            spawning: None,
            supervisor: None,
            retiring: None,
        }
    }

    pub fn ready(&self) -> bool {
        self.launches.ready() && self.launch.is_none() && self.retiring.is_none()
    }

    /// Accept only the dedicated single-role domain. Neither descriptor nor
    /// environment comes from the supplied program or from the role export.
    pub fn start(
        &mut self,
        program: PathBuf,
        policy: LaunchPolicy,
        files: E,
        limits: Limits,
        now: Instant,
    ) -> Result<Registration, Error> {
        if !self.ready() {
            return Err(Error::Busy);
        }
        if policy.role != ProtectionDomainRole::ServiceProvider || !program.is_absolute() {
            return Err(super::Error::Invalid.into());
        }
        let server = Server::new(AuthenticatedFiles::pending(files), limits)?;
        let audiences = Audiences::new(&[policy.audience]).map_err(|_| super::Error::Invalid)?;
        let owner = self.launches.reserve_owned(policy, audiences, now)?;
        let registration = owner.registration();
        self.launch = Some(Launch {
            owner,
            server,
            deadline: now + Duration::from_secs(10),
            spec: Some(
                ProcessLaunchSpec::new(program)
                    .process_group()
                    .protection_domain(ProtectionDomainSpec::procage_provider()),
            ),
            stream: None,
            connection: None,
        });
        Ok(registration)
    }

    /// One bounded turn, including when there is no client I/O. On error the
    /// owner must continue polling until retirement before starting again.
    pub fn poll(&mut self, now: Instant) -> Result<(), Error> {
        let coordinator = self.launches.poll(now);
        if let Some(id) = self.retiring {
            self.collect_spawn()?;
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
                self.retiring = None;
            }
            return coordinator.map_err(Into::into);
        }
        let result = coordinator
            .map_err(Error::from)
            .and_then(|()| self.advance(now));
        if result.is_err() {
            self.stop()?;
        }
        result
    }

    fn advance(&mut self, now: Instant) -> Result<(), Error> {
        self.collect_spawn()?;
        let Some(launch) = &mut self.launch else {
            return Ok(());
        };
        let id = launch.owner.registration();
        if now >= launch.deadline && !launch.server.export().admitted() {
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
        if !launch.server.turn(Some(Duration::ZERO))? || launch.server.connection_count() != 1 {
            return Err(Error::Ended);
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
            if let Some(launch) = &mut self.launch {
                launch.stream = Some(stream);
            }
        }
        Ok(())
    }

    /// Expose facts only after checking this connection's current afid custody.
    pub fn admitted(
        &mut self,
        now: Instant,
    ) -> Result<Option<(ClientAdmissionContext, &mut E)>, Error> {
        let Some(launch) = &mut self.launch else {
            return Ok(None);
        };
        let Some((connection, _)) = launch.connection else {
            return Ok(None);
        };
        let export = launch.server.export_mut();
        if !export.admitted() {
            return Ok(None);
        }
        let context = export.check_side_channel(connection, now)?;
        Ok(Some((context, export.files_mut())))
    }

    /// Drop the registration guard and role connection before signalling. A
    /// spawn in flight retains its slot until the returned child is reaped.
    pub fn stop(&mut self) -> Result<(), Error> {
        if let Some(launch) = self.launch.take() {
            self.retiring = Some(launch.owner.registration());
            drop(launch);
        }
        if let Some(child) = &mut self.supervisor {
            child.request_termination()?;
        }
        Ok(())
    }
}

impl<E: ProtectedFiles> Drop for HeadlessSession<E> {
    fn drop(&mut self) {
        let _ = self.stop();
        // Final teardown may wait. Never detach a spawn that can return a child.
        if let Some(spawn) = self.spawning.take() {
            let _ = spawn.join();
        }
    }
}
