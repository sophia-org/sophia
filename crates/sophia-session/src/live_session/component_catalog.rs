//! Catalog worker custody outside the owner loop and independent peer epochs.
use super::*;
use sophia_protocol::{ContentGrant, OutputId};
mod actions;
mod execution;
mod opening;
use crate::application_catalog::{
    ApplicationCatalog, ApplicationCatalogEnvironment, ApplicationLaunchCommand,
    CatalogProcessEnvironment, NativeCatalogPublication, NativeCatalogService,
    NativeCatalogServiceEvent, PublishedApplicationCatalog, RegisteredCatalogApplication,
};

/// How long the initial scan may take before the log says that it is late.
/// It is still waited for: a slow disk costs the launcher time, not the login.
const SCAN_LATE_AFTER: Duration = Duration::from_secs(5);

#[derive(Default)]
pub(super) struct ComponentCatalog {
    service: Option<NativeCatalogService>,
    snapshot: Option<(u64, ApplicationCatalog)>,
    refresh_pending: bool,
    scan_late: bool,
    /// The initial scan ended without a catalog; launcher and dock stay off.
    scan_failed: bool,
    stopped: bool,
    started: Option<Instant>,
    publications: [Option<NativeCatalogPublication>; sophia_config::MAX_SHELL_COMPONENTS],
    next_transaction: u64,
    open_request: Option<opening::OpenRequest>,
    // Presentation settles the request. The first focus may still be owed.
    first_focus: Option<opening::FirstFocus>,
    /// An opening its picker did not show in time, still to be closed.
    withdrawn_opening: Option<(ContentGrant, u64)>,
    next_opening: u64,
    connected_grants: [Option<ContentGrant>; sophia_config::MAX_SHELL_COMPONENTS],
}
impl ComponentCatalog {
    pub(super) fn mint_transaction(&mut self) -> Result<TransactionId, Box<dyn std::error::Error>> {
        self.next_transaction = self
            .next_transaction
            .checked_add(1)
            .ok_or("native transaction exhausted")?;
        Ok(TransactionId::from_raw(self.next_transaction))
    }

