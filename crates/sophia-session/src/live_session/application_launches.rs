//! One Session policy/resource owner for catalog, shortcut and startup launches.
use super::*;
use crate::application_catalog::{ApplicationLaunchCommand, CatalogProcessEnvironment};
use crate::diagnostics::application::LaunchContext;
#[cfg(target_os = "linux")]
use crate::namespace_launch::image_service::ImageHost;
use crate::namespace_launch::issuer::PortalProvider;
use crate::namespace_launch::native_windows::{NativeControls, NativeWindows};
#[cfg(target_os = "linux")]
use crate::namespace_launch::reviewed_programs::ReviewedPrograms;
use crate::namespace_launch::{
    ApplicationLink, ApplicationProcess, ApplicationRecipeSet, ApplicationWindows,
    NamespaceLaunchService, RecipeLaunchTarget, RecipeXTarget,
};
use crate::namespace_views::ApprovedEndpoint;
use sophia_9p_authority::driver::Target;
use sophia_9p_authority::windows::ImagePath;
use sophia_config::namespace_policy::{NamespacePolicyConfig, NamespaceRecipeProfile};
use sophia_protocol::namespace_view::{EndpointProtocol, ServiceAvailability, ServiceReference};
use std::{io, path::Path};

#[derive(Default)]
pub(super) struct LiveApplicationLaunches {
    prepared: Option<Prepared>,
    captures: Option<capture::SessionCaptures>,
    windows: NativeApplications,
    logout: Option<crate::session_shutdown::LogoutWait>,
    /// What marked keys start under the current lock.
    pub(super) locked: super::locked_commands::LockedCommands,
    registry: Option<Arc<Mutex<NamespaceRegistry>>>,
}

/// The native applications of this Session, one link for each connection.
#[derive(Default)]
struct NativeApplications {
    links: Option<Receiver<ApplicationLink>>,
    controls: Option<NativeControls>,
    windows: NativeWindows,
    images: Option<window_images::WindowImageFlow>,
}
mod capture;
mod logout;
struct Prepared {
    provider: Option<(String, Arc<PortalProvider>)>,
    policy: NamespacePolicyConfig,
    recipes: ApplicationRecipeSet,
    service: NamespaceLaunchService,
    targets: BTreeMap<String, RecipeLaunchTarget>,
    /// The namespaces of the X groups that are kept from agents.
    kept_groups: std::collections::BTreeSet<NamespaceId>,
    // Fixed desktop roles use small Session-owned principals. Application
    // identities occupy a separate range and are burned even on failed launch.
    next_principal: u64,
}

pub(super) struct ApplicationLaunchTurn<'a> {
    pub applications: &'a mut LiveApplicationLaunches,
    pub authentication: &'a mut crate::launch_authentication::LaunchCoordinator,
    pub wake: sophia_wake::Notifier,
}

pub(super) fn validate_configuration(
    policy: &NamespacePolicyConfig,
    normal: bool,
    factotum: bool,
    wm: bool,
    service_provider: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    policy.validate_grants()?;
    if policy.recipes.is_empty() {
        return Ok(());
    }
    if !normal || !factotum {
        return Err(
            "namespace recipes require a normal Session with Factotum launch authentication".into(),
        );
    }
    // As for a shell component, a grant needs something to read.
    if !service_provider
        && policy
            .recipes
            .values()
            .any(|recipe| !recipe.services.is_empty())
    {
        return Err("a namespace recipe reads a service with no provider".into());
    }
    if !wm
        && policy
            .recipes
            .values()
            .any(|recipe| recipe.profile == NamespaceRecipeProfile::Observer)
    {
        return Err("observer recipes require the WM inspection publication owner".into());
    }
    Ok(())
}

impl LiveApplicationLaunches {
    pub(super) fn set_portal_provider(
        &mut self,
        issuer: String,
        provider: Arc<PortalProvider>,
    ) -> io::Result<()> {
        let prepared = self
            .prepared
            .as_mut()
            .ok_or_else(|| io::Error::other("missing portal issuer"))?;
        prepared.provider = Some((issuer, provider));
        Ok(())
    }

