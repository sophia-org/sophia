//! Nonblocking launch transaction shared by role startup and replacement.
use super::spawn::{ProtectedSpawn, SpawnFailure, SpawnLease};
use super::{LaunchCoordinator, LaunchPolicy, Phase, Registration, files::EndpointBudget};
use sophia_factotum::launch::Audiences;
use sophia_runtime::authenticated_files::FileAuthenticationFactory;
use sophia_runtime::{ProcessSupervisor, SupervisorCommand};
use std::time::{Duration, Instant};

#[cfg(all(
    target_os = "linux",
    target_arch = "x86_64",
    feature = "native-pixel-pull"
))]
pub(crate) mod preparation;
#[cfg(all(
    target_os = "linux",
    target_arch = "x86_64",
    feature = "native-pixel-pull"
))]
mod pull;

pub(crate) struct Recipe {
    pub policy: LaunchPolicy,
    pub uname: Vec<u8>,
    pub aname: Vec<u8>,
}

/// Session's audiences for host services. No other role uses either value.
pub(crate) const SERVICE_READER_AUDIENCE: u64 = 10;
pub(crate) const SERVICE_PROVIDER_AUDIENCE: u64 = 11;

/// Keep the lease until the supervisor has dropped or reaped its child.
pub(crate) struct Started {
    #[cfg(all(target_os = "linux", feature = "experimental-linux-services"))]
    pub provider_stream: Option<sophia_runtime::ProviderStream>,
    pub supervisor: ProcessSupervisor,
    pub registration: Registration,
    pub factory: Box<dyn FileAuthenticationFactory>,
    /// The login for this launch's service reader endpoint, if it was granted one.
    pub reader: Option<Box<dyn FileAuthenticationFactory>>,
    #[cfg(all(
        feature = "experimental-panel-loan",
        target_os = "linux",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    pub sheet_authority: Option<super::WorkerAuthority>,
    /// The owner keeps both until the process is reaped, then retires the leaf.
    #[cfg(all(
        target_os = "linux",
        target_arch = "x86_64",
        feature = "native-pixel-pull"
    ))]
    pub pull: Option<(
        sophia_runtime::private_transfer::PullPanel,
        sophia_linux_peer::launch_limit::LaunchLimit,
    )>,
    pub lease: SpawnLease,
    pub diagnostic: Option<crate::diagnostics::application::PreparedLaunch>,
}

/// An X application can discard its optional protocol channel after exec.
/// Retain process custody without manufacturing authenticated endpoint custody.
pub(crate) struct StartedProcess {
    pub supervisor: ProcessSupervisor,
    pub lease: SpawnLease,
    pub diagnostic: Option<crate::diagnostics::application::PreparedLaunch>,
}

#[cfg_attr(
    all(
        target_os = "linux",
        target_arch = "x86_64",
        feature = "native-pixel-pull"
    ),
    expect(
        clippy::large_enum_variant,
        reason = "one launch result, moved once and never stored"
    )
)]
pub(crate) enum ApplicationStartup {
    Authenticated(Started),
    ProtocolUnavailable(StartedProcess),
}

pub(crate) struct Startup {
    #[cfg(all(target_os = "linux", feature = "experimental-linux-wm"))]
    pub(crate) wm_stream: Option<sophia_runtime::WmStreamHandoff>,
    #[cfg(all(target_os = "linux", feature = "experimental-linux-services"))]
    provider_stream: Option<sophia_runtime::ProviderStream>,
    /// For the named `network` provider alone.
    pub(crate) host_network: Option<sophia_runtime::HostNetwork>,
    #[cfg(all(
        feature = "experimental-panel-loan",
        target_os = "linux",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    pub(crate) retain_sheet_authority: bool,
    supervisor: Option<ProcessSupervisor>,
    spawning: Option<ProtectedSpawn>,
    lease: Option<SpawnLease>,
    registration: Option<Registration>,
    endpoint: EndpointBudget,
    grant: Option<sophia_runtime::EndpointGrantLease>,
    host_namespace_client: bool,
    recipe: Recipe,
    reader: Option<EndpointBudget>,
    not_before: Instant,
    deadline: Instant,
    failure: Option<String>,
    finished: bool,
    diagnostic: Option<crate::diagnostics::application::PreparedLaunch>,
    early_exit: Option<std::process::ExitStatus>,
    #[cfg(all(
        target_os = "linux",
        target_arch = "x86_64",
        feature = "native-pixel-pull"
    ))]
    pull: Option<pull::PullLaunch>,
    #[cfg(all(
        target_os = "linux",
        target_arch = "x86_64",
        feature = "native-pixel-pull"
    ))]
    preparing: Option<preparation::Preparation>,
}

