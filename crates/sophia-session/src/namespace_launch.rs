//! Bounded Session-owned launch scheduling for policy-selected recipe clients.
//! Selection and service approval precede this owner; no peer supplies grants.
use crate::launch_authentication::{
    LaunchCoordinator, LaunchPolicy, Phase, RegistrationOwner,
    spawn::SpawnLease,
    startup::{ApplicationStartup, Recipe, Startup},
};
use crate::namespace_views::{ApprovedEndpoint, NamespaceRecipeOwner, PublishedRecipe};
use sophia_config::namespace_policy::{LoadedNamespaceRecipe, NamespaceRecipeProfile};
use sophia_factotum::launch::Audiences;
#[cfg(all(target_os = "linux", feature = "experimental-resident-transfer"))]
use sophia_linux_peer::launch_limit::LaunchLimit;
use sophia_protocol::{
    NamespaceId,
    namespace_view::{EndpointProtocol, NAMESPACE_DIRECTORY_ENV},
};
use sophia_runtime::{
    NamespaceRegistry, ProcessLaunchSpec, ProcessSupervisor, ProtectionDomainRole, ProtectionPath,
    SupervisedProcessKind,
    authenticated_files::FileAuthenticationFactory,
    namespace_publication::{CapturedX11Socket, NamespaceListener, NamespaceViewLease},
};
use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

const MAX_CLIENTS: usize = 64;
/// How long a native application may still run after it has disconnected.
const EXIT_AFTER_DISCONNECT: Duration = Duration::from_secs(5);
mod application;
mod dispatch;
#[cfg(target_os = "linux")]
pub mod image_budget;
#[cfg(target_os = "linux")]
pub mod image_service;
#[cfg(target_os = "linux")]
pub mod images;
pub(crate) mod issuer;
#[cfg(target_os = "linux")]
pub mod native_windows;
#[cfg(target_os = "linux")]
pub mod reviewed_programs;
mod selection;
pub use application::{
    ApplicationLink, ApplicationProcess, ApplicationProcessEvent, ApplicationWindows,
    NamespaceApplicationServices,
};
pub use selection::*;
pub const NAMESPACE_CLIENT_UNAME: &[u8] = b"namespace-client";

/// Trusted policy resolution, including its containment driver and live service
/// references. An arbitrary executable is allowed; its recipe determines reach.
pub struct ClientLaunchRequest {
    pub x11_target: Option<Arc<RecipeXTarget>>,
    pub diagnostic: Option<crate::diagnostics::application::PreparedLaunch>,
    /// Stdin and stdout of the program, for someone outside of Session.
    pub pipes: Option<[std::os::fd::OwnedFd; 2]>,
    /// Goes when nothing of the program is left, however it ended.
    pub running: Option<RunningMark>,
    pub launch: ProcessLaunchSpec,
    pub recipe: Arc<LoadedNamespaceRecipe>,
    pub namespace: NamespaceId,
    pub principal: u64,
    pub approved: BTreeMap<String, ApprovedEndpoint>,
    pub x11: Vec<CapturedX11Socket>,
}

/// Is set while a program is prepared, runs or is being ended, and then wakes the owner.
pub struct RunningMark {
    set: Arc<AtomicBool>,
    wake: sophia_wake::Notifier,
}
impl RunningMark {
    pub(crate) fn new(set: Arc<AtomicBool>, wake: sophia_wake::Notifier) -> Self {
        set.store(true, Ordering::Release);
        Self { set, wake }
    }
}
impl Drop for RunningMark {
    fn drop(&mut self) {
        self.set.store(false, Ordering::Release);
        self.wake.notify();
    }
}

#[cfg(all(target_os = "linux", feature = "experimental-resident-transfer"))]
struct LimitedLaunch {
    reservation: LaunchLimit,
    authority: Option<(u32, crate::launch_authentication::WorkerAuthority)>,
}