    pub(super) fn portal_provider(&self) -> Option<&PortalProvider> {
        Some(&self.prepared.as_ref()?.provider.as_ref()?.1)
    }

    pub(super) fn prepare_notifications(
        &mut self,
        rule: &super::x_groups::NotificationRule,
        fence: sophia_portal::execution_fence::PortalExecutionFence,
        epoch: u64,
    ) -> io::Result<()> {
        let prepared = self
            .prepared
            .as_ref()
            .ok_or_else(|| io::Error::other("missing notification issuer"))?;
        let namespace = |name: &str| {
            prepared
                .targets
                .get(name)
                .map(|t| t.context.id)
                .ok_or_else(|| io::Error::other("missing notification recipe"))
        };
        let provider = PortalProvider::notifications(
            (&rule.sender, namespace(&rule.sender)?),
            (&rule.presenter, namespace(&rule.presenter)?),
            fence,
            epoch
                .try_into()
                .map_err(|_| io::Error::other("missing session epoch"))?,
        )?;
        self.set_portal_provider(rule.issuer.clone(), Arc::new(provider))
    }

    pub(super) fn refresh_inspection(&mut self, wm: Option<&LiveWmSession>) {
        let Some(prepared) = self.prepared.as_mut() else {
            return;
        };
        let Some(service) = wm
            .and_then(|wm| wm.public.as_ref())
            .and_then(|public| public.inspection.as_ref())
            .map(|inspection| &inspection.service)
        else {
            return;
        };
        let Some(generation) = service.generation() else {
            return;
        };
        for target in prepared.targets.values_mut() {
            if let Some((endpoint, owner)) = target.inspection.as_mut()
                && owner.generation() != generation
                && let Ok(next) = service.authenticated_acceptor(generation)
            {
                endpoint.service.generation = generation;
                *owner = next;
            }
        }
    }
    /// Lets the layout reach native windows. Without recipes there are none.
    pub(super) fn route_windows(
        &mut self,
        control: &mut crate::session_control::FrontendControl,
        input: &mut FrontendInput,
        acknowledgements: std::sync::mpsc::SyncSender<AuthorityClientControlAck>,
        deliveries: std::sync::mpsc::Sender<AuthorityClientInputDelivery>,
        wake: sophia_wake::Notifier,
    ) {
        if self.windows.links.is_none() {
            return;
        }
        let (sender, commands) = std::sync::mpsc::channel();
        control.serve_native_windows(sender, wake.clone());
        let windows = self.windows.windows.inputs.clone();
        input.serve_native_windows(windows, deliveries, wake.clone());
        self.windows.controls = Some(NativeControls {
            commands,
            acknowledgements,
            wake,
            held: None,
        });
    }

    pub(super) const fn native_windows(&self) -> &NativeWindows {
        &self.windows.windows
    }

    pub(super) fn kept_groups(&self) -> std::collections::BTreeSet<NamespaceId> {
        let prepared = self.prepared.as_ref();
        prepared.map_or_else(Default::default, |prepared| prepared.kept_groups.clone())
    }

    /// Whether each picture of a window may leave a record. Not if the window is
    /// kept from agents, such as a passphrase prompt, or not known any more.
    pub(super) fn pictures_recorded(
        &self,
        routes: &AuthorityClientSurfaceRoutes,
        surface: SurfaceId,
    ) -> bool {
        let Some(prepared) = &self.prepared else {
            return true;
        };
        let never = &prepared.policy.agent_never;
        if never.is_empty() {
            return true;
        }
        let Some(application) = routes.admission_for_surface(surface) else {
            return false;
        };
        let client = routes.client_for_surface(surface);
        if client.is_some_and(NativeWindows::is_native) {
            let recipe = self.windows.windows.recipe(Target {
                surface,
                application,
            });
            recipe.is_some_and(|recipe| !never.contains(recipe))
        } else {
            !prepared.kept_groups.contains(&application.namespace.id)
        }
    }

    /// Session is ending, and so are the connections of the native applications.
    pub(super) fn close_windows(&mut self) {
        self.windows.windows.close();
    }