impl Startup {
    /// Background retirement only: retain custody and the capacity slot until
    /// an outstanding spawn returns and its child has been reaped.
    pub(crate) fn retire(mut self) -> bool {
        let mut waited = true;
        #[cfg(all(
            target_os = "linux",
            target_arch = "x86_64",
            feature = "native-pixel-pull"
        ))]
        self.close_pull_gate();
        if let Some(spawning) = self.spawning.take() {
            spawning.cancel();
            loop {
                match spawning.poll() {
                    Ok(Some(result)) => {
                        waited = super::spawn::retire_process(result.supervisor, result.diagnostic);
                        drop(result.lease);
                        break;
                    }
                    Ok(None) => std::thread::sleep(Duration::from_millis(1)),
                    Err(_) => {
                        waited = false;
                        break;
                    }
                }
            }
        }
        if let Some(supervisor) = self.supervisor.take() {
            waited &= super::spawn::retire_process(supervisor, self.diagnostic.take());
        }
        self.lease.take();
        waited
    }

    pub(crate) fn with_diagnostic(
        mut self,
        diagnostic: Option<crate::diagnostics::application::PreparedLaunch>,
    ) -> Self {
        self.diagnostic = diagnostic;
        self
    }

    /// Let this launch also sign in as a service reader, on its own endpoint.
    pub(crate) fn with_reader(mut self, endpoint: Option<EndpointBudget>) -> Self {
        self.reader = endpoint;
        self
    }

    pub(crate) fn take_early_exit(&mut self) -> Option<std::process::ExitStatus> {
        self.early_exit.take()
    }

    pub fn new(
        supervisor: ProcessSupervisor,
        command: SupervisorCommand,
        endpoint: EndpointBudget,
        recipe: Recipe,
        now: Instant,
    ) -> Result<Self, String> {
        let SupervisorCommand::StartProcess { delay, process } = command else {
            return Err("authenticated role launch was not authorized to start".into());
        };
        if process != supervisor.process() {
            return Err("authenticated role launch process mismatch".into());
        }
        let not_before = now
            .checked_add(delay)
            .ok_or("role restart delay overflow")?;
        Ok(Self {
            #[cfg(all(
                feature = "experimental-panel-loan",
                target_os = "linux",
                target_pointer_width = "64",
                target_has_atomic = "64"
            ))]
            retain_sheet_authority: false,
            #[cfg(all(target_os = "linux", feature = "experimental-linux-wm"))]
            wm_stream: None,
            #[cfg(all(target_os = "linux", feature = "experimental-linux-services"))]
            provider_stream: None,
            host_network: None,
            supervisor: Some(supervisor),
            spawning: None,
            lease: None,
            registration: None,
            endpoint,
            grant: None,
            host_namespace_client: false,
            recipe,
            reader: None,
            not_before,
            deadline: not_before + Duration::from_secs(10),
            failure: None,
            finished: false,
            diagnostic: None,
            early_exit: None,
            #[cfg(all(
                target_os = "linux",
                target_arch = "x86_64",
                feature = "native-pixel-pull"
            ))]
            pull: None,
            #[cfg(all(
                target_os = "linux",
                target_arch = "x86_64",
                feature = "native-pixel-pull"
            ))]
            preparing: None,
        })
    }

    /// A namespace launch prepares its view after reserving a generation.
    /// Continue through the same spawn/activation transaction as fixed roles,
    /// but bind the primary endpoint to its exact captured grant.
    pub(crate) fn registered_endpoint(
        supervisor: ProcessSupervisor,
        endpoint: EndpointBudget,
        recipe: Recipe,
        registration: Registration,
        grant: sophia_runtime::EndpointGrantLease,
        now: Instant,
    ) -> Result<Self, String> {
        if grant.endpoint().scope.principal != recipe.policy.principal
            || grant.endpoint().scope.namespace.raw() != recipe.policy.namespace
            || !grant.permits(
                grant.endpoint().scope.namespace,
                sophia_protocol::ClientAuthenticationMethod::FactotumLaunch {
                    principal: recipe.policy.principal,
                    launch_generation: registration.launch_generation(),
                },
                recipe.policy.audience,
            )
        {
            return Err("namespace launch grant differs from reservation".into());
        }
        let process = supervisor.process();
        let host_namespace_client = supervisor.launch_spec().protection_domain.is_none();
        let mut startup = Self::new(
            supervisor,
            SupervisorCommand::StartProcess {
                process,
                delay: Duration::ZERO,
            },
            endpoint,
            recipe,
            now,
        )?;
        startup.registration = Some(registration);
        startup.grant = Some(grant);
        startup.host_namespace_client = host_namespace_client;
        Ok(startup)
    }

    fn has_other_companion(&self) -> bool {
        let other = false;
        #[cfg(all(target_os = "linux", feature = "experimental-linux-wm"))]
        let other = other || self.wm_stream.is_some();
        #[cfg(all(
            target_os = "linux",
            target_arch = "x86_64",
            feature = "native-pixel-pull"
        ))]
        let other = other || self.pull.is_some();
        other
    }

    /// Revoke before cancelling a spawn. Poll until cancellation returns an
    /// error before starting a replacement: an outstanding worker still counts.
    pub fn cancel(&mut self, launches: &mut LaunchCoordinator, now: Instant, reason: String) {
        self.failure.get_or_insert(reason);
        self.withdraw(launches, now);
    }

    fn withdraw(&mut self, launches: &mut LaunchCoordinator, now: Instant) {
        #[cfg(all(
            target_os = "linux",
            target_arch = "x86_64",
            feature = "native-pixel-pull"
        ))]
        self.close_pull_gate();
        if let Some(registration) = self.registration.take() {
            let _ = launches.revoke(registration, now);
        }
        if let Some(spawning) = self.spawning.as_ref() {
            spawning.cancel();
        }
    }

    /// The caller polls the shared coordinator once per turn. This transaction
    /// never waits for Factotum, protected peer discovery, or restart backoff.
    pub fn poll(
        &mut self,
        launches: &mut LaunchCoordinator,
        wake: sophia_wake::Notifier,
        now: Instant,
    ) -> Result<Option<Started>, String> {
        if self.finished {
            return Err("authenticated role launch already consumed".into());
        }
        let result = self.advance(launches, wake, now);
        if let Err(reason) = result {
            self.cancel(launches, now, reason);
            self.poll_retirement()?;
            return Ok(None);
        }
        result
    }

    /// A requested stop may race a real spawn failure. Reap either way,
    /// preserving the first failure and the spawn lease until settlement.
    pub(crate) fn poll_stop(
        &mut self,
        launches: &mut LaunchCoordinator,
        now: Instant,
    ) -> Result<(), String> {
        self.withdraw(launches, now);
        if let Err(SpawnFailure::Failed(reason)) = self.collect_spawn() {
            self.failure.get_or_insert(reason);
        }
        self.poll_retirement()
    }

    pub(crate) fn finished(&self) -> bool {
        self.finished
    }

    fn poll_retirement(&mut self) -> Result<(), String> {
        if self.spawning.is_some() {
            return Ok(());
        }
        if let Some(supervisor) = self.supervisor.as_mut() {
            supervisor
                .request_termination()
                .map_err(|e| e.to_string())?;
            if !supervisor.poll_termination().map_err(|e| e.to_string())? {
                return Ok(());
            }
        }
        if let Some(supervisor) = self.supervisor.take()
            && let (Some(diagnostic), Some(status)) = (&self.diagnostic, supervisor.exit_status())
        {
            diagnostic.exited(status);
        }
        self.diagnostic.take();
        self.lease.take();
        #[cfg(all(
            target_os = "linux",
            target_arch = "x86_64",
            feature = "native-pixel-pull"
        ))]
        self.pull.take();
        #[cfg(all(
            target_os = "linux",
            target_arch = "x86_64",
            feature = "native-pixel-pull"
        ))]
        self.preparing.take();
        self.finished = true;
        self.failure.take().map_or(Ok(()), Err)
    }

    fn collect_spawn(&mut self) -> Result<(), SpawnFailure> {
        if let Some(spawning) = self.spawning.as_ref() {
            match spawning.poll() {
                Ok(Some(result)) => {
                    self.spawning = None;
                    self.supervisor = Some(result.supervisor);
                    self.lease = Some(result.lease);
                    self.diagnostic = result.diagnostic;
                    result.result?;
                }
                Ok(None) => {}
                Err(error) => {
                    self.spawning = None;
                    return Err(SpawnFailure::Failed(error));
                }
            }
        }
        Ok(())
    }

    /// Only the validated X launch owner calls this, after its exec gate has
    /// released. Protocol retirement never grants an afid or a replacement
    /// capability; ordinary role startup continues to require authentication.
    pub(crate) fn poll_x_application(
        &mut self,
        launches: &mut LaunchCoordinator,
        wake: sophia_wake::Notifier,
        now: Instant,
    ) -> Result<Option<ApplicationStartup>, String> {
        if let Err(reason) = self.collect_spawn() {
            self.failure.get_or_insert_with(|| reason.into());
        }
        if !self.finished
            && self.failure.is_none()
            && now < self.deadline
            && self.spawning.is_none()
            && self.lease.is_some()
            && self.registration.is_some_and(|registration| {
                matches!(launches.phase(registration), None | Some(Phase::Retiring))
            })
            && let Some(supervisor) = self.supervisor.as_mut()
            && supervisor.process() == sophia_runtime::SupervisedProcessKind::NamespaceClient
        {
            supervisor.poll().map_err(|e| e.to_string())?;
            if supervisor.exit_status().is_none() && supervisor.child_id().is_some() {
                self.finished = true;
                return Ok(Some(ApplicationStartup::ProtocolUnavailable(
                    StartedProcess {
                        supervisor: self.supervisor.take().expect("spawned application"),
                        lease: self.lease.take().expect("application spawn lease"),
                        diagnostic: self.diagnostic.take(),
                    },
                )));
            }
        }
        self.poll(launches, wake, now)
            .map(|started| started.map(ApplicationStartup::Authenticated))
    }

    fn advance(
        &mut self,
        launches: &mut LaunchCoordinator,
        wake: sophia_wake::Notifier,
        now: Instant,
    ) -> Result<Option<Started>, String> {
        self.collect_spawn()?;
        if let Some(reason) = self.failure.as_ref() {
            return Err(reason.clone());
        }
        // A namespace application may finish without ever using a role. Do
        // not invent Active custody for it, or discard its real exit status.
        if let Some(supervisor) = self.supervisor.as_mut()
            && supervisor.process() == sophia_runtime::SupervisedProcessKind::NamespaceClient
        {
            supervisor.poll().map_err(|e| e.to_string())?;
            if let Some(status) = supervisor.exit_status() {
                self.early_exit = Some(status);
                return Err("namespace application exited before activation".into());
            }
        }
        if now >= self.deadline {
            return Err("authenticated role launch deadline".into());
        }
        // Channel EOF may precede delivery of the spawn result. Retain the
        // bounded worker until it reports the real process outcome; retired
        // authority still cannot activate or serve any endpoint.
        if self.spawning.is_some() {
            #[cfg(all(
                target_os = "linux",
                target_arch = "x86_64",
                feature = "native-pixel-pull"
            ))]
            self.place_pull(launches)?;
            return Ok(None);
        }
        if now < self.not_before {
            return Ok(None);
        }
        #[cfg(all(
            target_os = "linux",
            target_arch = "x86_64",
            feature = "native-pixel-pull"
        ))]
        if !self.preparation_ready(&wake)? {
            return Ok(None);
        }
        if self.registration.is_none() {
            if !launches.ready() {
                return Ok(None);
            }
            let role = self.recipe.policy.audience;
            let audiences = match self.reader {
                Some(_) => Audiences::new(&[role, SERVICE_READER_AUDIENCE]),
                None => Audiences::new(&[role]),
            }
            .map_err(|e| format!("role audiences: {e:?}"))?;
            self.registration = Some(
                launches
                    .reserve_with_audiences(self.recipe.policy, audiences, now)
                    .map_err(|e| format!("role registration: {e:?}"))?,
            );
        }
        let registration = self.registration.expect("reserved role");
        match launches.phase(registration) {
            Some(Phase::Registering) => Ok(None),
            Some(Phase::Ready) => {
                // A refusal must leave the channel unconsumed and the pull gate unopened.
                #[cfg(all(
                    target_os = "linux",
                    target_arch = "x86_64",
                    feature = "experimental-linux-wm",
                    feature = "native-pixel-pull"
                ))]
                if self.wm_stream.is_some() && self.pull.is_some() {
                    return Err("a WM stream cannot accompany a pixel source".into());
                }
                if self.host_network.is_some() && self.has_other_companion() {
                    return Err("the host network socket cannot accompany another handoff".into());
                }
                #[cfg(all(target_os = "linux", feature = "experimental-linux-services"))]
                let provider = self
                    .supervisor
                    .as_ref()
                    .and_then(|supervisor| supervisor.launch_spec().protection_domain.as_ref())
                    .and_then(|domain| domain.native_provider());
                #[cfg(all(target_os = "linux", feature = "experimental-linux-services"))]
                if provider.is_some() && (self.has_other_companion() || self.host_network.is_some())
                {
                    return Err("native provider cannot accompany another handoff".into());
                }
                let channel = launches
                    .take_channel(registration, now)
                    .map_err(|e| format!("role channel: {e:?}"))?;
                #[cfg(all(target_os = "linux", feature = "experimental-linux-services"))]
                let channel = if let Some(service) = provider {
                    let (channel, stream) =
                        channel.for_provider(service).map_err(|e| e.to_string())?;
                    self.provider_stream = Some(stream);
                    channel
                } else {
                    channel
                };
                let channel = match self.host_network.take() {
                    Some(socket) => socket.attach(channel).map_err(|error| error.to_string())?,
                    None => channel,
                };
                #[cfg(all(target_os = "linux", feature = "experimental-linux-wm"))]
                let channel = match self.wm_stream.take() {
                    Some(stream) => stream.attach(channel).map_err(|error| error.to_string())?,
                    None => channel,
                };
                #[cfg(all(
                    target_os = "linux",
                    target_arch = "x86_64",
                    feature = "native-pixel-pull"
                ))]
                let channel = self.attach_pull(channel, &wake)?;
                self.spawning = Some(ProtectedSpawn::start_using(
                    self.supervisor.take().ok_or("missing role supervisor")?,
                    channel,
                    wake,
                    self.host_namespace_client,
                    self.diagnostic.take(),
                )?);
                Ok(None)
            }
            Some(phase @ (Phase::Spawning | Phase::Activating | Phase::Active))
                if self.lease.is_some() =>
            {
                let supervisor = self
                    .supervisor
                    .as_mut()
                    .ok_or("missing role spawn result")?;
                if phase != Phase::Active
                    && !launches
                        .activate(registration, supervisor, now)
                        .map_err(|e| format!("role activation: {e:?}"))?
                {
                    return Ok(None);
                }
                let custody = launches
                    .worker_authority(registration, supervisor, now)
                    .map_err(|e| format!("role custody: {e:?}"))?;
                #[cfg(all(
                    feature = "experimental-panel-loan",
                    target_os = "linux",
                    target_pointer_width = "64",
                    target_has_atomic = "64"
                ))]
                let sheet_authority = self.retain_sheet_authority.then(|| custody.clone());
                let binding = match &self.grant {
                    Some(grant) => self.endpoint.try_bind_grant(
                        custody,
                        grant.clone(),
                        grant.endpoint(),
                        self.recipe.uname.clone(),
                        self.recipe.aname.clone(),
                    ),
                    None => self.endpoint.bind(
                        custody,
                        self.recipe.uname.clone(),
                        self.recipe.aname.clone(),
                    ),
                };
                // A busy registry leaves activation intact. Retry only the
                // custody and grant checks under the original deadline.
                let factory = match binding {
                    Ok(factory) => factory,
                    Err(sophia_9p::Errno::EAGAIN) => return Ok(None),
                    Err(error) => return Err(format!("role endpoint: {error:?}")),
                };
                let reader = match &self.reader {
                    Some(endpoint) => {
                        let custody = launches
                            .worker_authority_for_audience(
                                registration,
                                SERVICE_READER_AUDIENCE,
                                supervisor,
                                now,
                            )
                            .map_err(|e| format!("reader custody: {e:?}"))?;
                        let login = endpoint
                            .bind(custody, b"service".to_vec(), b"reader".to_vec())
                            .map_err(|e| format!("reader endpoint: {e:?}"))?;
                        Some(Box::new(login) as Box<dyn FileAuthenticationFactory>)
                    }
                    None => None,
                };
                #[cfg(all(
                    target_os = "linux",
                    target_arch = "x86_64",
                    feature = "native-pixel-pull"
                ))]
                let pull = self.finish_pull()?;
                self.finished = true;
                Ok(Some(Started {
                    #[cfg(all(target_os = "linux", feature = "experimental-linux-services"))]
                    provider_stream: self.provider_stream.take(),
                    supervisor: self.supervisor.take().expect("started role"),
                    registration,
                    factory: Box::new(factory),
                    reader,
                    #[cfg(all(
                        feature = "experimental-panel-loan",
                        target_os = "linux",
                        target_pointer_width = "64",
                        target_has_atomic = "64"
                    ))]
                    sheet_authority,
                    #[cfg(all(
                        target_os = "linux",
                        target_arch = "x86_64",
                        feature = "native-pixel-pull"
                    ))]
                    pull,
                    lease: self.lease.take().expect("protected spawn lease"),
                    diagnostic: self.diagnostic.take(),
                }))
            }
            Some(Phase::Spawning) => Ok(None),
            _ => Err("role launch authority was retired".into()),
        }
    }
}

#[path = "../../tests/support/authenticated_role_startup.rs"]
mod tests;

#[path = "../../tests/support/startup_companions.rs"]
mod companions;
