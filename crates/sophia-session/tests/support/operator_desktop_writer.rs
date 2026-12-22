//! Remove Writer while Reader is enrolled. Check Writer first after restart.
use super::*;

pub(super) const PRINCIPAL: Principal = Principal::ConfinedAgent(NonZeroU64::new(43).unwrap());

pub(super) struct Writer {
    pub(super) agent: (WorkerAuthority, [u8; 32]),
    pub(super) replacement: Option<[u8; 32]>,
    pub(super) next: Option<Event>,
    pub(super) queued: u8,
}

pub(super) struct Staged {
    pub(super) agent: (WorkerAuthority, [u8; 32]),
    pub(super) event: Event,
}

impl Staged {
    pub(super) fn launch(
        launches: &mut LaunchCoordinator,
        registry: &Arc<Mutex<NamespaceRegistry>>,
        bubblewrap: &std::path::Path,
        principal: u64,
        spec: ProcessLaunchSpec,
    ) -> TrialResult<Self> {
        let namespace = registry
            .lock()
            .map_err(|_| "poisoned registry")?
            .create_namespace(NamespaceProfile::Confined, NamespaceCapabilities::NONE)
            .id;
        let policy = LaunchPolicy {
            principal,
            namespace: namespace.raw(),
            audience: principal,
            role: ProtectionDomainRole::NamespaceClient,
        };
        let domain = ProtectionDomainSpec::bubblewrap([ProtectionDomainRole::NamespaceClient])?
            .bubblewrap_path(bubblewrap);
        let (registration, supervisor, worker, mut wire, _) =
            launch(launches, policy, domain, spec, false)?;
        let key = read(&mut wire)?;
        Ok(Self {
            agent: (worker, key),
            event: Event::Launched(Box::new(supervisor), wire, registration.launch_generation()),
        })
    }
}

impl Writer {
    pub(super) fn launch(
        launches: &mut LaunchCoordinator,
        registry: &Arc<Mutex<NamespaceRegistry>>,
        bubblewrap: &std::path::Path,
        resumed: bool,
        reader: Event,
        events: &SyncSender<Event>,
    ) -> TrialResult<Self> {
        let spec = ProcessLaunchSpec::new("/build/operator-agent")
            .env("TRIAL_AGENT", "writer")
            .env("ACTIONS", std::env::var("SOPHIA_TRIAL_ACTIONS")?)
            .env("TRIAL_EXPIRES", std::env::var("TRIAL_EXPIRES")?)
            .env("RESUMED", resumed.to_string());
        let Staged {
            agent,
            event: mut writer,
        } = Staged::launch(launches, registry, bubblewrap, 43, spec)?;
        require(
            sophia_factotum::operator::fingerprint(agent.1)
                == "SHA256:mwxnPXQQeKEs0JMCoXhSaUtXTbBYj3qBiEWkN69zHh0",
            "unexpected writer key",
        )?;
        let Event::Launched(_, wire, _) = &mut writer else {
            unreachable!()
        };
        let replacement = resumed.then(|| read(wire)).transpose()?;
        let (first, next) = if resumed {
            (writer, reader)
        } else {
            (reader, writer)
        };
        events.try_send(first)?;
        Ok(Self {
            agent,
            replacement,
            next: Some(next),
            queued: 0,
        })
    }

    pub(super) fn check_retired(
        &self,
        seat: &mut AuthenticatedSeat,
        lock: &SessionLockState,
        catalog: &ControlCatalog,
        mut policy: Policy,
    ) -> TrialResult {
        require(
            !seat.needs_notice() && !seat.admission_pending() && !lock.holds_input(),
            "unexpected restored grant or lock",
        )?;
        let fresh = self.replacement.ok_or("missing replacement")?;
        require(
            fresh != policy.key && fresh != [0; 32],
            "invalid replacement",
        )?;
        let old = Request::Enroll(policy.clone());
        let mut renamed = policy.clone();
        renamed.principal = Principal::ConfinedAgent(NonZeroU64::new(45).unwrap());
        policy.key = fresh;
        for attempt in [
            request(PRINCIPAL),
            old,
            Request::Enroll(policy),
            Request::Enroll(renamed),
        ] {
            let peer = seat.protected_peer(self.agent.0.clone())?;
            require(
                seat.begin(attempt, peer, lock, catalog)
                    .is_err_and(|e| e.kind() == std::io::ErrorKind::PermissionDenied)
                    && !seat.admission_pending()
                    && !seat.needs_notice(),
                "missing writer denial",
            )?;
        }
        Ok(())
    }
}

impl Trial {
    pub(super) fn switch_agent(&mut self, next: Event) -> TrialResult {
        self.indicator.take();
        self.phase = Phase::Waiting;
        self.events.try_send(Event::Stopped)?;
        self.events.try_send(next)?;
        Ok(())
    }
}