    /// One turn of the native applications: new connections, what their
    /// windows did, what the layout asks of them, and their images.
    /// `preferred` is where a new window asks to be.
    pub(super) fn service_windows(
        &mut self,
        preferred: Rect,
        runtime: Option<&mut LiveProductionVisualRuntime>,
        layout: &mut PersistentLiveLayout,
        may_be_shown: impl FnMut(&PersistentLiveLayout, SurfaceId) -> bool,
        batches: &mut VecDeque<AuthorityObservedTransactionBatch>,
    ) {
        let NativeApplications {
            links,
            controls,
            windows,
            images,
        } = &mut self.windows;
        for link in links.iter().flat_map(Receiver::try_iter) {
            windows.connect(link);
        }
        let mut turn = windows.turn(preferred);
        if let Some(controls) = controls {
            windows.service(controls);
        }
        if let Some(images) = images {
            images.take(&mut turn, windows);
            batches.extend(turn.batches);
            let screens = match &runtime {
                Some(runtime) if images.has_windows() => window_images::Screens {
                    viewports: runtime.logical_viewports(),
                    retirements: runtime.native_retirements(),
                },
                _ => window_images::Screens::default(),
            };
            images.settle(runtime, layout, windows);
            images.submit(
                windows,
                layout,
                batches,
                &screens,
                Instant::now(),
                may_be_shown,
            );
        }
    }

    /// Before Engine takes the groups: the pixels that belong to them.
    pub(super) fn join_window_images(
        &mut self,
        groups: &mut [sophia_backend_live::LiveProductionAuthorityGroup],
    ) {
        if let Some(images) = &mut self.windows.images {
            images.join(groups);
        }
    }

