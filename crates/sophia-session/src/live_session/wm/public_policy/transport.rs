// One endpoint-selection owner is shared by initial, automatic and controlled
// starts. Neither negotiation nor attach can change the selected transport.
#[cfg(all(target_os = "linux", feature = "experimental-linux-wm"))]
struct PrivatePolicy {
    key: sophia_config::DesktopProfileActivationKey,
    fragment: std::sync::Arc<[u8]>,
    checkpoints: policy_transport_worker::ninep::checkpoint::LiveStore,
}

#[cfg(all(target_os = "linux", feature = "experimental-linux-wm"))]
impl PrivatePolicy {
    fn prepare(config: &PersistentXtermSessionConfig) -> Result<Option<Self>, Box<dyn std::error::Error>> {
        if config.wm_launch == WmLaunch::Bubblewrap {
            return Ok(None);
        }
        Ok(Some(Self {
            key: sophia_config::DesktopProfileActivationKey::from(&config.desktop_profile),
            fragment: sophia_config::desktop_profile_fragment(
                &config.desktop_profile,
                sophia_config::DesktopAuthority::Policy,
            )?.into(),
            checkpoints: Default::default(),
        }))
    }
}

enum PublicPolicyTransport {
    #[cfg(all(target_os = "linux", feature = "experimental-linux-wm"))]
    Inherited {
        path: std::path::PathBuf,
        stream: Option<std::os::unix::net::UnixStream>,
        fragment: std::sync::Arc<[u8]>,
        checkpoints: policy_transport_worker::ninep::checkpoint::LiveStore,
    },
    Files(sophia_runtime::RoleEndpoint),
}
impl LiveWmSession {
    fn policy_wire_name(&self) -> &'static str {
        self.public
            .as_ref()
            .map_or(WmTransportSelection::NineP2000L, |public| {
                public.wm_transport
            })
            .wire_name()
    }

    /// Gives the owner's wake to policy and output-role workers that lack it.
    ///
    /// Workers are replaced on start, restart, reload and control restart,
    /// some of them on a helper thread. The owner calls this before every
    /// idle wait instead, so no replacement path can be missed; attaching
    /// rings once, so events published before it are still seen.
    fn attach_owner_wake(&self, notifier: &sophia_wake::Notifier) {
        let Some(public) = self.public.as_ref() else {
            return;
        };
        if let Some(worker) = public.worker.as_ref()
            && !worker.owner_wake_attached()
        {
            worker.set_owner_wake(notifier.clone());
        }
        if let Some(service) = public.output_service.as_ref() {
            service.attach_owner_wake(notifier);
        }
    }
}
impl PublicPolicyTransport {
    fn socket_path(&self) -> &std::path::Path {
        match self {
            Self::Files(endpoint) => endpoint.socket_path(),
            #[cfg(all(target_os = "linux", feature = "experimental-linux-wm"))]
            Self::Inherited { path, .. } => path,
        }
    }
    #[cfg(all(target_os = "linux", feature = "experimental-linux-wm"))]
    fn prepare_stream(
        &mut self,
        startup: &mut crate::launch_authentication::startup::Startup,
    ) -> Result<(), Box<dyn std::error::Error>> {
        if let Self::Inherited { stream, .. } = self {
            let (owner, child) = sophia_runtime::WmStreamHandoff::pair()?;
            startup.wm_stream = Some(child);
            *stream = Some(owner);
        }
        Ok(())
    }

    fn authorize(
        &mut self,
        supervisor: &ProcessSupervisor,
    ) -> Result<(), Box<dyn std::error::Error>> {
        match self {
            #[cfg(all(target_os = "linux", feature = "experimental-linux-wm"))]
            Self::Inherited { stream, .. } => {
                if stream.is_none() || supervisor.protection_evidence().is_none() {
                    return Err("private WM requires its own protected stream".into());
                }
            }
            Self::Files(endpoint) => endpoint.authorize_protected_peer(
                supervisor
                    .protection_evidence()
                    .ok_or("WM file endpoint requires protected launch evidence")?,
            )?,
        }
        Ok(())
    }
}

