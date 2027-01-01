pub(crate) fn run_persistent_xterm_session(
    args: &[String],
    stage: &mut crate::diagnostics::SessionRunStage,
) -> Result<(), Box<dyn std::error::Error>> {
    run_session(args, stage, SessionEntry::Local(None), LiveMetadataBroker::start)
}

enum SessionEntry {
    Local(Option<Box<dyn OperatorHost>>),
    #[cfg(feature = "remote-login")]
    Remote(Box<crate::operator::RemoteStartup>),
}

/// The xterm that a proof session starts. An ordinary desktop starts only its
/// profile's applications, so it must not need one.
fn resolve_proof_terminal(
    config: &PersistentXtermSessionConfig,
) -> Result<Option<std::path::PathBuf>, Box<dyn std::error::Error>> {
    if config.normal_session || config.client.is_some() {
        return Ok(None);
    }
    crate::support::resolve_external_probe_binary("xterm", &config.terminal).map(Some)
}

fn run_session(
    args: &[String],
    stage: &mut crate::diagnostics::SessionRunStage,
    entry: SessionEntry,
    start_broker: impl FnOnce() -> Result<LiveMetadataBroker, Box<dyn std::error::Error>>,
) -> Result<(), Box<dyn std::error::Error>> {
    let Some(startup::Prepared {
        mut config,
        development_admission,
    }) = startup::prepare(args)?
    else {
        return Ok(());
    };
    match &entry {
        SessionEntry::Local(None) => (),
        SessionEntry::Local(Some(host)) => host.validate(&config)?,
        #[cfg(feature = "remote-login")]
        SessionEntry::Remote(startup) => remote_login::validate(startup, &config)?,
    }
    let personal_login = (!matches!(entry, SessionEntry::Local(None)) && config.native_scanout)
        .then(|| login::personal(&config)).transpose()?;
    record_loaded_session_profiles(&config)?;
    let prepared_public_launch = LiveWmSession::prepare_public_launch(&mut config)?;
    let terminal = resolve_proof_terminal(&config)?;
    // The display number first: the socket's place is inside this display's
    // layout, so it cannot be prepared before the display is known.
    let display_number = parse_display_number(&config.display)?;
    let bound_socket_path = prepare_display_socket(&config.socket_path, display_number)?;
    let (mut xauthority, xauthority_cookie) = if config.x_groups.confined.is_empty() {
        LiveXAuthorityFile::create(display_number)?
    } else {
        // A confined application looks its cookie up under the sandbox hostname.
        let sandbox = sophia_runtime::PROTECTION_DOMAIN_HOSTNAME.as_bytes();
        LiveXAuthorityFile::create_with_local_hosts(display_number, &[sandbox])?
    };
    // Every producer the owner loop inspects gets this before it can publish
    // anything the owner would otherwise sleep past.
    let owner_wake = OwnerWake::new()?;
    let session_generation = NEXT_SESSION_GENERATION
        .try_update(Ordering::Relaxed, Ordering::Relaxed, |generation| {
            generation.checked_add(1)
        })
        .map_err(|_| "Sophia session generation exhausted")?;
    let namespace_registry = Arc::new(Mutex::new(NamespaceRegistry::new(session_generation)?));
    // One authenticator and launch owner serve startup and the running Session.
    // Starting them here lets role launches register before spawning a peer;
    // moving into the owner loop must not replace their generation or budgets.
    let (session_unlock_authenticator, launch_service) =
        lock_authenticator::start_session_authenticator(config.factotum.as_ref(), owner_wake.notifier());
    let mut authenticated_launches = crate::launch_authentication::LaunchCoordinator::new(
        launch_service, namespace_registry.clone());
    let independent = config.core_config_state.active().session.namespace_policy.grants.maximum;
    if independent > 0 {
        authenticated_launches.configure_issuers(independent).map_err(|e|format!("independent grant budget: {e:?}"))?;
    }
    let mut scripting = LiveControlState::start(&mut config);
    scripting.set_owner_wake(&owner_wake.notifier());
    let gpu_admission = sophia_backend_live::LiveGpuAdmission::new(
        config
            .session_profile
            .candidate()
            .excluded_gpus
            .iter()
            .cloned(),
    )?;
    let mut seat_controller = config
        .native_scanout
        .then(|| {
            sophia_backend_live::LiveSeatController::open_with_gpu_admission(gpu_admission.clone())
        })
        .transpose()?;
    if let Some(controller) = seat_controller.as_mut() {
        if let (Some(seat), Some(admission)) = (&config.development_seat, &development_admission) {
            admission.check_opened_seat(controller.device_opener().name(), &seat.attest()?)?;
        }
        if let Some(before) = personal_login
            && (controller.device_opener().name() != before.seat || login::personal(&config)? != before)
        {
            return Err("personal login changed or libseat opened another seat".into());
        }
        controller.set_owner_wake(owner_wake.notifier());
        crate::session_println!(
            "sophia_live_seat schema=1 status=active seat={}",
            controller.name()
        );
    }
    let initial_head_mapping = match config.output_profile.current().mirror_fit() {
        Some(sophia_config::DesktopMirrorFit::Cover) => sophia_protocol::OutputHeadMapping::Cover,
        Some(sophia_config::DesktopMirrorFit::Exact) => sophia_protocol::OutputHeadMapping::Exact,
        Some(sophia_config::DesktopMirrorFit::Fit) | None => {
            sophia_protocol::OutputHeadMapping::Fit
        }
    };
    // Subscribe before inventory discovery so a device change during startup
    // remains queued for authoritative reconstruction in the owner loop.
    let mut output_topology_monitor = seat_controller
        .as_ref()
        .map(|controller| {
            sophia_backend_live::LiveDrmTopologyMonitor::open_with_gpu_admission(
                controller.device_opener().name(),
                gpu_admission.clone(),
            )
        })
        .transpose()?;
    if let Some(monitor) = output_topology_monitor.as_mut() {
        monitor.initialize_render_inventory()?;
    }
    let (mut native_scanout, startup_realization, activation, initial_output_recovery) =
        if let Some(controller) = seat_controller.as_mut() {
            let Some(startup) = output_replacement::wait_for_startup_output(
                controller,
                output_topology_monitor
                    .as_mut()
                    .expect("native startup subscribed to topology"),
                config.output_profile.current(),
                &mut scripting,
                &owner_wake,
                initial_head_mapping,
                &config.cursor_resolution.asset,
            )?
            else {
                return Ok(());
            };
            (
                Some(startup.native),
                Some(startup.realization),
                Some(startup.activation),
                startup.recovery,
            )
        } else {
            (
                None,
                None,
                None,
                output_replacement::OutputRecovery::default(),
            )
        };
    let x_namespace = namespace_registry
        .lock()
        .map_err(|_| "Sophia namespace registry lock was poisoned")?
        .create_namespace(config.namespace_profile, config.x_groups.recipe_capabilities(
            socket_directories::ClientGroup::Shared, config.namespace_capabilities, &config.core_config_state.active().session.namespace_policy));
    let mut x_namespaces = std::collections::BTreeMap::from([
        (sophia_protocol::AuthorityListenerId::PRIMARY, x_namespace.id),
    ]);
    let private_namespace = || {
        namespace_registry.lock()
            .map_err(|_| "Sophia namespace registry lock was poisoned")
            .map(|mut registry| registry.create_namespace(NamespaceProfile::Confined, NamespaceCapabilities::NONE).id)
    };
    // Keep the enrolled Assistant immediately after primary X. Optional
    // roles must not change its launch registration across logins.
    let registered = match &entry {
        SessionEntry::Local(host) => host.is_some(),
        #[cfg(feature = "remote-login")]
        SessionEntry::Remote(startup) => startup.selection.agent.is_some(),
    };
    let assistant_namespace = (registered && config.native_scanout).then(private_namespace).transpose()?;
    let mut group_listeners = Vec::new();
    let group_layout = socket_directories::SocketDirectoryLayout::prepare(display_number)?;
    let group_sockets = prepare_confined_group_sockets(&group_layout, &config.x_groups.confined)?;
    for (id, path) in &group_sockets {
        let context = namespace_registry.lock()
            .map_err(|_| "Sophia namespace registry lock was poisoned")?
            .create_namespace(NamespaceProfile::Confined, config.x_groups.recipe_capabilities(
                socket_directories::ClientGroup::Confined(*id), NamespaceCapabilities::NONE, &config.core_config_state.active().session.namespace_policy));
        let listener = sophia_protocol::AuthorityListenerId(*id);
        x_namespaces.insert(listener, context.id);
        group_listeners.push((listener, path.clone(), context));
    }
    let xtest_listener = match config.x_groups.xtest {
        Some(socket_directories::ClientGroup::Confined(id)) => sophia_protocol::AuthorityListenerId(id),
        _ => sophia_protocol::AuthorityListenerId::PRIMARY,
    };
    // The lock role has a private policy namespace and no portal participation.
    // It does not join any X listener's namespace or change X admission.
    let lock_namespace = if config.lock_provider.is_some() && config.factotum.is_some() {
        Some(private_namespace()?)
    } else { None };
    let output_namespace = if config.output_process.is_some() && config.factotum.is_some() {
        Some(private_namespace()?)
    } else { None };
    let wm_namespace = private_namespace()?;
    let public_policy_launch = LiveWmSession::activate_public_launch_authenticated(
        &mut config, prepared_public_launch, WmStartupContext {
            launches: &mut authenticated_launches, namespace: wm_namespace,
            wake: &owner_wake, registration: None,
        })?;
    match entry {
        SessionEntry::Local(None) => (),
        SessionEntry::Local(Some(mut host)) => {
            let namespace = match assistant_namespace {
                Some(id) => id,
                None => namespace_registry.lock()
                    .map_err(|_| "Sophia namespace registry lock was poisoned")?
                    .create_namespace(NamespaceProfile::Confined, host.namespace_capabilities()).id,
            };
            scripting.operator = Some(host.connect(
                &mut authenticated_launches, namespace, &namespace_registry,
                owner_wake.notifier(),
            )?);
            scripting.operator_host = Some(host);
        }
        #[cfg(feature = "remote-login")]
        SessionEntry::Remote(startup) => {
            scripting.remote = Some(remote_login::Owner::new(
                *startup, &mut authenticated_launches, config.factotum.as_ref().ok_or("missing lock service")?,
                owner_wake.notifier(), assistant_namespace.map(|id| id.raw()),
            )?);
        }
    }
    scripting.admit_agent(&config, &namespace_registry, &x_namespaces)?;
    let mut output_authority_capabilities = None;
    let mut startup_output_activation = None;
    let mut startup_fallback_connector = None;
    if let Some(prepared) = activation {
        let realization = startup_realization
            .as_ref()
            .expect("native owner has a resolved profile");
        startup_fallback_connector.clone_from(&realization.fallback_connector);
        startup_output_activation = prepared.plan;
        output_authority_capabilities = Some(prepared.capabilities);
    }
    let device_map =
        sophia_backend_live::NativeLibinputDeviceMap::new(SeatId::from_raw(SESSION_SEAT_RAW))
            .with_keyboard_device(DeviceId::from_raw(SESSION_KEYBOARD_DEVICE_RAW))
            .with_pointer_device(DeviceId::from_raw(SESSION_POINTER_DEVICE_RAW));
    let opening = Instant::now();
    let mut physical_input = open_session_physical_input(
        &config,
        device_map,
        seat_controller
            .as_ref()
            .map(sophia_backend_live::LiveSeatController::device_opener),
        &owner_wake.notifier(),
    )?;
    if let Some(operator) = scripting.operator.as_mut()
        && operator.requires_local_review()
    {
        let Some(SessionPhysicalInput::Threaded(poller)) = physical_input.as_ref() else {
            return Err("operator review requires native input".into());
        };
        operator.select_owner_keyboard(
            device_map.seat,
            config.native_scanout,
            &poller.device_inventory(),
            |node| poller.owner_keyboards(node),
        ).map_err(|_| "operator review requires a trusted display and keyboard")?;
    }
    #[cfg(feature = "remote-login")]
    if let Some(owner) = &mut scripting.remote {
        let Some(SessionPhysicalInput::Threaded(poller)) = physical_input.as_ref() else {
            return Err("remote review requires a physical keyboard".into());
        };
        owner.select_keyboard(device_map.seat, &poller.device_inventory(),
            |node| poller.owner_keyboards(node))?;
    }
    if let Some(physical_input) = physical_input.as_ref() {
        let open_usec = opening.elapsed().as_micros();
        let policy = physical_input.policy_report();
        crate::session_println!(
            "sophia_live_session_input_pipeline schema=4 status=poller_ready source={} seat={} devices={} active={} keyboards={} pointers={} touch={} tap_capable={} tap_enabled={} pointer_configured={} settings_unsupported={} open_usec={open_usec}",
            if policy.udev_managed { "udev" } else { "paths" },
            config.input_seat.as_deref().unwrap_or("explicit"),
            policy.devices_added,
            policy.active_devices,
            policy.keyboards,
            policy.pointers,
            policy.touch_devices,
            policy.tap_capable,
            policy.tap_enabled,
            policy.pointer_configured,
            // A preference a device did not have is skipped, not refused. It is
            // counted here so the skip is visible rather than silent.
            policy.pointer_settings_unsupported
        );
        std::io::stdout().flush()?;
    }
    let initial_outputs = native_scanout
        .as_ref()
        .map(LiveProductionNativeScanout::outputs)
        .unwrap_or_else(|| vec![sophia_engine::HeadlessOutput::deterministic()]);
    let output_authority_bootstrap = if public_policy_launch.is_some() {
        match (
            output_authority_capabilities.take(),
            native_scanout.as_ref(),
        ) {
            (Some(capabilities), Some(native)) => {
                let snapshot = native.output_authority_snapshot(1)?;
                let startup_candidate = startup_output_activation
                    .as_ref()
                    .map(|plan| {
                        prepare_native_output_authority_candidate(
                            plan,
                            &capabilities,
                            &snapshot,
                            initial_head_mapping,
                        )
                    })
                    .transpose()?;
                Some(LiveOutputAuthorityBootstrap {
                    snapshot,
                    capabilities,
                    startup_candidate,
                    fallback_connector: startup_fallback_connector.take(),
                    realized_policy_keys: startup_realization
                        .as_ref()
                        .map(|realization| realization.policy_keys.clone()),
                })
            }
            (None, _) => None,
            (Some(_), None) => {
                return Err("output authority capabilities lost their native owner".into());
            }
        }
    } else {
        None
    };
    let mut wm_session = LiveWmSession::from_config(
        &config,
        &initial_outputs,
        public_policy_launch,
        output_authority_bootstrap,
    )?;
    let policy_map_mode = LivePolicyMapMode::from_external_wm(wm_session.is_some());
    let output_topology = output_topology_from_engine_outputs(&initial_outputs)?;

    // BOUND IN THE LAYOUT, NAMED BY THE CLASSIC PATH. The frontend binds where
    // the group directory is; `config.socket_path` stays what every client and
    // tool names, and reaches this through the link made above.
    let server_path = bound_socket_path.clone();
    if let Some(wm) = wm_session.as_mut() {
        wm.start_inspection(&mut config, session_generation, scripting.operator.as_ref());
    }
    let xtest_namespace = *x_namespaces.get(&xtest_listener)
        .ok_or("XTEST group lost its namespace")?;
    let session_user_id = rustix::process::geteuid().as_raw();
    let launch_origins = wm_session
        .as_ref()
        .and_then(|wm| wm.public.as_ref())
        .map(|p| p.launch_origins.clone())
        .unwrap_or_default();
    let admission_policy = Arc::new(LiveXAdmissionPolicy {
        launch_origins: launch_origins.clone(),
        registry: namespace_registry.clone(),
        namespaces: x_namespaces.clone(),
        session_user_id,
    });
    // The frontend sleeps until a service command or routed input rings this.
    // Every Session sender into it must therefore be a notifying one.
    let frontend_service_wake = sophia_wake::WakeSlot::default();
    let (mut frontend_config, client_render_devices) = include!("run/frontend_config.rs");
    let portal_fence = sophia_portal::execution_fence::PortalExecutionFence::default();
    let group_namespace = |group: socket_directories::ClientGroup| {
        let listener = match group {
            socket_directories::ClientGroup::Shared => sophia_protocol::AuthorityListenerId::PRIMARY,
            socket_directories::ClientGroup::Confined(id) => sophia_protocol::AuthorityListenerId(id),
        };
        x_namespaces.get(&listener).copied().ok_or("X portal rule names an unavailable namespace")
    };
    let rules = config.x_groups.portal_rules.iter().map(|&(kind, source, target)| {
        Ok((kind, group_namespace(source)?, group_namespace(target)?))
    }).collect::<Result<Vec<_>, &str>>()?;
    let provider = config.x_groups.prompt.as_ref().map(|p|
        Arc::new(crate::namespace_launch::issuer::PortalProvider::policy(p.recipe.clone())));
    let prompt = match config.x_groups.prompt.as_ref().zip(provider.as_ref()) {
        Some((p, role)) => Some((group_namespace(p.source)?, group_namespace(p.target)?, role.prompts().ok_or("missing prompt desk")?.clone())),
        None => None,
    };
    let drag_targets = rules.iter()
        .any(|(kind, _, _)| *kind == sophia_protocol::PortalTransferKind::DragAndDrop)
        .then(|| Arc::new(x_frontend::portal::LiveDragTargets::default()));
    if let Some(targets) = &drag_targets {
        frontend_config = frontend_config.with_drag_targets(targets.clone());
    }
    frontend_config = frontend_config.with_clipboard_streaming_trial(config.x_groups.clipboard_v2);
    frontend_config = frontend_config.with_clipboard_portal(sophia_x_authority::XClipboardPortal {
        broker_generation: session_generation,
        policy: Arc::new(x_frontend::portal::LiveSelectionPolicy {
            registry: namespace_registry.clone(),
            rules,
            prompt,
            #[cfg(all(feature = "portal-transport", target_os = "linux", target_pointer_width = "64", target_has_atomic = "64"))]
            rings: authenticated_launches.portal_rings(),
        }),
        fence: portal_fence.clone(),
    });
    for (listener, path, context) in group_listeners {
        frontend_config = frontend_config.with_listener(listener, path, context)?;
    }
    let (authority_sender, authority_receiver) = sync_channel(SESSION_AUTHORITY_CAPACITY);
    let (control_ack_sender, control_ack_receiver) = sync_channel(SESSION_CONTROL_CAPACITY);
    // Completion notifications must never kill an X11 writer merely because
    // another client filled a shared acknowledgement queue while the owner was
    // committing a WM transaction. Routed input itself remains bounded.
    let (input_delivery_sender, input_delivery_receiver) = channel();
    let (route_lease_update_sender, route_lease_update_receiver) =
        sync_channel(SESSION_CONTROL_CAPACITY);
    // A grab request rings the owner after it is queued.
    let (explicit_pointer_grab_client, explicit_pointer_grab_owner) =
        x_frontend::pointer_grab::FrontendPointerGrabs::bridge(
            NonZeroUsize::new(SESSION_CONTROL_CAPACITY)
                .expect("session explicit pointer-grab capacity is nonzero"),
            owner_wake.notifier(),
        );
    let native_window_acks = control_ack_sender.clone();
    let native_window_deliveries = input_delivery_sender.clone();
    #[cfg(feature = "operator-trial")]
    let trial_acks = control_ack_sender.clone();
    let mut broker = XServerFrontendRouteBroker::with_route_capacities_xkb_and_lease_updates(
        XServerFrontendRouteCapacities::new(
            NonZeroUsize::new(SESSION_KEY_CAPACITY)
                .expect("session input route capacity is nonzero"),
            NonZeroUsize::new(SESSION_CONTROL_CAPACITY)
                .expect("session control route capacity is nonzero"),
            NonZeroUsize::new(SESSION_PRESENT_PROTOCOL_CAPACITY)
                .expect("session protocol route capacity is nonzero"),
            NonZeroUsize::new(sophia_x_authority::X_PRESENT_PER_CLIENT_CAPACITY)
                .expect("session presentation route capacity is nonzero"),
        ),
        control_ack_sender,
        input_delivery_sender,
        route_lease_update_sender,
        config.xkb_config.clone(),
    )?
    .with_explicit_pointer_grab_client(explicit_pointer_grab_client)
    // Session binds timed requests even before native startup or while frame
    // service is quarantined. Publication wakes the owner only after its
    // authority ticket is committed; binding then wakes the frontend.
    .with_present_clock_admission(owner_wake.notifier());
    // Control receipts, metadata candidates and lease updates ring the owner.
    broker.set_owner_wake(owner_wake.notifier());
    #[cfg(feature = "remote-login")]
    if let Some(owner) = &mut scripting.remote {
        owner.attach(broker.offscreen_windows());
    }
    #[cfg(feature = "operator-trial")]
    if let Some(host) = scripting.operator_host.as_mut() {
        host.attach_x(&broker);
    }
    let metadata_candidate_receiver = broker
        .take_metadata_candidate_receiver()
        .ok_or("X frontend omitted its reduced metadata route")?;
    crate::session_println!(
        "sophia_live_x11_route_capacity schema=1 input={} control={} protocol={} presentations={}",
        SESSION_KEY_CAPACITY,
        SESSION_CONTROL_CAPACITY,
        SESSION_PRESENT_PROTOCOL_CAPACITY,
        sophia_x_authority::X_PRESENT_PER_CLIENT_CAPACITY,
    );
    let mut input_sender = crate::input_delivery::FrontendInput::new(broker.routed_input_sender());
    let xtest_evidence = Arc::new(x_frontend::xtest::LiveXTestEvidence::default());
    let xtest_scene = Arc::new(x_frontend::xtest::LiveXTestPointerScene::default());
    let mut standalone_injection = None;
    if config.admit_xtest {
        // Attached here rather than where the config was built, because the
        // sender an injector needs exists only once the broker does.
        frontend_config = x_frontend::xtest::LiveXTestInjectionPolicy {
            switch: x_frontend::xtest::startup_switch(
                SeatId::from_raw(SESSION_SEAT_RAW), xtest_namespace,
                scripting.operator_host.as_mut().and_then(|host| host.window_driver()),
                &mut standalone_injection,
            ).ok_or("invalid XTEST seat or namespace")?,
            namespace: xtest_namespace,
            seat: SeatId::from_raw(SESSION_SEAT_RAW),
            device: DeviceId::from_raw(SESSION_XTEST_DEVICE_RAW),
            sender: input_sender.frontend_sender(),
            evidence: Arc::clone(&xtest_evidence),
            scene: Arc::clone(&xtest_scene),
        }
        .install(frontend_config);
    }
    // The raw sender would return the frontend to its polling service.
    let route_lease_release_sender = broker.notifying_route_lease_release_sender();
    let control_sender = crate::session_control::FrontendControl::new(broker.control_router());
    #[cfg(feature = "operator-trial")]
    let control_sender = {
        let mut control = control_sender;
        if let Some(host) = scripting.operator_host.as_mut() {
            host.attach_native(&mut control, authority_sender.clone(), trial_acks, portal_fence.clone());
        }
        control
    };
    let raster_sender = x_frontend::raster::FrontendRaster::new(broker.raster_router());
    let protocol_router =
        x_frontend::presentation::FrontendPresentation::new(broker.protocol_router());
    let present_clock_router =
        x_frontend::present_clock::FrontendPresentClock::new(broker.present_clock_router());
    let (service_command_sender, service_command_receiver) = sync_channel(1);
    let service_command_sender =
        sophia_wake::SignalSender::new(service_command_sender, frontend_service_wake);
    let mut server = Some(std::thread::spawn(move || {
        run_x_server_frontend_routed_until_stopped(
            frontend_config,
            authority_sender,
            broker,
            service_command_receiver,
        )
    }));
    wait_for_x_server_socket(&config.socket_path, &mut server)?;
    verify_confined_group_sockets(&group_layout, &group_sockets, &mut server)?;
    let services = match config.service_providers.as_slice() {
        // Session supplies some itself, so a bar may need no provider.
        [] if !config.grants_session_service() => None,
        _ if config.factotum.is_none() => {
            return Err("service providers require Factotum launch authentication".into());
        }
        selections => Some(service_provider::ServiceProviders::prepare(
            selections,
            &config.wm_socket_path,
            &config.service_launcher,
            private_namespace,
            || authenticated_launches.endpoint(),
        )?),
    };
    let mut application_launches = LiveApplicationLaunches::prepare(
        &config, namespace_registry.clone(), &x_namespaces, xauthority.path(),
        session_generation, wm_session.as_ref(),
        services.as_ref().map(service_provider::ServiceProviders::host))?;
    x_frontend::presentation::leave_out_evidence(application_launches.kept_groups());
    if let Some((p, role)) = config.x_groups.prompt.as_ref().zip(provider) {
        application_launches.set_portal_provider(p.issuer.clone(), role)?;
    }
    if let Some(rule) = &config.x_groups.notifications {
        application_launches.prepare_notifications(rule, portal_fence.clone(), session_generation)?;
    }
    application_launches.prepare_captures(namespace_registry.clone(), portal_fence.clone())?;
    let mut control_sender = control_sender;
    application_launches.route_windows(
        &mut control_sender, &mut input_sender, native_window_acks, native_window_deliveries,
        owner_wake.notifier(),
    );
    let mut developer_launches = LiveDeveloperLaunches::start(&config, owner_wake.notifier())?;
    let mut metadata_broker = config
        .wm_process
        .is_some()
        .then(|| LiveMetadataBroker::start_selected(&config, start_broker))
        .transpose()?;
    let mut component_catalog = component_catalog::ComponentCatalog::default();
    let mut session_launches = SessionLaunchQueue::default();
    let (mut shell_components, mut component_directory) =
        component_lifecycle::prepare(&config, client_render_devices.as_ref())?;
    if let Some(components) = shell_components.as_mut() {
        if config.factotum.is_none() {
            return Err("shell components require Factotum launch authentication".into());
        }
        components.authenticate(&authenticated_launches, &mut *namespace_registry.lock()
            .map_err(|_| "Sophia namespace registry lock was poisoned")?)?;
        // The profile refuses a grant that has no provider.
        if let (Some(services), Some(directory)) = (services.as_ref(), component_directory.as_deref()) {
            components.grant_services(services.host(), directory, &authenticated_launches)?;
        }
    }
    let mut metadata_shell = config
        .shell_process
        .as_deref()
        .map(|process| {
            let gpu_device = match config.shell_gpu_mode {
                sophia_config::ShellGpuMode::Denied => None,
                sophia_config::ShellGpuMode::Direct => Some(
                    client_render_devices
                        .as_ref()
                        .ok_or("direct shell GPU access requires native client rendering")?
                        .shell_gpu_device()?.clone(),
                ),
            };
            if config.factotum.is_none() {
                return Err("descriptor shell requires Factotum launch authentication".into());
            }
            let mut shell = LiveMetadataShell::prepare(
                process,
                config.shell_panel_thickness,
                config.shell_content_enabled,
                config.shell_content_input_enabled,
                config.shell_gpu_mode,
                gpu_device,
                config.shell_config.as_deref(),
            )?;
            let namespace = namespace_registry.lock()
                .map_err(|_| "Sophia namespace registry lock was poisoned")?
                .create_namespace(NamespaceProfile::Confined, NamespaceCapabilities::NONE).id;
            shell.authenticate(namespace, &authenticated_launches)?;
            if native_scanout.is_none() {
                shell.set_presentation_available(true, "headless_startup")?;
            }
            Ok::<_, Box<dyn std::error::Error>>(shell)
        })
        .transpose()?;

    let input_proof_result = (config.input_proof_requested() && config.client.is_none())
        .then(|| LiveInputProofResult::create(display_number))
        .transpose()?;
    let (mut process, client_stdout_capture, initial_authority_batch) = include!("run/applications.rs");

    let mut randr_witness = config
        .inject_output_size
        .map(|_| open_randr_update_witness(&config.socket_path, xauthority_cookie))
        .transpose()?;
    let mut output_notifications = 0usize;
    if let Some(size) = config.inject_output_size {
        let mut snapshot = output_topology.clone();
        snapshot.generation = snapshot.generation.saturating_add(1);
        let primary_id = snapshot.primary;
        let primary = snapshot
            .outputs
            .iter_mut()
            .find(|entry| entry.output == primary_id)
            .ok_or("live output injection lost the primary output")?;
        primary.logical.width = size.width;
        primary.logical.height = size.height;
        primary.pixel_size = size;
        snapshot
            .validate()
            .map_err(|error| format!("invalid --inject-output-size topology: {error:?}"))?;
        let (ack_sender, ack_receiver) = sync_channel(1);
        FrontendService::new(&service_command_sender).update_output_topology(snapshot, ack_sender)?;
        let outcome = ack_receiver.recv_timeout(Duration::from_secs(1))?;
        let notifications = match outcome {
            sophia_protocol::AuthorityOutputUpdateOutcome::Applied {
                notifications, ..
            } => notifications,
            outcome => {
                return Err(format!("live output injection was rejected: {outcome:?}").into());
            }
        };
        output_notifications = notifications;
        let witness = randr_witness
            .as_mut()
            .ok_or("live output injection lost its RandR witness")?;
        confirm_randr_update_witness(witness, size)?;
        crate::session_println!(
            "sophia_live_output_update schema=3 status=applied width={} height={} notifications={} witness=true",
            size.width,
            size.height,
            notifications
        );
    }

    crate::session_println!(
        "sophia_live_session_mode schema=1 mode={} configured_apps={} startup_apps={}",
        if config.normal_session {
            "normal"
        } else {
            "proof"
        },
        config.applications.applications.len(),
        config.applications.startup.len(),
    );

    crate::session_println!(
        "sophia_live_session schema=7 status=running display={} terminal=xterm runtime=persistent authority_capacity={} input_capacity={} control_capacity={} native_presentation={} physical_input={} pointer_proof={} secondary_terminal={} wm_policy={} namespace_profile={} namespace_request_capabilities={} namespace_publish_capabilities={}",
        config.display,
        SESSION_AUTHORITY_CAPACITY,
        SESSION_KEY_CAPACITY,
        SESSION_CONTROL_CAPACITY,
        if native_scanout.is_some() {
            "enabled"
        } else {
            "disabled"
        },
        if physical_input.is_some() {
            "enabled"
        } else {
            "disabled"
        },
        if config.expect_physical_pointer {
            "enabled"
        } else {
            "disabled"
        },
        if config.secondary_terminal {
            "enabled"
        } else {
            "disabled"
        },
        if wm_session.is_some() {
            "external"
        } else {
            "disabled"
        },
        match config.namespace_profile {
            NamespaceProfile::ClassicShared => "classic_shared",
            NamespaceProfile::Confined => "confined",
        },
        config.namespace_capabilities.request_bits(),
        config.namespace_capabilities.publish_bits(),
    );
    // Says whether the post-input pixel and text proofs were asked for at all.
    // Without it their results are two facts in one field: the completion line
    // reports `input_pixel_change=false input_text_match=false` both when a
    // configured proof failed and when no proof was ever configured, and a
    // reader of a session that drives neither -- the mixed-output gate, say --
    // cannot tell those apart. `pointer_proof` already draws this line for the
    // pointer side.
    crate::session_println!(
        "sophia_live_session_input_proof schema=1 status={}",
        if config.expect_physical_text.is_some() {
            "enabled"
        } else {
            "disabled"
        },
    );
    // Said at startup, so a reader of this session's evidence knows whether
    // any of its input could have come from a client rather than a hand.
    crate::session_println!(
        "sophia_live_session_xtest schema=1 status={} group={}",
        if config.admit_xtest {
            "admitted"
        } else {
            "absent"
        },
        xtest_namespace.raw(),
    );
    if !config.startup_proof_requested() {
        crate::session_println!(
            "sophia_live_session schema=1 status=desktop_ready startup_apps={}",
            config.applications.startup.len()
        );
        crate::session_println!("sophia_live_session_startup_proof schema=1 status=not_requested");
    }
    if let Some(native_scanout) = native_scanout.as_ref() {
        crate::session_println!(
            "sophia_live_outputs schema=2 status=ready discovered={} presentation={} native_owned={} multi_output_scanout=enabled layout=extended_horizontal",
            native_scanout.discovered_outputs,
            native_scanout.presentation_outputs,
            native_scanout.heads.len(),
        );
    }

    // These owners outlive both successful and failing owner-loop returns.
    let mut native_retirement = NativeRetirement::default();
    if let Some(native) = native_scanout.as_ref() {
        native_retirement.admit(native)?;
    }
    let mut suspended_renderer_images = None;
    let mut render_owners = LoopRenderOwners {
        seat_active: true,
        ..Default::default()
    };
    let primary_diagnostic = process.diagnostic;
    let (primary_child, secondary_children) = process.children_mut();
    *stage = crate::diagnostics::SessionRunStage::OwnerLoop;
    let result = run_session_loop(
        &mut config,
        SessionLoopChannels {
            portal_fence: &portal_fence,
            drag_targets: drag_targets.as_deref(),
            authority: &authority_receiver,
            input: &input_sender,
            control: &control_sender,
            raster: &raster_sender,
            control_acknowledgements: &control_ack_receiver,
            input_deliveries: &input_delivery_receiver,
            route_lease_updates: &route_lease_update_receiver,
            route_lease_releases: &route_lease_release_sender,
            explicit_pointer_grabs: &explicit_pointer_grab_owner,
            frontend_service: FrontendService::new(&service_command_sender),
            metadata_candidates: &metadata_candidate_receiver,
            owner_wake: &owner_wake,
        },
        SessionLoopResources {
            application_launches: &mut application_launches,
            developer_launches: &mut developer_launches,
            launch_origins: &launch_origins,
            child: primary_child,
            primary_diagnostic,
            secondary_children,
            physical_input: &mut physical_input,
            native_scanout: &mut native_scanout,
            native_retirement: &mut native_retirement,
            render_owners: &mut render_owners,
            suspended_renderer_images: &mut suspended_renderer_images,
            seat_controller: &mut seat_controller,
            wm_session: &mut wm_session,
            scripting: &mut scripting,
            metadata_broker: &mut metadata_broker,
            metadata_shell: &mut metadata_shell,
            shell_components: &mut shell_components,
            component_catalog: &mut component_catalog,
            session_launches: &mut session_launches,
            initial_head_mapping,
        },
        SessionLoopStartup {
            session_unlock_authenticator,
            authenticated_launches: &mut authenticated_launches,
            lock_namespace,
            services,
            output_namespace,
            initial_output_realization: startup_realization,
            initial_output_recovery,
            output_topology_monitor,
            client_render_devices,
            xauthority: xauthority.path(),
            protocol_router,
            present_clock_router,
            input_proof_result: input_proof_result.as_ref(),
            client_stdout_capture: client_stdout_capture.as_ref(),
            require_startup_focus: false,
            initial_authority_batch,
            output_notifications,
            xtest_evidence: Arc::clone(&xtest_evidence),
            xtest_scene: Arc::clone(&xtest_scene),
        },
    );
    scripting.interrupt_operator(crate::diagnostics::assistant::Stage::SessionStopping);
    if result.is_ok() {
        *stage = crate::diagnostics::SessionRunStage::Finished;
    }
    let session_error = result.err();
    let mut outer_cleanup_failures = Vec::new();
    if let Some(wm) = wm_session.as_mut() {
        wm.service_inspection(true);
    }
    drop(randr_witness);
    crate::session_println!("sophia_live_session_lifecycle schema=1 status=stopping_frontend");
    // Stop frontend routing before terminating its clients. Pointer motion can
    // leave a bounded burst in the Engine ingress queue; killing xterm first
    // turns that normal shutdown backlog into a client-queue disconnect.
    let intake_status =
        match FrontendService::new(&service_command_sender).send(AuthorityServiceCommand::StopAccepting) {
            Ok(()) => "requested",
            Err(_) => "already_stopped",
        };
    crate::session_println!(
        "sophia_live_session_lifecycle schema=1 status=frontend_intake_stop command={intake_status}"
    );
    drop(input_sender);
    drop(control_sender);
    crate::session_println!("sophia_live_session_lifecycle schema=1 status=stopping_clients");
    if let Err(error) = process.terminate() {
        outer_cleanup_failures.push(format!("session client cleanup failed: {error}"));
    }
    let cancellation_status =
        match FrontendService::new(&service_command_sender).send(AuthorityServiceCommand::StopAndDisconnect) {
            Ok(()) => "requested",
            Err(_) => "already_stopped",
        };
    crate::session_println!(
        "sophia_live_session_lifecycle schema=1 status=frontend_cancellation command={cancellation_status}"
    );
    crate::session_println!("sophia_live_session_lifecycle schema=1 status=joining_frontend");
    match server
        .take()
        .expect("X Server Frontend handle is retained after startup")
        .join()
    {
        Ok(Ok(())) => {}
        Ok(Err(error)) => {
            outer_cleanup_failures.push(format!("persistent X authority server failed: {error}"))
        }
        Err(_) => {
            outer_cleanup_failures.push("persistent X authority server thread panicked".to_owned())
        }
    }
    crate::session_println!("sophia_live_session_lifecycle schema=1 status=frontend_joined");
    match namespace_registry.lock() {
        Ok(mut registry) => {
            if let Some(namespace) = output_namespace
                && let Err(error) = registry.revoke_namespace(namespace) {
                outer_cleanup_failures.push(format!("output namespace revocation failed: {error}"));
            }
            if let Some(namespace) = lock_namespace
                && let Err(error) = registry.revoke_namespace(namespace) {
                outer_cleanup_failures.push(format!("lock namespace revocation failed: {error}"));
            }
            if let Err(error) = registry.revoke_namespace(x_namespace.id) {
                outer_cleanup_failures.push(format!("namespace revocation failed: {error}"));
            }
        }
        Err(_) => {
            outer_cleanup_failures.push("Sophia namespace registry lock was poisoned".to_owned())
        }
    }
    if let Err(error) = xauthority.remove() {
        outer_cleanup_failures.push(format!("X authority cleanup failed: {error}"));
    }
    // All rendering owners survived the loop, including singleton custody in
    // the visual runtime. Earlier errors do not waive their disposition.
    if let Some(shell) = metadata_shell.as_mut()
        && let Err(error) = shell.finish_authentication_shutdown(&mut authenticated_launches, owner_wake.notifier())
    {
        outer_cleanup_failures.push(format!("shell admission shutdown failed: {error}"));
    }
    component_catalog.stop(&mut session_launches, &mut outer_cleanup_failures);
    component_lifecycle::stop(
        shell_components.as_mut(),
        render_owners.runtime.as_mut(),
        #[cfg(feature = "experimental-shell-capture")]
        native_scanout.as_mut(),
        &mut outer_cleanup_failures,
        &mut authenticated_launches,
        &owner_wake,
    );
    let native_finish = native_owner_retirement::finish_render_owners(
        &mut render_owners.runtime,
        &mut render_owners.scene,
        &mut native_scanout,
        &mut native_retirement,
        render_owners.seat_active,
        config.native_scanout,
    );
    let native_error = native_finish.err();
    if let Some(error) = native_error.as_ref() {
        outer_cleanup_failures.push(format!("native retirement unresolved: {error}"));
    } else {
        // A failed retirement keeps its handoff in the terminal error carrier.
        // Only established native disposition permits releasing it and then
        // collecting the shell's actual remaining resource consumers.
        drop(suspended_renderer_images.take());
        if let Some(shell) = metadata_shell.as_mut()
            && let Err(error) = shell.finish_content_shutdown(&native_retirement)
        {
            outer_cleanup_failures.push(format!("shell content final cleanup failed: {error}"));
        }
    }
    component_lifecycle::finish(
        &mut shell_components,
        &mut component_directory,
        native_error.is_none(),
        session_error.is_none(),
        &mut outer_cleanup_failures,
    );
    #[cfg(feature = "remote-login")]
    if session_error.is_none() && outer_cleanup_failures.is_empty()
        && let Some(owner) = scripting.remote.take()
        && let Err(error) = owner.finish()
    {
        outer_cleanup_failures.push(format!("remote checkpoint failed: {error}"));
    }
    if session_error.is_none() && outer_cleanup_failures.is_empty()
        && let Some(seat) = scripting.operator.take()
        && let Err(error) = seat.finish_session()
    {
        outer_cleanup_failures.push(format!("operator checkpoint failed: {error}"));
    }
    application_launches.finish_retirement(&mut outer_cleanup_failures);
    if outer_cleanup_failures.is_empty() {
        crate::session_println!(
            "sophia_live_session_cleanup schema=1 status=clean app_groups=0 frontend_workers=0 namespace=revoked xauthority=removed"
        );
    }
    if session_error.is_some() || !outer_cleanup_failures.is_empty() {
        let message = format!(
            "{}{}{}",
            session_error
                .as_ref()
                .map_or(String::new(), ToString::to_string),
            if session_error.is_some() && !outer_cleanup_failures.is_empty() {
                "; "
            } else {
                ""
            },
            outer_cleanup_failures.join("; ")
        );
        return Err(Box::new(native_owner_retirement::RetirementFailure::new(
            message,
            native_retirement,
            (
                // Tuple drop order keeps protocol accounting after its real
                // backend/CPU/handoff consumers, including on error disposal.
                native_scanout,
                suspended_renderer_images,
                render_owners,
                session_error,
                native_error,
                metadata_shell,
                shell_components,
                component_catalog,
                session_launches,
                component_directory,
            ),
        )));
    }
    Ok(())
}

include!("run/x_groups.rs");