    /// Startup only: capture already-bound X listeners and real service owners.
    /// The owner loop never loads recipes or resolves a new X socket path.
    pub(super) fn prepare(
        config: &PersistentXtermSessionConfig,
        registry: Arc<Mutex<NamespaceRegistry>>,
        namespaces: &BTreeMap<sophia_protocol::AuthorityListenerId, NamespaceId>,
        xauthority: &Path,
        session_generation: u64,
        wm: Option<&LiveWmSession>,
        host: Option<&sophia_runtime::service_files::HostServices>,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let policy = &config.core_config_state.active().session.namespace_policy;
        if policy.recipes.is_empty() {
            return Ok(Self {
                registry: Some(registry),
                ..Default::default()
            });
        }
        let root = config
            .core_config_source
            .path
            .as_deref()
            .and_then(Path::parent)
            .unwrap_or(Path::new("/"));
        let recipes = ApplicationRecipeSet::load(policy, root)?;
        let parent =
            std::env::var_os("XDG_RUNTIME_DIR").ok_or("recipe runtime directory absent")?;
        let service = NamespaceLaunchService::new(registry.clone(), parent.into());
        #[cfg(all(
            target_os = "linux",
            feature = "native-pixel-pull",
            any(not(test), t461_pull)
        ))]
        let service = {
            use crate::namespace_launch::{NATIVE_CGROUP_ROOT_ENV, NativeLimits};
            service.limit_native(NativeLimits::from_environment(NATIVE_CGROUP_ROOT_ENV))
        };
        #[cfg(all(
            target_os = "linux",
            feature = "native-pixel-pull",
            test,
            not(t461_pull)
        ))]
        let service = service.unlimited_native();
        let display = parse_display_number(&config.display)?;
        let layout = socket_directories::SocketDirectoryLayout::prepare(display)?;
        let mut targets = BTreeMap::new();
        let mut portals = BTreeMap::new();
        let mut x_targets = BTreeMap::new();
        let (window_links, links) = std::sync::mpsc::channel();
        // The names that every other consumer compiles its keymap from.
        let names = &config.xkb_config;
        let keymap: Arc<[u8]> = sophia_engine::SeatKeyboard::new(
            &names.rules,
            &names.model,
            &names.layout,
            &names.variant,
            &names.options,
        )?
        .keymap_text()
        .into_bytes()
        .into();
        let engine = sophia_runtime::EngineInstance::next();
        #[cfg(target_os = "linux")]
        let image_host = engine.and_then(|engine| {
            let programs = ReviewedPrograms::for_session();
            ImageHost::for_session(engine, programs)
        });
        for (index, (name, recipe)) in policy.recipes.iter().enumerate() {
            let (context, x11, inspection) = match recipe.profile {
                NamespaceRecipeProfile::SharedX | NamespaceRecipeProfile::ConfinedX { .. } => {
                    let group = match recipe.profile {
                        NamespaceRecipeProfile::ConfinedX { group } => Some(group),
                        _ => None,
                    };
                    let listener = group.map_or(
                        sophia_protocol::AuthorityListenerId::PRIMARY,
                        sophia_protocol::AuthorityListenerId,
                    );
                    let namespace = namespaces
                        .get(&listener)
                        .ok_or("recipe X group is not configured")?;
                    let context = registry
                        .lock()
                        .map_err(|_| "namespace registry poisoned")?
                        .namespace(*namespace)
                        .ok_or("recipe X namespace retired")?;
                    let x11 = if let Some(target) = x_targets.get(namespace) {
                        Arc::clone(target)
                    } else {
                        let paths = sophia_runtime::ConfinedXApplicationLaunch {
                            executable: "/usr/bin/true".into(),
                            args: Vec::new(),
                            bubblewrap: config.bubblewrap.clone(),
                            group_directory: layout.group_directory(group.map_or(
                                socket_directories::ClientGroup::Shared,
                                socket_directories::ClientGroup::Confined,
                            )),
                            cookie_file: xauthority.into(),
                            display_number: display,
                        };
                        let target = Arc::new(RecipeXTarget::capture(
                            context,
                            group,
                            reference(
                                context.id,
                                session_generation,
                                "x11",
                                EndpointProtocol::X11,
                            )?,
                            &paths,
                        )?);
                        x_targets.insert(*namespace, target.clone());
                        target
                    };
                    (context, Some(x11), None)
                }
                NamespaceRecipeProfile::Native => (confined(&registry, recipe)?, None, None),
                NamespaceRecipeProfile::Observer => {
                    let context = confined(&registry, recipe)?;
                    let inspection = wm
                        .and_then(|wm| wm.public.as_ref())
                        .and_then(|public| public.inspection.as_ref())
                        .ok_or("observer inspection owner absent")?;
                    let generation = inspection
                        .service
                        .generation()
                        .ok_or("observer inspection owner fenced")?;
                    let endpoint = ApprovedEndpoint {
                        service: ServiceReference {
                            identity: 1,
                            generation,
                            protocol: EndpointProtocol::NineP2000L,
                            interface: "inspection".into(),
                            version: 1,
                        },
                        audience: 5,
                        availability: ServiceAvailability::Available,
                    };
                    (
                        context,
                        None,
                        Some((
                            endpoint,
                            inspection.service.authenticated_acceptor(generation)?,
                        )),
                    )
                }
            };
            let application = if recipe.profile == NamespaceRecipeProfile::Native {
                let endpoint = ApprovedEndpoint {
                    service: reference(
                        context.id,
                        session_generation,
                        "application",
                        EndpointProtocol::NineP2000L,
                    )?,
                    audience: 8,
                    availability: ServiceAvailability::Available,
                };
                let windows = ApplicationWindows {
                    recipe: name.as_str().into(),
                    images: ImagePath::Unproved,
                    links: window_links.clone(),
                    keymap: keymap.clone(),
                    #[cfg(target_os = "linux")]
                    host: image_host.as_ref().map(ImageHost::for_entry),
                };
                Some((endpoint, windows))
            } else {
                None
            };
            let services = if recipe.services.is_empty() {
                None
            } else {
                let endpoint = ApprovedEndpoint {
                    // One owner for the whole Session, like inspection.
                    service: ServiceReference {
                        identity: 2,
                        generation: session_generation,
                        protocol: EndpointProtocol::NineP2000L,
                        interface: "service-reader".into(),
                        version: 1,
                    },
                    audience: crate::launch_authentication::startup::SERVICE_READER_AUDIENCE,
                    availability: ServiceAvailability::Available,
                };
                let host = host.ok_or("host service owner absent")?;
                Some((
                    endpoint,
                    service_provider::grant(host, &recipe.services, &[]),
                ))
            };
            let objects = portals
                .entry(context.id)
                .or_insert_with(|| {
                    Arc::new(sophia_portal::recipient_object::PortalObjectRecipient::new(
                        context.id,
                    ))
                })
                .clone();
            targets.insert(
                name.clone(),
                RecipeLaunchTarget {
                    context,
                    // Independent identities use one dedicated principal
                    // per policy recipe below the application range.
                    principal: if policy.grants.independent.contains(name) {
                        (1u64 << 31) + index as u64
                    } else {
                        0
                    },
                    x11,
                    inspection,
                    application,
                    services,
                    portal: (
                        ApprovedEndpoint {
                            service: reference(
                                context.id,
                                session_generation,
                                "portal-client",
                                EndpointProtocol::NineP2000L,
                            )?,
                            audience: 4,
                            availability: ServiceAvailability::Available,
                        },
                        objects,
                    ),
                    bubblewrap: config.bubblewrap.clone(),
                    host_control: config.control_socket.clone(),
                    host_inspection: config.inspection_socket.clone(),
                },
            );
        }
        Ok(Self {
            registry: Some(registry),
            logout: None,
            locked: Default::default(),
            captures: None,
            windows: NativeApplications {
                links: Some(links),
                images: engine.map(window_images::WindowImageFlow::new),
                ..Default::default()
            },
            prepared: Some(Prepared {
                provider: None,
                policy: policy.clone(),
                recipes,
                service,
                targets,
                kept_groups: policy
                    .kept_groups()
                    .filter_map(|group| {
                        namespaces.get(&sophia_protocol::AuthorityListenerId(group))
                    })
                    .copied()
                    .collect(),
                next_principal: 1 << 32,
            }),
        })
    }
}