#[cfg(all(target_os = "linux", feature = "experimental-resident-transfer"))]
impl LimitedLaunch {
    fn check(&self, pid: u32) -> std::io::Result<()> {
        self.reservation.check_member(pid)?;
        if !self
            .authority
            .as_ref()
            .is_some_and(|(inner, a)| *inner == pid && a.live().unwrap_or(false))
        {
            return Err(std::io::Error::other(
                "limited application lost launch custody",
            ));
        }
        Ok(())
    }
}

struct Slot {
    #[cfg(all(target_os = "linux", feature = "experimental-resident-transfer"))]
    limit: Option<Arc<LimitedLaunch>>,
    #[cfg(all(target_os = "linux", feature = "experimental-resident-transfer"))]
    wait_result: Option<bool>,
    occupied: Arc<AtomicUsize>,
    _running: Option<RunningMark>,
}
impl Drop for Slot {
    fn drop(&mut self) {
        // The reaper joins dispatch before dropping this slot. Never credit
        // uncertain custody, even if the leaf happens to look empty.
        #[cfg(all(target_os = "linux", feature = "experimental-resident-transfer"))]
        if let Some(limit) = self.limit.as_mut() {
            let result = Arc::get_mut(limit)
                .filter(|_| self.wait_result != Some(false))
                .ok_or_else(|| std::io::Error::other("application retirement incomplete"))
                .and_then(|limit| {
                    // Only the background reaper waits for delayed cgroup accounting.
                    let deadline = Instant::now() + Duration::from_secs(2);
                    let mut result = limit.reservation.retire();
                    while self.wait_result == Some(true)
                        && matches!(&result, Err(e) if e.kind() == std::io::ErrorKind::WouldBlock)
                        && Instant::now() < deadline
                    {
                        std::thread::sleep(Duration::from_millis(1));
                        result = limit.reservation.retire();
                    }
                    result
                });
            if let Err(error) = result {
                tracing::error!(%error, "application launch capacity withheld");
                return;
            }
        }
        self.occupied.fetch_sub(1, Ordering::AcqRel);
    }
}

/// One per Session. Preparing, running and reaping clients all spend the same
/// bound, including workers whose caller has abandoned its result.
pub struct NamespaceLaunchService {
    registry: Arc<Mutex<NamespaceRegistry>>,
    parent: PathBuf,
    slots: Arc<AtomicUsize>,
}
impl NamespaceLaunchService {
    pub fn new(registry: Arc<Mutex<NamespaceRegistry>>, parent: PathBuf) -> Self {
        Self {
            registry,
            parent,
            slots: Arc::new(AtomicUsize::new(0)),
        }
    }
    pub fn occupied(&self) -> usize {
        self.slots.load(Ordering::Acquire)
    }
    pub fn start(
        &self,
        request: ClientLaunchRequest,
        launches: &mut LaunchCoordinator,
        wake: sophia_wake::Notifier,
        now: Instant,
    ) -> Result<PendingNamespaceClient, String> {
        self.start_with(request, launches, wake, now, None)
    }
    /// Session supplies an exclusive, pre-reserved leaf. No recipe or client
    /// selects a group, and failed placement never retries without limits.
    #[cfg(all(target_os = "linux", feature = "experimental-resident-transfer"))]
    pub fn start_limited(
        &self,
        request: ClientLaunchRequest,
        launches: &mut LaunchCoordinator,
        wake: sophia_wake::Notifier,
        now: Instant,
        limit: LaunchLimit,
    ) -> Result<PendingNamespaceClient, String> {
        if request.recipe.policy().profile != NamespaceRecipeProfile::Native {
            return Err("launch limits require a native recipe".into());
        }
        self.begin(request, launches, wake, now, None, Some(limit))
    }

    pub(crate) fn start_with(
        &self,
        request: ClientLaunchRequest,
        launches: &mut LaunchCoordinator,
        wake: sophia_wake::Notifier,
        now: Instant,
        assignment: Option<issuer::Assignment>,
    ) -> Result<PendingNamespaceClient, String> {
        self.begin(
            request,
            launches,
            wake,
            now,
            assignment,
            #[cfg(all(target_os = "linux", feature = "experimental-resident-transfer"))]
            None,
        )
    }