fn bind_public_policy_transport(
    directory: &PolicySessionDirectory,
    profile_key: Option<sophia_config::DesktopProfileActivationKey>,
    selection: WmTransportSelection,
) -> Result<PublicPolicyTransport, Box<dyn std::error::Error>> {
    #[cfg(all(target_os = "linux", feature = "experimental-linux-wm"))]
    if let Some(private) = &directory.private {
        if profile_key != Some(private.key) {
            return Err("private WM profile changed".into());
        }
        return Ok(PublicPolicyTransport::Inherited {
            path: directory.endpoint_path(),
            stream: None,
            fragment: private.fragment.clone(),
            checkpoints: private.checkpoints.clone(),
        });
    }
    bind_public_policy_endpoint(directory.endpoint_path(), profile_key, selection)
}

fn bind_public_policy_endpoint(
    endpoint: impl AsRef<std::path::Path>,
    _profile_key: Option<sophia_config::DesktopProfileActivationKey>,
    selection: WmTransportSelection,
) -> Result<PublicPolicyTransport, Box<dyn std::error::Error>> {
    let uid = rustix::process::geteuid().as_raw();
    match selection {
        WmTransportSelection::NineP2000L => Ok(PublicPolicyTransport::Files(
            sophia_runtime::RoleEndpoint::bind_for_supervised_uid(endpoint, uid)?,
        )),
    }
}

fn start_public_policy_worker(
    transport: PublicPolicyTransport,
    connection_epoch: u64,
    profile_key: Option<sophia_config::DesktopProfileActivationKey>,
    native_scanout: bool,
    supervisor: &ProcessSupervisor,
    qids: policy_transport_worker::PolicyFilesystemQids,
) -> Result<PolicyTransportWorker, Box<dyn std::error::Error>> {
    start_public_policy_worker_authenticated(transport, connection_epoch, profile_key, native_scanout, supervisor, qids, None)
}

fn start_public_policy_worker_authenticated(
    transport: PublicPolicyTransport,
    connection_epoch: u64,
    profile_key: Option<sophia_config::DesktopProfileActivationKey>,
    native_scanout: bool,
    supervisor: &ProcessSupervisor,
    qids: policy_transport_worker::PolicyFilesystemQids,
    authentication: Option<Box<dyn sophia_runtime::authenticated_files::FileAuthenticationFactory>>,
) -> Result<PolicyTransportWorker, Box<dyn std::error::Error>> {
    let ceiling = if native_scanout {
        u64::MAX
    } else {
        !(sophia_protocol::SOPHIA_WM_CAPABILITY_SURFACE_INSTANCES
            | sophia_protocol::SOPHIA_WM_CAPABILITY_PRESENTATION_ACTIONS)
    };
    let limits = sophia_protocol::wm_files::WmFileLimits {
        capability_ceiling: sophia_runtime::select_policy_capabilities(
            u64::MAX,
            ceiling,
            profile_key.is_some(),
        ),
        profile_required: profile_key.is_some(),
    };
    let identity = profile_key
        .map(|key| policy_profile_identity(connection_epoch, key))
        .transpose()?;
    match transport {
        PublicPolicyTransport::Files(endpoint) => Ok(PolicyTransportWorker::new_files(
            endpoint, supervisor, connection_epoch, limits, qids, identity, authentication,
        )?),
        #[cfg(all(target_os = "linux", feature = "experimental-linux-wm"))]
        PublicPolicyTransport::Inherited { stream, fragment, checkpoints, .. } => {
            let checkpoint = checkpoints.begin(connection_epoch)
                .map_err(|error| format!("WM checkpoint epoch: {error:?}"))?;
            Ok(PolicyTransportWorker::new_private_files(
                stream.ok_or("missing inherited WM stream")?,
                limits,
                qids,
                identity.ok_or("missing private WM profile")?,
                authentication.ok_or("missing private WM authentication")?,
                Some(fragment),
                Some(checkpoint),
            )?)
        }
    }
}