#[path = "../../tests/support/application_recipe_launches.rs"]
mod tests;

/// A namespace of its own, with what the recipe takes part in.
fn confined(
    registry: &Mutex<NamespaceRegistry>,
    recipe: &sophia_config::namespace_policy::NamespaceRecipeConfig,
) -> Result<sophia_protocol::NamespaceContext, String> {
    use crate::namespace_launch::recipe_capability;
    let requests = recipe
        .request
        .iter()
        .fold(NamespaceCapabilities::NONE, |caps, cap| {
            caps.with_request(recipe_capability(*cap))
        });
    let capabilities = recipe.publish.iter().fold(requests, |caps, cap| {
        caps.with_publish(recipe_capability(*cap))
    });
    Ok(registry
        .lock()
        .map_err(|_| "namespace registry poisoned")?
        .create_namespace(NamespaceProfile::Confined, capabilities))
}

fn reference(
    namespace: NamespaceId,
    generation: u64,
    interface: &str,
    protocol: EndpointProtocol,
) -> Result<ServiceReference, String> {
    // One identity per actual namespace owner, shared by every recipe naming it.
    // A native namespace has no X display, and its windows take that place.
    let identity = namespace
        .raw()
        .checked_mul(2)
        .and_then(|id| id.checked_add(if interface != "portal-client" { 2 } else { 3 }))
        .ok_or("application service identity exhausted")?;
    Ok(ServiceReference {
        identity,
        generation,
        protocol,
        interface: interface.into(),
        version: 1,
    })
}