    /// Initial scan only. Native peer publication and execution are joined by
    /// their connected-owner service; scanning itself grants neither authority.
    /// A late or failed scan is recorded and leaves the rest of the desktop
    /// running. An error here ends the login, so only a child that scanning
    /// must never have started is one.
    pub(super) fn visit_scan(
        &mut self,
        config: &PersistentXtermSessionConfig,
        launches: &mut SessionLaunchQueue,
        xauthority: &std::path::Path,
    ) -> Result<bool, Box<dyn std::error::Error>> {
        if self.stopped
            || self.scan_failed
            || !config
                .session_profile
                .candidate()
                .components
                .shell_components
                .iter()
                .any(|entry| {
                    matches!(
                        entry.role,
                        sophia_config::ShellComponentRole::ApplicationLauncher
                            | sophia_config::ShellComponentRole::Dock
                    )
                })
        {
            return Ok(false);
        }
        if self.snapshot.is_some() {
            return Ok(true);
        }
        if !self.refresh_pending {
            if let Err(error) = self.begin_scan(config) {
                self.fail_scan("start", &error.to_string());
            }
            return Ok(false);
        }
        let (Some(service), Some(started)) = (self.service.as_mut(), self.started) else {
            self.fail_scan("worker", "catalog worker absent");
            return Ok(false);
        };
        let elapsed = started.elapsed();
        if elapsed >= SCAN_LATE_AFTER && !self.scan_late {
            self.scan_late = true;
            crate::session_eprintln!(
                "sophia_shell_component_catalog schema=1 status=late generation=1"
            );
        }
        let now = u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX);
        // No connected grant is supplied in this initial-scan phase. This cannot
        // execute even if a stale native dispatch was left in the shared queue.
        let event = service.service(
            None,
            launches,
            CatalogProcessEnvironment {
                display: &config.display,
                xauthority,
                control_socket: config.control_socket.as_deref(),
                inspection_socket: config.inspection_socket.as_deref(),
                confinement: config.application_confinement(xauthority),
            },
            now,
        );
        match event {
            NativeCatalogServiceEvent::Catalog(1, result) if self.refresh_pending => {
                self.refresh_pending = false;
                match result {
                    Ok(catalog) => {
                        crate::session_println!(
                            "sophia_shell_component_catalog schema=1 status=built generation=1 entries={}",
                            catalog.entries.len()
                        );
                        if catalog.unreadable_directories > 0 {
                            crate::session_eprintln!(
                                "sophia_shell_component_catalog schema=1 status=incomplete generation=1 unreadable_directories={}",
                                catalog.unreadable_directories
                            );
                        }
                        self.snapshot = Some((1, catalog));
                    }
                    Err(error) => self.fail_scan("scan", &error),
                }
            }
            NativeCatalogServiceEvent::Idle | NativeCatalogServiceEvent::Rejected(_) => {}
            NativeCatalogServiceEvent::Started(child) => {
                // service(None) forbids execution. Keep the real unexpected
                // child in an error carrier instead of silently dropping it.
                return Err(Box::new(native_owner_retirement::RetirementFailure::new(
                    "catalog scan unexpectedly executed a child".into(),
                    NativeRetirement::<LiveProductionNativeScanout>::default(),
                    child,
                )));
            }
            _ => self.fail_scan("worker", "unexpected native catalog scan result"),
        }
        Ok(self.snapshot.is_some())
    }

    /// Submit the one initial scan. Its result is collected by later visits.
    fn begin_scan(
        &mut self,
        config: &PersistentXtermSessionConfig,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let catalog = config
            .application_catalog
            .clone()
            .ok_or("native launcher needs a catalog")?;
        let registered = config
            .applications
            .applications
            .values()
            .map(|app| RegisteredCatalogApplication {
                name: app.id.clone(),
                command: ApplicationLaunchCommand {
                    executable: app.executable.clone(),
                    arguments: app.arguments.clone(),
                    working_directory: None,
                    namespace_recipe: None,
                },
            })
            .collect();
        // Store the actual worker before submitting anything fallible.
        let service = self.service.insert(NativeCatalogService::start(
            catalog,
            registered,
            environment(config),
        )?);
        self.started = Some(Instant::now());
        if !service.refresh(1) {
            return Err("initial catalog refresh refused".into());
        }
        self.refresh_pending = true;
        Ok(())
    }

    /// `cause` is one of the fixed codes the retained log keeps; `reason` is
    /// free text and stays in the session's own log.
    fn fail_scan(&mut self, cause: &'static str, reason: &str) {
        self.refresh_pending = false;
        self.scan_failed = true;
        crate::session_eprintln!(
            "sophia_shell_component_catalog schema=1 status=failed generation=1 cause={cause} reason={reason}"
        );
    }

    pub(super) fn ready(&self) -> bool {
        !self.stopped && self.snapshot.is_some()
    }

    /// Called only through the exact connected native component borrow.
    pub(super) fn publish(
        &mut self,
        transport: &mut sophia_runtime::ShellTransportConnection<'_>,
    ) -> Result<bool, Box<dyn std::error::Error>> {
        if !self.ready() {
            return Ok(false);
        }
        let grant = transport
            .content_grant()
            .ok_or("native catalog has no connected grant")?;
        if !self.connected_grants.contains(&Some(grant)) {
            return Err("catalog peer is not in the current connected inventory".into());
        }
        let index = self
            .publications
            .iter()
            .position(|p| p.as_ref().is_some_and(|p| p.grant() == grant))
            .or_else(|| self.publications.iter().position(Option::is_none))
            .ok_or("catalog publication inventory exhausted")?;
        if self.publications[index].is_none() {
            let (generation, source) = self.snapshot.as_ref().ok_or("native catalog absent")?;
            let catalog = PublishedApplicationCatalog::new(
                grant.connection_epoch,
                *generation,
                source.clone(),
            )
            .map_err(|error| format!("native catalog encoding: {error:?}"))?;
            let next = self
                .next_transaction
                .checked_add(1)
                .ok_or("catalog transaction exhausted")?;
            let publication =
                NativeCatalogPublication::new(transport, TransactionId::from_raw(next), catalog)?;
            self.next_transaction = next;
            self.publications[index] = Some(publication);
        }
        Ok(self.publications[index]
            .as_mut()
            .ok_or("catalog publication absent")?
            .service(transport)?)
    }

    pub(super) fn publication(&self, grant: ContentGrant) -> Option<&NativeCatalogPublication> {
        self.publications
            .iter()
            .flatten()
            .find(|p| p.grant() == grant)
    }

    /// Reconcile once from the complete connected inventory, not from whichever
    /// peer happens to receive this service turn. Validate before revoking any.
    pub(super) fn reconcile_connections(
        &mut self,
        current: &[ContentGrant],
        launches: &mut SessionLaunchQueue,
    ) -> Result<(), Box<dyn std::error::Error>> {
        if current.len() > self.connected_grants.len()
            || current.iter().enumerate().any(|(i, grant)| {
                grant.connection_epoch == 0
                    || grant.content_grant_epoch == 0
                    || current[..i].contains(grant)
            })
        {
            return Err("invalid connected catalog inventory".into());
        }
        for old in self.connected_grants.iter().flatten() {
            if !current.contains(old) {
                launches.revoke_native_catalog_grant(*old);
            }
        }
        for publication in &mut self.publications {
            if publication
                .as_ref()
                .is_some_and(|p| !current.contains(&p.grant()))
            {
                *publication = None;
            }
        }
        for lost in self.connected_grants.into_iter().flatten() {
            if !current.contains(&lost) {
                self.retry_open_request(lost, "disconnected");
            }
        }
        self.connected_grants = std::array::from_fn(|i| current.get(i).copied());
        Ok(())
    }

    pub(super) fn execution_owner(&self, launches: &SessionLaunchQueue) -> Option<ContentGrant> {
        self.service
            .as_ref()
            .and_then(NativeCatalogService::pending_grant)
            .or_else(|| launches.native_catalog_dispatch_grant())
    }

    /// Terminal cleanup, never a seat acknowledgement. On timeout or failure
    /// this actual service remains in the outer Session error carrier.
    pub(super) fn stop(&mut self, launches: &mut SessionLaunchQueue, failures: &mut Vec<String>) {
        self.stopped = true;
        self.cancel_open_request("stopped");
        self.first_focus = None;
        let Some(service) = self.service.as_mut() else {
            return;
        };
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            match service.drain_shutdown(launches) {
                Ok(true) => {
                    self.service = None;
                    self.refresh_pending = false;
                    return;
                }
                Ok(false) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(5));
                }
                Ok(false) => {
                    failures.push("native catalog worker retained after shutdown deadline".into());
                    return;
                }
                Err(error) => {
                    failures.push(format!("native catalog shutdown unresolved: {error}"));
                    return;
                }
            }
        }
    }
}

fn environment(config: &PersistentXtermSessionConfig) -> ApplicationCatalogEnvironment {
    ApplicationCatalogEnvironment {
        namespace_policy: config
            .core_config_state
            .active()
            .session
            .namespace_policy
            .clone(),
        search_path: std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
            .filter(|p| p.is_absolute())
            .collect(),
        locale: std::env::var("LC_ALL")
            .ok()
            .filter(|s| !s.is_empty())
            .or_else(|| std::env::var("LC_MESSAGES").ok().filter(|s| !s.is_empty()))
            .or_else(|| std::env::var("LANG").ok())
            .unwrap_or_else(|| "C".into()),
        current_desktop: std::env::var("XDG_CURRENT_DESKTOP")
            .unwrap_or_else(|_| "Sophia".into())
            .split(':')
            .map(str::to_owned)
            .collect(),
    }
}