    fn begin(
        &self,
        mut request: ClientLaunchRequest,
        launches: &mut LaunchCoordinator,
        wake: sophia_wake::Notifier,
        now: Instant,
        assignment: Option<issuer::Assignment>,
        #[cfg(all(target_os = "linux", feature = "experimental-resident-transfer"))] limit: Option<
            LaunchLimit,
        >,
    ) -> Result<PendingNamespaceClient, String> {
        if !launches.uses_namespaces(&self.registry) {
            return Err("namespace launch and authentication owners differ".into());
        }
        let expected_profile = match request.recipe.policy().profile {
            NamespaceRecipeProfile::SharedX => sophia_protocol::NamespaceProfile::ClassicShared,
            _ => sophia_protocol::NamespaceProfile::Confined,
        };
        let context = self
            .registry
            .lock()
            .map_err(|_| "namespace owner unavailable")?
            .namespace(request.namespace)
            .ok_or("namespace retired")?;
        if context.profile != expected_profile {
            return Err("recipe and namespace profiles differ".into());
        }
        if let Some(target) = &request.x11_target
            && (matches!(
                request.recipe.policy().profile,
                NamespaceRecipeProfile::Observer | NamespaceRecipeProfile::Native
            ) || !target.matches_context(context))
        {
            return Err("X application target differs from launch namespace".into());
        }
        if request.recipe.policy().profile == NamespaceRecipeProfile::SharedX {
            if request.launch.protection_domain.is_some() {
                return Err("shared-host recipe cannot silently change containment policy".into());
            }
        } else {
            let domain = request
                .launch
                .protection_domain
                .as_ref()
                .ok_or("recipe requires containment")?;
            if domain.roles().len() != 1
                || !domain
                    .roles()
                    .contains(&ProtectionDomainRole::NamespaceClient)
            {
                return Err("recipe client requires exclusive namespace-client custody".into());
            }
        }
        let audiences: Vec<_> = request
            .approved
            .values()
            .map(|e| e.audience)
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect();
        let audiences = Audiences::new(&audiences).map_err(|_| "invalid recipe audience set")?;
        let primary = request
            .approved
            .iter()
            .find(|(_, e)| e.service.protocol == EndpointProtocol::NineP2000L)
            .ok_or("recipe has no authenticated endpoint")?
            .1
            .audience;
        self.slots
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |n| {
                (n < MAX_CLIENTS).then_some(n + 1)
            })
            .map_err(|_| "namespace client capacity exhausted")?;
        let slot = Slot {
            #[cfg(all(target_os = "linux", feature = "experimental-resident-transfer"))]
            limit: limit.map(|reservation| {
                Arc::new(LimitedLaunch {
                    reservation,
                    authority: None,
                })
            }),
            #[cfg(all(target_os = "linux", feature = "experimental-resident-transfer"))]
            wait_result: None,
            occupied: self.slots.clone(),
            _running: request.running.take(),
        };
        let policy = LaunchPolicy {
            principal: request.principal,
            namespace: request.namespace.raw(),
            audience: primary,
            role: ProtectionDomainRole::NamespaceClient,
        };
        let has_issuer = assignment.is_some();
        let (registration, issuance) = if let Some(assignment) = assignment {
            let (registration, reservation, context) = launches
                .reserve_issuer(policy, audiences, now)
                .map_err(|e| format!("issuer registration: {e:?}"))?;
            (registration, Some((assignment, reservation, context)))
        } else {
            (
                launches
                    .reserve_owned(policy, audiences, now)
                    .map_err(|e| format!("recipe registration: {e:?}"))?,
                None,
            )
        };
        let generation = registration.registration().launch_generation();
        let registry = self.registry.clone();
        let parent = self.parent.clone();
        let (sender, prepared) = mpsc::sync_channel(1);
        let (reaper, lifetime) = SpawnLease::channel();
        let notification = wake
            .duplicate_notification_fd()
            .map_err(|e| e.to_string())?;
        let (gate, child_gate) =
            sophia_runtime::ExecGate::new(Some(notification)).map_err(|e| e.to_string())?;
        std::thread::Builder::new()
            .name("sophia-recipe-prepare".into())
            .spawn(move || {
                let result = prepare(
                    request, registry, parent, generation, slot, child_gate, issuance,
                );
                let _ = sender.send(result);
                wake.notify();
                if let Ok(resources) = lifetime.recv() {
                    drop(resources);
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(PendingNamespaceClient {
            has_issuer,
            handoff: None,
            registration: Some(registration),
            prepared: Some(prepared),
            reaper: Some(reaper),
            resources: None,
            startup: None,
            policy,
            finished: false,
            early_exit: None,
            gate: Some(gate),
            process_identity: None,
        })
    }
}

type IssuerContext = (
    issuer::Assignment,
    crate::launch_authentication::grants::Context,
);
type Issuance = (
    issuer::Assignment,
    sophia_runtime::provision::IssuerReservation,
    crate::launch_authentication::grants::Context,
);
struct Prepared {
    issuance: Option<IssuerContext>,
    x_application: bool,
    diagnostic: Option<crate::diagnostics::application::PreparedLaunch>,
    supervisor: Option<ProcessSupervisor>,
    names: NamespaceRecipeOwner,
    published: PublishedRecipe,
    approved: BTreeMap<String, ApprovedEndpoint>,
    slot: Slot,
}
fn prepare(
    mut request: ClientLaunchRequest,
    registry: Arc<Mutex<NamespaceRegistry>>,
    parent: PathBuf,
    generation: u64,
    slot: Slot,
    child_gate: sophia_runtime::ExecGateChild,
    issuance: Option<Issuance>,
) -> Result<Prepared, String> {
    if let Some(target) = &request.x11_target {
        let domain = target.verify()?;
        if request.launch.protection_domain.is_some() {
            request.launch.protection_domain = Some(domain);
        }
    }
    let mut names = NamespaceRecipeOwner::new(
        &parent,
        registry,
        request.namespace,
        request.principal,
        generation,
    )
    .map_err(|e| e.to_string())?;
    let (issuance, reservation) = match issuance {
        Some((a, r, c)) => (Some((a, c)), Some(r)),
        None => (None, None),
    };
    let published = names
        .publish_selected_with_issuer(
            1,
            &request.recipe,
            &request.approved,
            &request.x11,
            reservation,
        )
        .map_err(|e| e.to_string())?;
    let directory = published.namespace.lease.directory();
    request.launch = request
        .launch
        .env(NAMESPACE_DIRECTORY_ENV, directory.as_os_str());
    if let Some(domain) = request.launch.protection_domain.take() {
        request.launch.protection_domain = Some(
            domain
                .path(ProtectionPath::read_only(directory))
                .map_err(|e| e.to_string())?,
        );
    }
    let stderr = request.diagnostic.as_mut().and_then(|d| d.take_stderr());
    let supervisor = match stderr {
        Some(stderr) => ProcessSupervisor::new_with_stderr(
            SupervisedProcessKind::NamespaceClient,
            request.launch,
            stderr,
        ),
        None => ProcessSupervisor::new(SupervisedProcessKind::NamespaceClient, request.launch),
    };
    let supervisor = match request.pipes {
        Some(pipes) => supervisor.with_pipes(pipes),
        None => supervisor,
    };
    Ok(Prepared {
        issuance,
        x_application: request.x11_target.is_some(),
        supervisor: Some(supervisor.with_exec_gate(child_gate)),
        diagnostic: request.diagnostic,
        names,
        published,
        approved: request.approved,
        slot,
    })
}

pub struct ClientEndpoint {
    pub listener: NamespaceListener,
    pub view: NamespaceViewLease,
    pub factory: Box<dyn FileAuthenticationFactory>,
    pub grant: sophia_runtime::EndpointGrantLease,
}

pub struct PendingNamespaceClient {
    has_issuer: bool,
    handoff: Option<issuer::Handoff>,
    gate: Option<sophia_runtime::ExecGate>,
    process_identity: Option<crate::launch_origin::ProcessIdentity>,
    registration: Option<RegistrationOwner>,
    prepared: Option<mpsc::Receiver<Result<Prepared, String>>>,
    reaper: Option<SpawnLease>,
    resources: Option<Prepared>,
    startup: Option<Startup>,
    policy: LaunchPolicy,
    finished: bool,
    early_exit: Option<std::process::ExitStatus>,
}
impl PendingNamespaceClient {
    /// Trusted Session input for this issuer launch only. Neither the launched
    /// process nor its recipe supplies the object, policy or security interval.
    pub fn approve_handoff(
        &mut self,
        recipe: String,
        approval: sophia_portal::handoff::Approval,
        policy: Arc<dyn sophia_portal::coordinator::PortalPolicy>,
        fence: sophia_portal::execution_fence::PortalExecutionFence,
    ) -> Result<(), &'static str> {
        let revision = fence.revision();
        if self.finished
            || !self.has_issuer
            || self.handoff.is_some()
            || recipe.is_empty()
            || !fence.live()
        {
            return Err("handoff requires one pending issuer and a live security interval");
        }
        self.handoff = Some(issuer::Handoff {
            recipe,
            approval,
            policy,
            revision,
            fence,
        });
        Ok(())
    }

    /// Call after the shared coordinator's owner turn. Pending work never waits
    /// for filesystem access, Factotum or Bubblewrap on this thread.
    pub fn poll(
        &mut self,
        launches: &mut LaunchCoordinator,
        wake: sophia_wake::Notifier,
        now: Instant,
    ) -> Result<Option<RunningNamespaceClient>, String> {
        if self.finished {
            return Err("namespace launch already consumed".into());
        }
        let result = self.advance(launches, wake, now);
        if result.is_err() {
            self.early_exit = self.startup.as_mut().and_then(Startup::take_early_exit);
            self.retire();
            self.finished = true;
        }
        result
    }

    /// A process exit before activation is not an authenticated running client.
    pub fn take_exit_status(&mut self) -> Option<std::process::ExitStatus> {
        self.early_exit.take()
    }
    fn capture_provenance(&mut self) -> Result<(), String> {
        if let Some(gate) = self.gate.as_mut()
            && let Some(pid) = gate.poll().map_err(|e| e.to_string())?
        {
            self.process_identity = Some(
                crate::launch_origin::read_process(pid)
                    .ok_or("gated application provenance absent")?
                    .identity,
            );
            #[cfg(all(target_os = "linux", feature = "experimental-resident-transfer"))]
            if let Some(limit) = self
                .resources
                .as_mut()
                .expect("prepared namespace")
                .slot
                .limit
                .as_mut()
            {
                Arc::get_mut(limit)
                    .expect("undispatched launch")
                    .reservation
                    .place(pid)
                    .map_err(|e| format!("application placement: {e}"))?;
            }
            // Capture before exec: an X connection can arrive immediately
            // after release, before authentication activation finishes.
            self.gate
                .take()
                .expect("gated launch")
                .release()
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    fn advance(
        &mut self,
        launches: &mut LaunchCoordinator,
        wake: sophia_wake::Notifier,
        now: Instant,
    ) -> Result<Option<RunningNamespaceClient>, String> {
        let registration = self
            .registration
            .as_ref()
            .ok_or("namespace launch cancelled")?
            .registration();
        if (self.startup.is_none() || self.gate.is_some())
            && matches!(launches.phase(registration), None | Some(Phase::Retiring))
        {
            return Err("namespace launch authority retired".into());
        }
        if self.resources.is_none() {
            match self
                .prepared
                .as_ref()
                .expect("preparation receiver")
                .try_recv()
            {
                Ok(result) => self.resources = Some(result?),
                Err(mpsc::TryRecvError::Empty) => return Ok(None),
                Err(mpsc::TryRecvError::Disconnected) => {
                    return Err("recipe preparation worker stopped".into());
                }
            }
        }
        match self
            .resources
            .as_ref()
            .expect("prepared namespace")
            .names
            .namespace_is_live()
            .map_err(|e| e.to_string())?
        {
            Some(true) => {}
            Some(false) => return Err("application namespace retired".into()),
            None => return Ok(None),
        }
        self.capture_provenance()?;
        let resources = self.resources.as_mut().expect("prepared namespace");
        if self.startup.is_none() {
            let primary = resources
                .published
                .namespace
                .listeners
                .first()
                .ok_or("recipe exposes no 9P endpoint")?;
            let grant = resources
                .published
                .grant(&primary.endpoint.endpoint)
                .ok_or("primary endpoint grant absent")?
                .clone();
            let audience = resources
                .approved
                .values()
                .find(|e| e.service == primary.endpoint.endpoint.service)
                .ok_or("primary service absent")?
                .audience;
            let policy = LaunchPolicy {
                audience,
                ..self.policy
            };
            self.startup = Some(
                Startup::registered_endpoint(
                    resources.supervisor.take().expect("prepared supervisor"),
                    launches.endpoint(),
                    Recipe {
                        policy,
                        uname: NAMESPACE_CLIENT_UNAME.to_vec(),
                        aname: primary
                            .endpoint
                            .endpoint
                            .service
                            .interface
                            .as_bytes()
                            .to_vec(),
                    },
                    registration,
                    grant,
                    now,
                )?
                .with_diagnostic(resources.diagnostic.take()),
            );
        }
        let startup = self.startup.as_mut().expect("namespace startup");
        let started = if resources.x_application && self.gate.is_none() {
            startup.poll_x_application(launches, wake.clone(), now)?
        } else {
            startup
                .poll(launches, wake.clone(), now)?
                .map(ApplicationStartup::Authenticated)
        };
        let Some(started) = started else {
            return Ok(None);
        };
        let mut resources = self.resources.take().expect("prepared resources");
        let (supervisor, diagnostic, lease, factory) = match started {
            ApplicationStartup::Authenticated(started) => (
                started.supervisor,
                started.diagnostic,
                started.lease,
                Some(started.factory),
            ),
            ApplicationStartup::ProtocolUnavailable(started) => {
                (started.supervisor, started.diagnostic, started.lease, None)
            }
        };
        // Install retirement custody before any fallible endpoint binding.
        let mut running = RunningNamespaceClient {
            x_application: resources.x_application,
            registration: self.registration.take(),
            supervisor: Some(supervisor),
            diagnostic,
            names: Some(resources.names),
            slot: Some(resources.slot),
            lease: Some(lease),
            reaper: self.reaper.take(),
            endpoints: Vec::new(),
            services: Vec::new(),
            exit_by: None,
        };
        #[cfg(all(target_os = "linux", feature = "experimental-resident-transfer"))]
        if let Some(limit) = running.slot.as_mut().expect("running slot").limit.as_mut() {
            let supervisor = running.supervisor.as_mut().expect("started supervisor");
            let pid = supervisor
                .peer_id()
                .ok_or("limited application peer absent")?;
            let limit = Arc::get_mut(limit).expect("undispatched launch");
            limit.authority = Some((
                pid,
                launches
                    .worker_authority(registration, supervisor, now)
                    .map_err(|e| format!("limited application custody: {e:?}"))?,
            ));
            limit
                .check(pid)
                .map_err(|e| format!("application membership: {e}"))?;
        }
        if factory.is_none() {
            running.revoke_protocol();
            self.finished = true;
            return Ok(Some(running));
        }
        if let Some((assignment, context)) = resources.issuance.take() {
            let published = resources
                .published
                .issuer
                .take()
                .ok_or("missing issuer listener")?;
            let parent = resources.published.namespace.lease.clone();
            let revision = parent.view().revision;
            let office = issuer::Office {
                assignment,
                handoff: self.handoff.take(),
                registry: running
                    .names
                    .as_ref()
                    .expect("live namespace")
                    .registry_ref(),
                context,
                parent,
                wake: wake.clone(),
                issued: Vec::new(),
                launch: registration.launch_generation(),
            };
            let listener = published
                .start_with(
                    running.supervisor.as_mut().expect("activated supervisor"),
                    Box::new(office),
                )
                .map_err(|e| e.to_string())?;
            running
                .services
                .push(dispatch::serve_issuer(listener, revision, wake)?);
        }
        let mut primary_factory = factory;
        for listener in std::mem::take(&mut resources.published.namespace.listeners) {
            let endpoint_grant = resources
                .published
                .grant(&listener.endpoint.endpoint)
                .ok_or("endpoint grant absent")?
                .clone();
            let factory = if let Some(factory) = primary_factory.take() {
                factory
            } else {
                let grant = resources
                    .published
                    .grant(&listener.endpoint.endpoint)
                    .ok_or("endpoint grant absent")?
                    .clone();
                let audience = resources
                    .approved
                    .values()
                    .find(|e| e.service == listener.endpoint.endpoint.service)
                    .ok_or("endpoint service absent")?
                    .audience;
                let authority = launches
                    .worker_authority_for_audience(
                        registration,
                        audience,
                        running.supervisor.as_mut().expect("started supervisor"),
                        now,
                    )
                    .map_err(|e| format!("recipe endpoint custody: {e:?}"))?;
                Box::new(
                    launches
                        .endpoint()
                        .bind_grant(
                            authority,
                            grant,
                            &listener.endpoint.endpoint,
                            NAMESPACE_CLIENT_UNAME.to_vec(),
                            listener
                                .endpoint
                                .endpoint
                                .service
                                .interface
                                .as_bytes()
                                .to_vec(),
                        )
                        .map_err(|e| format!("recipe endpoint binding: {e:?}"))?,
                )
            };
            running.endpoints.push(ClientEndpoint {
                listener,
                factory,
                grant: endpoint_grant,
                view: resources.published.namespace.lease.clone(),
            });
        }
        self.finished = true;
        Ok(Some(running))
    }

    fn retire(&mut self) {
        // Cancel on the owner before retiring a worker whose spawn is waiting
        // in pre_exec. Otherwise the two retirement owners could wait on it.
        self.gate.take();
        self.registration.take();
        if let Some(resources) = self.resources.as_mut() {
            resources.names.revoke_grants();
        }
        if let Some(reaper) = self.reaper.take() {
            reaper.retire(RetiredPending {
                startup: self.startup.take(),
                _resources: self.resources.take(),
                _prepared: self.prepared.take(),
            });
        }
    }
}

impl Drop for PendingNamespaceClient {
    fn drop(&mut self) {
        self.retire();
    }
}

struct RetiredPending {
    startup: Option<Startup>,
    _resources: Option<Prepared>,
    _prepared: Option<mpsc::Receiver<Result<Prepared, String>>>,
}
impl Drop for RetiredPending {
    fn drop(&mut self) {
        if let Some(startup) = self.startup.take() {
            let _waited = startup.retire();
            #[cfg(all(target_os = "linux", feature = "experimental-resident-transfer"))]
            if let Some(resources) = &mut self._resources {
                resources.slot.wait_result = Some(_waited);
            }
        }
    }
}

/// Keeps the view, grant owners and spawn thread alive through the child's
/// lifetime. Dispatch must retain each endpoint view while serving its streams.
pub struct RunningNamespaceClient {
    x_application: bool,
    diagnostic: Option<crate::diagnostics::application::PreparedLaunch>,
    registration: Option<RegistrationOwner>,
    supervisor: Option<ProcessSupervisor>,
    names: Option<NamespaceRecipeOwner>,
    slot: Option<Slot>,
    lease: Option<SpawnLease>,
    reaper: Option<SpawnLease>,
    endpoints: Vec<ClientEndpoint>,
    services: Vec<dispatch::DispatchWorker>,
    /// Set when a native application has disconnected.
    exit_by: Option<Instant>,
}
impl RunningNamespaceClient {
    pub(super) fn protocol_available(&self) -> bool {
        self.registration.is_some()
    }
    fn revoke_protocol(&mut self) {
        self.registration.take();
        self.names.as_mut().expect("live view").revoke_grants();
        self.endpoints.clear();
        for service in &self.services {
            service.stop();
        }
    }
    /// The supervised process (Bubblewrap monitor for a protected launch).
    /// Keep this distinct from the actual peer identity used for admission.
    pub fn process_id(&self) -> Option<u32> {
        self.supervisor
            .as_ref()
            .and_then(ProcessSupervisor::child_id)
    }
    pub fn take_endpoints(&mut self) -> Vec<ClientEndpoint> {
        std::mem::take(&mut self.endpoints)
    }
    pub fn peer_id(&self) -> Option<u32> {
        self.supervisor
            .as_ref()
            .and_then(ProcessSupervisor::peer_id)
    }
    pub fn poll(
        &mut self,
        launches: &LaunchCoordinator,
        now: Instant,
    ) -> Result<Option<std::process::ExitStatus>, String> {
        // Peer-channel EOF can retire authority before this owner observes the
        // same process exit. A reaped status is the terminal process outcome.
        let supervisor = self
            .supervisor
            .as_mut()
            .ok_or("namespace client process absent")?;
        supervisor.poll().map_err(|e| e.to_string())?;
        let status = supervisor.take_exit_status();
        if let (Some(diagnostic), Some(status)) = (&self.diagnostic, status) {
            diagnostic.exited(status);
        }
        if status.is_some() {
            self.registration.take();
            self.names.as_mut().expect("live view").revoke_grants();
            return Ok(status);
        }
        // After a disconnect the workers were told to stop: how they end says
        // nothing about the process.
        if self.registration.is_some() && self.services.iter().any(dispatch::DispatchWorker::failed)
        {
            self.registration.take();
            self.names.as_mut().expect("live view").revoke_grants();
            return Err("namespace endpoint worker stopped".into());
        }
        // A retired service/grant is local to that endpoint. Its normal worker
        // exit must not revoke the client's unrelated services or process.
        self.services.retain(|service| !service.finished());
        match self
            .names
            .as_ref()
            .expect("live view")
            .namespace_is_live()
            .map_err(|e| e.to_string())?
        {
            Some(true) => {}
            Some(false) => return Err("application namespace retired".into()),
            None => return Ok(None),
        }
        if self
            .registration
            .as_ref()
            .is_none_or(|owner| launches.phase(owner.registration()) != Some(Phase::Active))
        {
            self.revoke_protocol();
            // An application disconnects before it exits, and may still have
            // something to save.
            if !self.x_application
                && now >= *self.exit_by.get_or_insert(now + EXIT_AFTER_DISCONNECT)
            {
                return Err("application still running after its disconnect".into());
            }
        }
        Ok(None)
    }
}
impl Drop for RunningNamespaceClient {
    fn drop(&mut self) {
        self.registration.take();
        if let Some(names) = self.names.as_mut() {
            names.revoke_grants();
        }
        if let Some(reaper) = self.reaper.take() {
            reaper.retire(RetiredProcess {
                supervisor: self.supervisor.take(),
                diagnostic: self.diagnostic.take(),
                _names: self.names.take(),
                _services: std::mem::take(&mut self.services),
                _lease: self.lease.take(),
                _slot: self.slot.take(),
            });
        }
    }
}

struct RetiredProcess {
    supervisor: Option<ProcessSupervisor>,
    diagnostic: Option<crate::diagnostics::application::PreparedLaunch>,
    _names: Option<NamespaceRecipeOwner>,
    _services: Vec<dispatch::DispatchWorker>,
    _lease: Option<SpawnLease>,
    // Last, after the supervisor and every dispatch worker.
    _slot: Option<Slot>,
}
impl Drop for RetiredProcess {
    fn drop(&mut self) {
        if let Some(supervisor) = self.supervisor.take() {
            let _waited = crate::launch_authentication::spawn::retire_process(
                supervisor,
                self.diagnostic.take(),
            );
            #[cfg(all(target_os = "linux", feature = "experimental-resident-transfer"))]
            if let Some(slot) = &mut self._slot {
                slot.wait_result = Some(_waited);
            }
        }
    }
}

#[path = "../tests/support/namespace_client_launch.rs"]
mod tests;