impl ApplicationLaunchTurn<'_> {
    /// Re-resolve on every preparation turn. The only signed trial target
    /// has its own X group and no issuer, portal or developer privileges.
    #[cfg(feature = "operator-trial")]
    pub(super) fn advance_launch_witness(
        &mut self,
        config: &PersistentXtermSessionConfig,
        child: &mut Option<ManagedSessionChild>,
    ) -> io::Result<()> {
        use crate::diagnostics::application::LaunchSource;
        const ID: &str = "registered:launchproof";
        let denied = || io::Error::from(io::ErrorKind::PermissionDenied);
        let app = config
            .applications
            .applications
            .get("launchproof")
            .ok_or_else(denied)?;
        let prepared = self.applications.prepared.as_mut().ok_or_else(denied)?;
        if !config.normal_session
            || app.id != "launchproof"
            || app.executable != Path::new("/launch-proof")
            || !app.arguments.is_empty()
            || prepared.policy != config.core_config_state.active().session.namespace_policy
            || prepared.policy.grants.issuers.contains_key(ID)
        {
            return Err(denied());
        }
        let command = ApplicationLaunchCommand {
            executable: app.executable.clone(),
            arguments: vec![],
            working_directory: None,
            namespace_recipe: None,
        };
        let recipe = prepared
            .recipes
            .application(ID, &command)
            .map_err(|_| denied())?
            .ok_or_else(denied)?;
        let policy = recipe.policy();
        if policy.name != "proof"
            || policy.profile != (NamespaceRecipeProfile::ConfinedX { group: 2 })
            || policy.source.is_some()
            || policy.developer_launch
            || !policy.request.is_empty()
            || !policy.publish.is_empty()
            || !policy.capture_outputs.is_empty()
        {
            return Err(denied());
        }
        if child.is_none() {
            let process = prepared.start(
                Some(ID),
                recipe,
                &command,
                self.authentication,
                self.wake.clone(),
                LaunchContext {
                    source: LaunchSource::Operator,
                    transaction: None,
                },
            )?;
            *child = Some(ManagedSessionChild::new(Some(app.id.clone()), process));
        }
        Ok(())
    }

    pub(super) fn spawn_developer(
        &mut self,
        config: &PersistentXtermSessionConfig,
        request: &sophia_protocol::developer_launch::DeveloperLaunchRequest,
    ) -> io::Result<ApplicationProcess> {
        let prepared = self
            .applications
            .prepared
            .as_mut()
            .ok_or_else(|| io::Error::other("namespace launch resources absent"))?;
        if prepared.policy != config.core_config_state.active().session.namespace_policy {
            return Err(io::Error::other(
                "namespace launch policy changed; restart required",
            ));
        }
        let recipe = prepared
            .recipes
            .developer(&request.recipe)
            .map_err(|error| io::Error::new(io::ErrorKind::PermissionDenied, error))?;
        prepared.start(
            None,
            recipe,
            &ApplicationLaunchCommand {
                executable: request.executable.clone().into(),
                arguments: request.arguments.clone(),
                working_directory: None,
                namespace_recipe: Some(request.recipe.clone()),
            },
            self.authentication,
            self.wake.clone(),
            LaunchContext {
                source: crate::diagnostics::application::LaunchSource::Developer,
                transaction: Some(u64::from(request.request)),
            },
        )
    }

    pub(super) fn spawn_registered(
        &mut self,
        config: &PersistentXtermSessionConfig,
        xauthority: &Path,
        app: &SessionApplicationSpec,
        context: LaunchContext,
    ) -> io::Result<ApplicationProcess> {
        self.spawn(
            config,
            xauthority,
            &format!("registered:{}", app.id),
            &ApplicationLaunchCommand {
                executable: app.executable.clone(),
                arguments: app.arguments.clone(),
                working_directory: None,
                namespace_recipe: None,
            },
            context,
        )
    }
    /// A program that talks over these pipes to someone outside of Session. Only
    /// with a recipe that keeps it from an agent.
    pub(super) fn spawn_prompt(
        &mut self,
        config: &PersistentXtermSessionConfig,
        app: &SessionApplicationSpec,
        pipes: [std::os::fd::OwnedFd; 2],
        running: Arc<std::sync::atomic::AtomicBool>,
    ) -> io::Result<ApplicationProcess> {
        let prepared = self
            .applications
            .prepared
            .as_mut()
            .ok_or_else(|| io::Error::other("namespace launch resources absent"))?;
        if prepared.policy != config.core_config_state.active().session.namespace_policy {
            return Err(io::Error::other(
                "namespace launch policy changed; restart required",
            ));
        }
        let command = ApplicationLaunchCommand {
            executable: app.executable.clone(),
            arguments: app.arguments.clone(),
            working_directory: None,
            namespace_recipe: None,
        };
        let recipe = prepared
            .recipes
            .application(&format!("registered:{}", app.id), &command)
            .map_err(io::Error::other)?
            .filter(|recipe| prepared.policy.agent_never.contains(&recipe.policy().name))
            .ok_or_else(|| io::Error::other("no recipe that is kept from an agent"))?;
        prepared
            .resolve(recipe, &command)?
            .start_with_pipes(
                &prepared.service,
                self.authentication,
                self.wake.clone(),
                Instant::now(),
                pipes,
                crate::namespace_launch::RunningMark::new(running, self.wake.clone()),
            )
            .map_err(io::Error::other)
    }
    pub(super) fn spawn(
        &mut self,
        config: &PersistentXtermSessionConfig,
        xauthority: &Path,
        identity: &str,
        command: &ApplicationLaunchCommand,
        context: LaunchContext,
    ) -> io::Result<ApplicationProcess> {
        let current = &config.core_config_state.active().session.namespace_policy;
        if let Some(prepared) = self.applications.prepared.as_mut() {
            if &prepared.policy != current {
                return Err(io::Error::other(
                    "namespace launch policy changed; restart required",
                ));
            }
            if let Some(recipe) = prepared
                .recipes
                .application(identity, command)
                .map_err(io::Error::other)?
            {
                return prepared.start(
                    Some(identity),
                    recipe,
                    command,
                    self.authentication,
                    self.wake.clone(),
                    context,
                );
            }
        } else if !current.recipes.is_empty() {
            return Err(io::Error::other("namespace launch resources absent"));
        }
        crate::application_catalog::spawn_application_process(
            command,
            CatalogProcessEnvironment {
                display: &config.display,
                xauthority,
                control_socket: config.control_socket.as_deref(),
                inspection_socket: config.inspection_socket.as_deref(),
                confinement: config.application_confinement(xauthority),
            },
            Some(identity),
            context,
        )
        .map(ApplicationProcess::from)
    }
}

impl Prepared {
    fn start(
        &mut self,
        identity: Option<&str>,
        recipe: Arc<sophia_config::namespace_policy::LoadedNamespaceRecipe>,
        command: &ApplicationLaunchCommand,
        authentication: &mut crate::launch_authentication::LaunchCoordinator,
        wake: sophia_wake::Notifier,
        context: LaunchContext,
    ) -> io::Result<ApplicationProcess> {
        let assignment = identity
            .and_then(|key| self.policy.grants.issuers.get(key))
            .map(|policy| {
                let mut recipes = BTreeMap::new();
                for name in policy.lifetimes.keys() {
                    let recipe = self.recipes.loaded(name).map_err(io::Error::other)?;
                    let target = self
                        .targets
                        .get(name)
                        .ok_or_else(|| io::Error::other("independent target absent"))?;
                    recipes.insert(name.clone(), (recipe, target.clone()));
                }
                Ok::<_, io::Error>(crate::namespace_launch::issuer::Assignment {
                    provider: self
                        .provider
                        .as_ref()
                        .filter(|(name, _)| Some(name.as_str()) == identity)
                        .map(|(_, provider)| provider.clone()),
                    policy: policy.clone(),
                    recipes,
                })
            })
            .transpose()?;
        self.resolve(recipe, command)?
            .start_with(
                &self.service,
                authentication,
                wake,
                Instant::now(),
                context,
                assignment,
            )
            .map_err(io::Error::other)
    }

    fn resolve(
        &mut self,
        recipe: Arc<sophia_config::namespace_policy::LoadedNamespaceRecipe>,
        command: &ApplicationLaunchCommand,
    ) -> io::Result<crate::namespace_launch::ResolvedApplicationLaunch> {
        let principal = self.next_principal;
        self.next_principal = principal
            .checked_add(1)
            .ok_or_else(|| io::Error::other("application principal exhausted"))?;
        let target = self
            .targets
            .get_mut(&recipe.policy().name)
            .ok_or_else(|| io::Error::other("selected recipe resources absent"))?;
        target.principal = principal;
        target.resolve(recipe, command).map_err(io::Error::other)
    }
}
