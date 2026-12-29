//! Session join for selected process attempts and their exact borrowed services.
use super::{
    CatalogComponentService, NativeLauncherActionService, NativeLauncherContentService,
    PanelComponentService,
};
use super::{
    RevokedContentGrantLedger,
    component_launch::{ComponentGpuLaunchEvidence, ShellComponentLaunch},
};
use crate::shell_component_connections::{ComponentConnectionKey, ComponentConnectionPhase};
use crate::shell_component_processes::{
    ComponentProcessEvent, ComponentProcessVisit, ShellComponentProcesses,
};
use sophia_backend_live::{LiveProductionVisualRuntime, LiveRenderDeviceIdentitySnapshot};
use sophia_config::{MAX_SHELL_COMPONENTS, ShellComponentConfig, ShellComponentRole, ShellGpuMode};
use sophia_runtime::{
    ContentEpochAccounting, ShellContentAdmissionPolicy, ShellTransportConnection,
    ShellTransportError,
};
use std::path::Path;

mod policy;
#[cfg(feature = "experimental-panel-transfer")]
mod private_panel;
mod scheduling;
#[cfg(all(
    feature = "experimental-panel-loan",
    target_os = "linux",
    target_pointer_width = "64",
    target_has_atomic = "64"
))]
mod sheet_launch;

#[cfg(test)]
#[path = "../../../tests/support/component_reconnect.rs"]
mod reconnect_tests;
#[cfg(all(test, unix))]
pub(crate) use reconnect_tests::PortalEdge;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub enum ShellComponentService {
    Bar(Box<PanelComponentService>),
    Edge(Box<PanelComponentService>),
    Dock(Box<CatalogComponentService>),
    Launcher {
        content: Box<NativeLauncherContentService>,
        actions: NativeLauncherActionService,
    },
}
struct Ready {
    key: ComponentConnectionKey,
    service: ShellComponentService,
}

/// Retain this owner alongside unresolved backend consumers on every error and
/// shutdown path. `poll` does not start replacements, and join success alone
/// cannot dispose byte owners. The live scheduler supplies presentation state.
pub struct ShellComponentSession {
    #[cfg(all(
        feature = "experimental-panel-loan",
        target_os = "linux",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    sheet_start: sheet_launch::Startup,
    #[cfg(all(
        feature = "experimental-panel-loan",
        target_os = "linux",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    sheet_clocks: [Option<(
        ComponentConnectionKey,
        sophia_renderer_live::panel_exchange::PanelClock,
    )>; MAX_SHELL_COMPONENTS],
    #[cfg(all(
        feature = "experimental-panel-loan",
        target_os = "linux",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    sheet_gpu_binding: std::cell::Cell<Option<ComponentConnectionKey>>,
    #[cfg(all(
        feature = "experimental-panel-loan",
        target_os = "linux",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    sheet_attempted: bool,
    portal_edge: Option<(ComponentConnectionKey, std::sync::Arc<()>)>,
    processes: ShellComponentProcesses,
    plans: Vec<ShellComponentLaunch>,
    launch_evidence: [Option<(ComponentConnectionKey, Option<ComponentGpuLaunchEvidence>)>;
        MAX_SHELL_COMPONENTS],
    ready: [Option<Ready>; MAX_SHELL_COMPONENTS],
    revoked: RevokedContentGrantLedger,
    panel_limit: u16,
    policy: ShellContentAdmissionPolicy,
    available: bool,
    stopping: bool,
    #[cfg(feature = "experimental-panel-transfer")]
    pilot: Option<private_panel::Pilot>,
    retry_at: [Option<std::time::Instant>; MAX_SHELL_COMPONENTS],
    start_cursor: usize,
    last_schedule: Option<std::time::Instant>,
    /// The slot the most recent launch attempt selected. A failed start
    /// reports an error that does not carry the slot, so without this the
    /// retained record cannot name the component that failed.
    last_start_slot: Option<usize>,
    /// Consecutive launch, negotiation and service failures per slot.
    failures: [u32; MAX_SHELL_COMPONENTS],
    /// Cleared on a requested stop or the first failure so that reaping
    /// the same scheduled attempt cannot charge another failure.
    started_at: [Option<std::time::Instant>; MAX_SHELL_COMPONENTS],
    /// Set on the visit where a slot's retry first spaces beyond the base
    /// interval, so the transition is recorded once rather than per attempt.
    entered_backoff: Option<usize>,
    /// Gate 4 C3b: the component passes the witness has begun; saturated
    /// once exhausted, which every later record prints as `exhausted`.
    #[cfg(all(
        feature = "experimental-combined-frame-job",
        feature = "experimental-native-frame-transaction",
        feature = "native-session",
        feature = "diagnostic-combined-witness"
    ))]
    witness_cpass: u64,
    /// When each capture slot began waiting for its endpoint before launch.
    #[cfg(feature = "experimental-shell-capture")]
    capture_wait: [Option<std::time::Instant>; MAX_SHELL_COMPONENTS],
}

pub(super) fn component_launch_identity(role: ShellComponentRole) -> Option<(u64, &'static str)> {
    match role {
        ShellComponentRole::Bar => Some((4, "bar")),
        ShellComponentRole::Dock => Some((5, "dock")),
        ShellComponentRole::ApplicationLauncher => Some((6, "launcher")),
        ShellComponentRole::Edge => Some((8, "edge")),
        ShellComponentRole::Descriptor => None,
    }
}

impl ShellComponentSession {
    #[cfg(feature = "experimental-shell-capture")]
    pub(crate) fn service_capture_maintenance(
        &mut self,
        native: &mut sophia_backend_live::LiveProductionNativeScanout,
        wake: &sophia_wake::Notifier,
    ) {
        let (installation, errors) =
            self.processes
                .service_capture_maintenance(native, !self.stopping, wake);
        if let Err(error) = installation {
            tracing::warn!(%error, "shell capture endpoint maintenance retained for retry");
        }
        for (binding, error) in errors {
            tracing::warn!(slot = binding.slot, grant = ?binding.grant, ?error,
                "shell capture settlement retained for exact owner");
        }
    }

    #[cfg(feature = "experimental-shell-capture")]
    pub(crate) fn retire_captured_imports(
        &mut self,
        native: &mut sophia_backend_live::LiveProductionNativeScanout,
    ) -> std::result::Result<(), sophia_backend_live::LiveRendererScanoutBufferExportDetail> {
        // At most four resource evictions per turn. No acknowledgment can be
        // manufactured without the native owner that visits the actual stores.
        // A managed lease only records retirement intent; its allocation stays
        // charged to the renderer until the pool itself recycles it.
        self.processes
            .retire_capture_imports(&mut 4, &mut |image| match &**image {
                sophia_runtime::ContentCapturedImage::Exported(_) => native
                    .evict_shell_capture_imports(
                        sophia_renderer_live::LiveRendererImageId::from_raw(image.image_id().raw()),
                    ),
                sophia_runtime::ContentCapturedImage::Managed(_) => Ok(()),
            })
    }

    #[cfg(feature = "experimental-shell-capture")]
    pub(crate) fn capture_retirement_pending(&self) -> bool {
        self.processes.capture_retirement_pending()
    }

    /// Storage mode for capture endpoints this session installs later.
    pub(crate) fn set_capture_destination_reuse(&mut self, enabled: bool) {
        #[cfg(feature = "experimental-shell-capture")]
        self.processes.set_capture_destination_reuse(enabled);
        #[cfg(not(feature = "experimental-shell-capture"))]
        let _ = enabled;
    }

    /// Frame transport accepts only the authenticated bar's owned-ring image source.
    #[cfg(feature = "experimental-native-frame-transaction")]
    pub(crate) fn enable_frame_transactions(
        &mut self,
        terminal_only: bool,
        lean: bool,
    ) -> Result<()> {
        if !self
            .plans
            .iter()
            .any(|plan| crate::live_session::frame_transactions::eligible_bar(plan.selection()))
        {
            return Err("SFT requires a selected bar permitted by the frame profile".into());
        }
        if lean {
            self.processes.enable_lean_frame_transactions()?;
            #[cfg(all(
                feature = "experimental-panel-loan",
                target_os = "linux",
                target_pointer_width = "64",
                target_has_atomic = "64"
            ))]
            self.sheet_start.frames_enabled();
        } else if terminal_only {
            self.processes.enable_terminal_frame_transactions()?;
        } else {
            self.processes.enable_frame_transactions()?;
        }
        Ok(())
    }

    pub fn authenticate(
        &mut self,
        launches: &crate::launch_authentication::LaunchCoordinator,
        namespaces: &mut sophia_runtime::NamespaceRegistry,
    ) -> Result<()> {
        for (slot, plan) in self.plans.iter().enumerate() {
            let (principal, role) = component_launch_identity(plan.selection().role)
                .ok_or("descriptor has a separate owner")?;
            let namespace = namespaces.create_namespace(
                sophia_protocol::NamespaceProfile::Confined,
                sophia_protocol::NamespaceCapabilities::NONE,
            );
            self.processes.authenticate(
                slot,
                crate::launch_authentication::LaunchPolicy {
                    principal,
                    namespace: namespace.id.raw(),
                    audience: principal,
                    role: sophia_runtime::ProtectionDomainRole::MetadataShell,
                },
                role,
                launches.endpoint(),
            )?;
        }
        Ok(())
    }

    /// `directory` is the already-created Session-private endpoint parent.
    /// Each role endpoint performs its own ownership/mode validation.
    pub fn prepare(
        selections: &[ShellComponentConfig],
        panel_limit: u16,
        device: Option<LiveRenderDeviceIdentitySnapshot>,
        directory: &Path,
        policy: ShellContentAdmissionPolicy,
        bubblewrap: &Path,
    ) -> Result<Self> {
        if selections.is_empty() || selections.len() > MAX_SHELL_COMPONENTS {
            return Err("component session requires one through four selected roles".into());
        }
        sophia_config::validate_shell_component_reservations(selections)?;
        if selections
            .iter()
            .any(|s| s.role == ShellComponentRole::Edge)
            && !matches!(
                policy,
                ShellContentAdmissionPolicy::Granted {
                    discrete_input: true
                }
            )
        {
            return Err("edge providers require content-input".into());
        }
        // Validate all policies before creating any endpoint. Denied roles
        // never inherit the bar's optional render device.
        let plans = selections
            .iter()
            .map(|selection| {
                ShellComponentLaunch::new(
                    selection.clone(),
                    Some(panel_limit),
                    (selection.gpu == ShellGpuMode::Direct)
                        .then(|| device.clone())
                        .flatten(),
                    bubblewrap,
                )
            })
            .collect::<Result<Vec<_>>>()?;
        let mut processes = ShellComponentProcesses::new()?;
        for plan in &plans {
            let selected = plan.selection();
            let slot = processes.add_with_transport(
                &selected.id,
                selected.role,
                &directory.join(&selected.id),
                rustix::process::geteuid().as_raw(),
                selected.transport,
            )?;
            // Only a role granted the render node may be offered DMA-BUF.
            #[cfg(feature = "experimental-shell-capture")]
            processes
                .grant_capture_device(slot, plan.gpu.capture_device())
                .map_err(|error| format!("{error:?}"))?;
            #[cfg(not(feature = "experimental-shell-capture"))]
            let _ = slot;
        }
        Ok(Self {
            #[cfg(all(
                feature = "experimental-panel-loan",
                target_os = "linux",
                target_pointer_width = "64",
                target_has_atomic = "64"
            ))]
            sheet_start: sheet_launch::Startup::configured(selections, policy),
            processes,
            plans,
            launch_evidence: std::array::from_fn(|_| None),
            ready: std::array::from_fn(|_| None),
            revoked: Default::default(),
            panel_limit,
            policy,
            #[cfg(all(
                feature = "experimental-panel-loan",
                target_os = "linux",
                target_pointer_width = "64",
                target_has_atomic = "64"
            ))]
            sheet_clocks: std::array::from_fn(|_| None),
            #[cfg(all(
                feature = "experimental-panel-loan",
                target_os = "linux",
                target_pointer_width = "64",
                target_has_atomic = "64"
            ))]
            sheet_gpu_binding: std::cell::Cell::new(None),
            #[cfg(all(
                feature = "experimental-panel-loan",
                target_os = "linux",
                target_pointer_width = "64",
                target_has_atomic = "64"
            ))]
            sheet_attempted: false,
            portal_edge: None,
            available: false,
            stopping: false,
            #[cfg(feature = "experimental-panel-transfer")]
            pilot: private_panel::Pilot::configured(selections, policy),
            retry_at: std::array::from_fn(|_| None),
            start_cursor: 0,
            last_schedule: None,
            last_start_slot: None,
            failures: [0; MAX_SHELL_COMPONENTS],
            started_at: std::array::from_fn(|_| None),
            entered_backoff: None,
            #[cfg(all(
                feature = "experimental-combined-frame-job",
                feature = "experimental-native-frame-transaction",
                feature = "native-session",
                feature = "diagnostic-combined-witness"
            ))]
            witness_cpass: 0,
            #[cfg(feature = "experimental-shell-capture")]
            capture_wait: [None; MAX_SHELL_COMPONENTS],
        })
    }

    /// The slot of the most recent launch attempt, for reporting a failure
    /// that the error itself cannot attribute.
    pub fn last_start_slot(&self) -> Option<usize> {
        self.last_start_slot
    }

    /// The slot whose retry interval first widened on this visit, if any.
    pub fn entered_backoff(&self) -> Option<usize> {
        self.entered_backoff
    }

    /// Evidence belongs to this successfully negotiated attempt, never a later
    /// occupant of the same role slot. Preparation alone is not admission.
    pub fn launch_evidence(
        &self,
        key: ComponentConnectionKey,
    ) -> Result<(ShellComponentRole, Option<&ComponentGpuLaunchEvidence>)> {
        if self.processes.phase(key)? != ComponentConnectionPhase::Connected {
            return Err("component launch evidence requires a connected attempt".into());
        }
        let (observed, gpu) = self
            .launch_evidence
            .get(key.slot)
            .and_then(Option::as_ref)
            .ok_or("component launch evidence missing")?;
        if *observed != key {
            return Err("stale component launch evidence".into());
        }
        Ok((self.plans[key.slot].selection().role, gpu.as_ref()))
    }

    /// Correlate the pre-exec inventory with the supervisor that actually
    /// negotiated this grant. Child output alone cannot establish custody.
    pub(in crate::live_session) fn record_gpu_binding(
        &self,
        key: ComponentConnectionKey,
        gpu: &ComponentGpuLaunchEvidence,
    ) -> Result<()> {
        if gpu.epoch != key.grant.connection_epoch {
            return Err("GPU grant differs from the connected attempt".into());
        }
        let process = self
            .processes
            .authenticated_supervisor(key)
            .ok_or("missing authenticated GPU component")?;
        let protection = process
            .protection_evidence()
            .ok_or("missing GPU component custody")?;
        let observation = super::gpu::domain::observation(process.launch_spec())
            .ok_or("missing GPU component observation")?;
        crate::session_println!(
            "sophia_shell_component_gpu_domain schema=1 status=bound protected=true slot={} connection_epoch={} content_grant_epoch={} observation_id={} grant_epoch={} device_major={} device_minor={} peer_pid={} supervisor_pid={}",
            key.slot,
            key.grant.connection_epoch,
            key.grant.content_grant_epoch,
            observation,
            gpu.epoch,
            gpu.major,
            gpu.minor,
            protection.peer_pid,
            protection.supervisor_pid,
        );
        #[cfg(all(
            feature = "experimental-panel-loan",
            target_os = "linux",
            target_pointer_width = "64",
            target_has_atomic = "64"
        ))]
        if self.processes.connected_sheet(key)? {
            self.sheet_gpu_binding.set(Some(key));
        }
        Ok(())
    }

    #[cfg(all(
        feature = "experimental-panel-loan",
        target_os = "linux",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    fn ensure_sheet_binding(
        &self,
        key: ComponentConnectionKey,
        gpu: &ComponentGpuLaunchEvidence,
    ) -> Result<()> {
        // A different role can end the poll after this wire negotiated but
        // before its event reached the logger. A receipt belongs to one exact
        // connection. Device, launch and current selection are checked separately.
        if self.sheet_gpu_binding.get() != Some(key) {
            self.record_gpu_binding(key, gpu)?;
        }
        Ok(())
    }

    pub fn attempt(&self, slot: usize) -> Option<ComponentConnectionKey> {
        self.processes.attempt(slot)
    }
    #[cfg(all(
        feature = "experimental-panel-loan",
        target_os = "linux",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    /// Reconcile the exact connection on every visit. The negotiation
    /// event itself can be missed when a different role fails in that turn.
    pub(in crate::live_session) fn join_selected_sheet(
        &mut self,
        key: ComponentConnectionKey,
        outputs: &[sophia_engine::HeadlessOutput],
        wake: impl FnOnce() -> sophia_wake::Notifier,
    ) -> Result<()> {
        if !self.processes.connected_sheet(key)? {
            return Ok(());
        }
        let ready = self.ready[key.slot]
            .as_ref()
            .filter(|r| r.key == key)
            .ok_or("sheet role unavailable")?;
        let ShellComponentService::Bar(bar) = &ready.service else {
            return Err("sheet requires the bar".into());
        };
        if bar.has_sheet() {
            return Ok(());
        }
        // Spend the service attempt even if the head or device has gone
        // away since negotiation. The worker also owns a process-wide claim.
        if std::mem::replace(&mut self.sheet_attempted, true) {
            return Err("sheet attempt already spent".into());
        }
        let started = self.started_at[key.slot].ok_or("sheet start time missing")?;
        let (ShellComponentRole::Bar, Some(evidence)) = self.launch_evidence(key)? else {
            return Err("sheet GPU launch unavailable".into());
        };
        self.ensure_sheet_binding(key, evidence)?;
        let (device, output) =
            self.plans[key.slot]
                .gpu
                .panel_target(key.grant.connection_epoch, evidence, outputs)?;
        self.sheet_start.check_output(key, output)?;
        // The journal receipt can outlive the supervised launch. Retain
        // the exact activation through the worker's last send check.
        let supervision = self.processes.take_sheet_authority(key).and_then(|authority| {
            let process = authority.operator_custody().0.try_clone_peer().ok()?;
            Some(sophia_linux_peer::panel_sheet::Supervision::new(process, move || {
                authority.live().unwrap_or(false)
            }))
        }).ok_or_else(|| {
            crate::session_println!(
                "sophia_panel_sheet schema=1 status=stop connection_epoch={} content_grant_epoch={} cause=custody_ended",
                key.grant.connection_epoch, key.grant.content_grant_epoch
            );
            "sheet launch authority unavailable"
        })?;
        let verifier = self
            .sheet_start
            .take_verifier(key, output)
            .ok_or("sheet verifier unavailable")?;
        let clock = self.sheet_clocks[key.slot]
            .take()
            .filter(|(active, _)| *active == key)
            .map(|(_, clock)| clock)
            .unwrap_or_else(|| sophia_renderer_live::panel_exchange::PanelClock::new(started));
        self.with_service(key, |service, wire| {
            let ShellComponentService::Bar(bar) = service else {
                return Err("sheet requires the bar");
            };
            bar.attach_panel_sheet(
                wire,
                output,
                &device,
                (supervision, verifier),
                wake(),
                clock,
            )
        })??;
        Ok(())
    }

    pub fn retained_processes(&self) -> usize {
        (0..self.plans.len())
            .filter(|slot| {
                self.processes
                    .attempt(*slot)
                    .is_some_and(|key| self.processes.process_retained(key))
            })
            .count()
    }
    pub fn process_retained(&self, key: ComponentConnectionKey) -> bool {
        self.processes.process_retained(key)
    }
    pub fn accounting(&self) -> ContentEpochAccounting {
        self.processes.accounting()
    }
    pub fn pending_revocations(&self) -> usize {
        self.revoked.len()
    }

    #[cfg(all(
        feature = "experimental-panel-loan",
        target_os = "linux",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    pub(in crate::live_session) fn cover_panel_sheets(
        &mut self,
        locked: bool,
        now: std::time::Instant,
    ) {
        // A launch starts only on an active desktop. Cover can arrive while
        // its wire is still negotiating, before there is a service to notify.
        // Pause only the first-picture budget, never the authentication timer.
        if !self.sheet_attempted {
            for slot in 0..self.plans.len() {
                if let Some(key) = self.processes.attempt(slot)
                    && let Some(started) = self.started_at[slot]
                    && self.connections().sheet_selected(key)
                {
                    let entry = &mut self.sheet_clocks[slot];
                    if entry.as_ref().is_some_and(|(active, _)| *active != key) {
                        *entry = None;
                    }
                    let (_, clock) = entry.get_or_insert_with(|| {
                        (
                            key,
                            sophia_renderer_live::panel_exchange::PanelClock::new(started),
                        )
                    });
                    if locked {
                        clock.lock(now);
                    } else {
                        clock.unlock(now);
                    }
                }
            }
        }
        for ready in self.ready.iter_mut().flatten() {
            if let ShellComponentService::Bar(bar) = &mut ready.service {
                bar.cover_panel_sheet(locked, now);
            }
        }
    }

    #[cfg(all(
        feature = "experimental-panel-loan",
        target_os = "linux",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    pub(in crate::live_session) fn panel_outputs_changed(&mut self) {
        for ready in self.ready.iter_mut().flatten() {
            if let ShellComponentService::Bar(bar) = &mut ready.service {
                bar.stop_panel_sheet("outputs_changed");
            }
        }
    }

    #[cfg(all(
        feature = "experimental-panel-loan",
        target_os = "linux",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    fn stop_sheet(&mut self, key: ComponentConnectionKey) {
        self.sheet_start.stop(key);
        if let Some(ready) = self.ready.get_mut(key.slot).and_then(Option::as_mut)
            && ready.key == key
            && let ShellComponentService::Bar(bar) = &mut ready.service
        {
            bar.stop_panel_sheet("attempt_ended");
        }
    }

    pub(in crate::live_session) fn revoke_pending_actions(&mut self) -> Result<()> {
        for (key, _) in self.connected_roles().into_iter().flatten() {
            self.with_service(key, |service, transport| {
                match service {
                    ShellComponentService::Bar(bar) | ShellComponentService::Edge(bar) => {
                        bar.content.revoke_pending_actions()
                    }
                    ShellComponentService::Dock(dock) => dock.content.revoke_pending_actions(),
                    ShellComponentService::Launcher { content, actions } => {
                        actions.revoke_pending_actions();
                        return content.revoke_pending_accepts(transport);
                    }
                }
                Ok(())
            })??;
        }
        Ok(())
    }

    /// Pausing disarms service before signaling. Continue polling this owner to
    /// reap retained processes; failure never changes stopping into available.
    pub fn set_presentation_available(&mut self, available: bool) -> Result<()> {
        self.available = available && !self.stopping;
        if !self.available {
            self.stop_all()?;
        }
        Ok(())
    }
    pub fn request_shutdown(&mut self) -> Result<()> {
        self.stopping = true;
        self.available = false;
        self.stop_all()
    }
    fn stop_all(&mut self) -> Result<()> {
        #[cfg(all(
            feature = "experimental-panel-loan",
            target_os = "linux",
            target_pointer_width = "64",
            target_has_atomic = "64"
        ))]
        self.sheet_start.cancel();
        self.portal_edge = None;
        let mut first = None;
        for slot in 0..self.plans.len() {
            if let Some(key) = self.processes.attempt(slot)
                && let Err(error) = self.stop(key)
                && first.is_none()
            {
                first = Some(error);
            }
        }
        first.map_or(Ok(()), Err)
    }
    pub fn stop(&mut self, key: ComponentConnectionKey) -> Result<()> {
        self.revoke_attempt(key)?;
        self.started_at[key.slot] = None;
        Ok(())
    }
    fn revoke_attempt(&mut self, key: ComponentConnectionKey) -> Result<()> {
        // Do not let a stale caller fill the cleanup inventory for a successor.
        self.processes.phase(key)?;
        #[cfg(all(
            feature = "experimental-panel-loan",
            target_os = "linux",
            target_pointer_width = "64",
            target_has_atomic = "64"
        ))]
        self.stop_sheet(key);
        self.portal_edge.take_if(|(current, _)| *current == key);
        self.revoked.record(key.grant)?;
        self.processes.request_stop(key).map_err(Into::into)
    }
    pub(crate) fn fail_service_at(
        &mut self,
        key: ComponentConnectionKey,
        source: &'static str,
        error: &(dyn std::error::Error + 'static),
    ) -> Result<()> {
        let transport = error.downcast_ref::<ShellTransportError>();
        let cause = crate::component_start_cause::service_error(source, error);
        let stage = if let Some(ready) = self.ready.get(key.slot).and_then(Option::as_ref)
            && ready.key == key
            && let ShellComponentService::Bar(bar) | ShellComponentService::Edge(bar) =
                &ready.service
        {
            if matches!(
                transport,
                Some(ShellTransportError::ContentCandidate(
                    sophia_runtime::ContentCandidateError::Stale
                ))
            ) {
                bar.content.record_stale_candidate(key, source);
            }
            bar.content.service_stage()
        } else {
            "unavailable"
        };
        // Only host classifications cross the recording boundary. An I/O
        // error may contain arbitrary text, including what looks like fields.
        crate::session_eprintln!(
            "sophia_shell_component schema=1 status=service_failed slot={} connection_epoch={} content_grant_epoch={} source={source} stage={stage} cause={cause}",
            key.slot,
            key.grant.connection_epoch,
            key.grant.content_grant_epoch
        );
        self.stop_after_failure(key)
    }

    /// Ends a component that failed in service: records the failure, stops
    /// its attempt and spaces its retry. A failed stop or retry deadline is
    /// returned at once, with the attempt's custody retained; it is not
    /// completed cleanup.
    pub fn fail_service(
        &mut self,
        key: ComponentConnectionKey,
        reason: &dyn std::fmt::Display,
    ) -> Result<()> {
        crate::session_eprintln!(
            "sophia_shell_component schema=1 status=service_failed slot={} connection_epoch={} content_grant_epoch={} reason={reason}",
            key.slot,
            key.grant.connection_epoch,
            key.grant.content_grant_epoch
        );
        self.stop_after_failure(key)
    }
    pub(crate) fn stop_after_failure(&mut self, key: ComponentConnectionKey) -> Result<()> {
        self.revoke_attempt(key)?;
        self.space_retry(key.slot)
    }
    fn space_retry(&mut self, slot: usize) -> Result<()> {
        // The next visit clears the transition before reading it.
        if self.record_service_failure(slot, std::time::Instant::now())? {
            crate::session_eprintln!(
                "sophia_shell_component schema=1 status=start_backoff slot={slot}"
            );
        }
        Ok(())
    }
    /// One bounded process/negotiation visit. Services are constructed only for
    /// the actual successful role negotiation, not from an advertised profile.
    pub fn poll(&mut self, bytes: usize) -> Result<ComponentProcessVisit> {
        let visit = self.processes.visit(bytes);
        self.finish_poll(visit, ShellComponentProcesses::turn_connected)
    }

    pub fn poll_authenticated(
        &mut self,
        bytes: usize,
        launches: &mut crate::launch_authentication::LaunchCoordinator,
        wake: sophia_wake::Notifier,
    ) -> Result<ComponentProcessVisit> {
        let visit =
            self.processes
                .visit_authenticated(bytes, launches, wake, std::time::Instant::now());
        self.finish_poll(visit, ShellComponentProcesses::turn_connected)
    }

    /// `poll_authenticated` with every slot's image service hooked over its
    /// combined row (gate 4 C3): the visit at the pass's one Instant, then
    /// `turn_combined_images` at the site `turn_connected` has, with that
    /// site's handling.
    #[cfg(all(
        feature = "experimental-combined-frame-job",
        feature = "experimental-native-frame-transaction",
        feature = "native-session"
    ))]
    pub(crate) fn poll_authenticated_combined<N: sophia_backend_live::ShellContentNative>(
        &mut self,
        bytes: usize,
        launches: &mut crate::launch_authentication::LaunchCoordinator,
        wake: sophia_wake::Notifier,
        turn: &mut crate::shell_component_connections::combined_row::CombinedTurn<'_, N>,
    ) -> Result<ComponentProcessVisit> {
        let visit = self
            .processes
            .visit_authenticated(bytes, launches, wake, turn.instant);
        self.finish_poll(visit, |processes| processes.turn_combined_images(turn))
    }

    /// Each slot's content layer for the combined turn (gate 4 C3): Shell for
    /// a slot whose Ready service is the bar, the layer its content service
    /// submits on without a catalog; `None` for every other slot, which takes
    /// today's path. A per-pass role hint read before the poll: a slot's role
    /// is its plan's, which the poll does not change, and it grants nothing.
    #[cfg(all(
        feature = "experimental-combined-frame-job",
        feature = "experimental-native-frame-transaction",
        feature = "native-session"
    ))]
    pub(crate) fn content_layers(
        &self,
    ) -> [Option<sophia_backend_live::LiveShellContentLayer>; MAX_SHELL_COMPONENTS] {
        std::array::from_fn(|slot| {
            self.ready[slot].as_ref().and_then(|ready| {
                matches!(ready.service, ShellComponentService::Bar(_))
                    .then_some(sophia_backend_live::LiveShellContentLayer::Shell)
            })
        })
    }

    /// Every slot's combined-row walk (gate 4 C3); each slot's failure.
    #[cfg(all(
        feature = "experimental-combined-frame-job",
        feature = "experimental-native-frame-transaction",
        feature = "native-session"
    ))]
    pub(crate) fn turn_combined_walk<N: sophia_backend_live::ShellContentNative>(
        &mut self,
        native: &mut N,
        instant: std::time::Instant,
        #[cfg(all(
            feature = "experimental-combined-frame-job",
            feature = "experimental-native-frame-transaction",
            feature = "native-session",
            feature = "diagnostic-combined-witness"
        ))]
        witness: crate::shell_component_connections::combined_row::WitnessPass,
    ) -> [Option<(ComponentConnectionKey, ShellTransportError)>; MAX_SHELL_COMPONENTS] {
        self.processes.turn_combined_walk(
            native,
            instant,
            #[cfg(all(
                feature = "experimental-combined-frame-job",
                feature = "experimental-native-frame-transaction",
                feature = "native-session",
                feature = "diagnostic-combined-witness"
            ))]
            witness,
        )
    }

    /// Gate 4 C3b: the next component pass number, `None` once exhausted;
    /// the counter then stays saturated.
    #[cfg(all(
        feature = "experimental-combined-frame-job",
        feature = "experimental-native-frame-transaction",
        feature = "native-session",
        feature = "diagnostic-combined-witness"
    ))]
    pub(crate) fn begin_combined_pass(&mut self) -> Option<u64> {
        let next = self.witness_cpass.checked_add(1);
        self.witness_cpass = next.unwrap_or(u64::MAX);
        next
    }

    /// Gate 4 C3b: the last pass number begun, `None` once exhausted.
    #[cfg(all(
        feature = "experimental-combined-frame-job",
        feature = "experimental-native-frame-transaction",
        feature = "native-session",
        feature = "diagnostic-combined-witness"
    ))]
    pub(crate) fn witness_cpass(&self) -> Option<u64> {
        (self.witness_cpass != u64::MAX).then_some(self.witness_cpass)
    }

    /// Gate 4 C3b: the slots the hooked images step is expected to visit.
    #[cfg(all(
        feature = "experimental-combined-frame-job",
        feature = "experimental-native-frame-transaction",
        feature = "native-session",
        feature = "diagnostic-combined-witness"
    ))]
    pub(crate) fn witness_expected_slots(&self) -> Vec<usize> {
        self.processes.witness_expected_slots()
    }

    /// Gate 4 C3b: the closing inventory; the number of slots it covers.
    #[cfg(all(
        feature = "experimental-combined-frame-job",
        feature = "experimental-native-frame-transaction",
        feature = "native-session",
        feature = "diagnostic-combined-witness"
    ))]
    pub(crate) fn witness_inventory(&self) -> usize {
        self.processes.witness_inventory()
    }

    /// `turn` is the visit's one image-service turn of every connected wire,
    /// `turn_connected` today; it runs at exactly one of the two sites below
    /// when the visit reaches it.
    fn finish_poll(
        &mut self,
        visit: ComponentProcessVisit,
        turn: impl FnOnce(
            &mut ShellComponentProcesses,
        ) -> [Option<(ComponentConnectionKey, ShellTransportError)>;
            MAX_SHELL_COMPONENTS],
    ) -> Result<ComponentProcessVisit> {
        // A stopped renderer can finish after the replacement has started.
        // Its worker wakes this same owner. Never schedule an idle poll.
        #[cfg(all(
            feature = "experimental-panel-loan",
            target_os = "linux",
            target_pointer_width = "64",
            target_has_atomic = "64"
        ))]
        for ready in self.ready.iter_mut().flatten() {
            if let ShellComponentService::Bar(bar) = &mut ready.service {
                bar.content.observe_sheet_retirement();
            }
        }
        for event in visit.processes.iter().flatten() {
            let key = match event {
                ComponentProcessEvent::ProcessRetired(key, _)
                | ComponentProcessEvent::Failed(key, _) => *key,
            };
            #[cfg(all(
                feature = "experimental-panel-loan",
                target_os = "linux",
                target_pointer_width = "64",
                target_has_atomic = "64"
            ))]
            self.stop_sheet(key);
            self.portal_edge.take_if(|(current, _)| *current == key);
            self.revoked.record(key.grant)?;
            if self.started_at[key.slot].is_some() {
                self.space_retry(key.slot)?;
            }
        }
        for (key, result) in visit.negotiations.iter().flatten() {
            if !self.available || self.stopping {
                self.stop(*key)?;
            } else if result.is_err() {
                self.stop_after_failure(*key)?;
            }
        }
        if !self.available || self.stopping {
            // Wires are revoked, but submitted image validation still owns
            // descriptors and must finish its retired-store handoff.
            for (key, error) in turn(&mut self.processes).into_iter().flatten() {
                crate::session_eprintln!(
                    "sophia_shell_component schema=1 status=image_drain_failed slot={} reason={error}",
                    key.slot
                );
            }
            return Ok(visit);
        }
        // Reconcile actual connected owners, not only this visit's events. An
        // earlier role failure must not lose a neighbor's successful negotiation.
        for slot in 0..self.plans.len() {
            let Some(key) = self.processes.attempt(slot) else {
                continue;
            };
            if self.processes.phase(key)? != ComponentConnectionPhase::Connected
                || self.ready[slot]
                    .as_ref()
                    .is_some_and(|ready| ready.key == key)
            {
                continue;
            }
            #[cfg(feature = "experimental-panel-transfer")]
            if self.fail_before_service(key)? {
                continue;
            }
            let role = self.plans[key.slot].selection().role;
            let reservation = self.plans[key.slot].selection().reservation;
            let limit = reservation.map_or(self.panel_limit, |p| p.max_thickness);
            let input = matches!(
                self.policy,
                ShellContentAdmissionPolicy::Granted {
                    discrete_input: true
                }
            );
            let service = self
                .processes
                .with_connection(key, |transport| match role {
                    ShellComponentRole::Descriptor => {
                        Err(sophia_runtime::ShellTransportError::MissingCapability)
                    }
                    ShellComponentRole::Dock => {
                        CatalogComponentService::new(transport, limit, reservation)
                            .map(|service| ShellComponentService::Dock(Box::new(service)))
                    }
                    ShellComponentRole::Bar | ShellComponentRole::Edge => {
                        PanelComponentService::new(transport, limit, input).map(|service| {
                            let service = Box::new(service.with_reservation(reservation));
                            if role == ShellComponentRole::Edge {
                                ShellComponentService::Edge(service)
                            } else {
                                ShellComponentService::Bar(service)
                            }
                        })
                    }
                    ShellComponentRole::ApplicationLauncher => {
                        NativeLauncherContentService::new(transport).map(|content| {
                            ShellComponentService::Launcher {
                                content: Box::new(content),
                                actions: NativeLauncherActionService::default(),
                            }
                        })
                    }
                })?;
            match service {
                Ok(mut service) => {
                    if let Some(old) = &mut self.ready[key.slot] {
                        use ShellComponentService::{Bar, Dock, Edge};
                        match (&mut service, &mut old.service) {
                            (Bar(new), Bar(old)) | (Edge(new), Edge(old)) => {
                                new.content.inherit_work_area(&mut old.content)
                            }
                            (Dock(new), Dock(old)) => {
                                new.content.inherit_work_area(&mut old.content)
                            }
                            _ => {}
                        }
                    }
                    self.ready[key.slot] = Some(Ready { key, service });
                }
                Err(error) => {
                    self.stop_after_failure(key)?;
                    return Err(error.into());
                }
            }
        }
        // Every connected wire turns once per visit, so the readiness the
        // owner's wait subscribed is consumed even when no role service has
        // work for that wire. A failure ends that component as a service
        // failure would.
        for (key, error) in turn(&mut self.processes).into_iter().flatten() {
            self.fail_service_at(key, "wire", &error)?;
        }
        Ok(visit)
    }

    #[cfg(all(
        feature = "experimental-panel-loan",
        target_os = "linux",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    fn verifier_wait(&self) -> Option<rustix::event::PollFd<'_>> {
        if !self.available || self.stopping {
            return None;
        }
        self.ready
            .iter()
            .flatten()
            .find_map(|ready| match &ready.service {
                ShellComponentService::Bar(bar) => bar.panel_sheet_wait_fd(),
                _ => None,
            })
    }

    /// Readiness of wires and validation workers. Revoked wires disappear
    /// while paused or stopping, but workers retain their completion wakeups.
    pub fn poll_fds(&self) -> Vec<rustix::event::PollFd<'_>> {
        let mut fds = Vec::new();
        self.visit_poll_fds(|fd| fds.push(fd));
        fds
    }

    pub fn visit_poll_fds<'a>(&'a self, visit: impl FnMut(rustix::event::PollFd<'a>)) {
        #[cfg(all(
            feature = "experimental-panel-loan",
            target_os = "linux",
            target_pointer_width = "64",
            target_has_atomic = "64"
        ))]
        let visit = {
            let mut visit = visit;
            if let Some(fd) = self.verifier_wait() {
                visit(fd);
            }
            visit
        };
        self.processes.visit_poll_fds(visit)
    }

    pub fn subscribe_wait<'a>(
        &'a self,
        fds: &mut smallvec::SmallVec<[rustix::event::PollFd<'a>; 64]>,
    ) -> crate::shell_component_connections::ComponentWaits<'a> {
        // ComponentWaits indexes its own entries from the length on entry.
        #[cfg(all(
            feature = "experimental-panel-loan",
            target_os = "linux",
            target_pointer_width = "64",
            target_has_atomic = "64"
        ))]
        if let Some(fd) = self.verifier_wait() {
            fds.push(fd);
        }
        self.processes.subscribe_wait(fds)
    }

    pub(crate) fn steady_supervisors(
        &self,
    ) -> impl Iterator<Item = &sophia_runtime::ProcessSupervisor> {
        self.processes.steady_supervisors()
    }

    pub(crate) fn connections(
        &self,
    ) -> &crate::shell_component_connections::ShellComponentConnections {
        self.processes.connections()
    }

    pub(crate) fn fd_readiness(&self) -> crate::shell_component_connections::ComponentFdReadiness {
        self.processes.fd_readiness()
    }

    pub fn discard_readiness(&self) {
        self.processes.discard_readiness();
    }

    /// Whether a connected wire holds records the next visit can move.
    pub fn output_pending(&self) -> bool {
        self.available && !self.stopping && self.processes.output_pending()
    }

    pub(crate) fn outcome_ack_pending(&self) -> bool {
        self.available
            && !self.stopping
            && self
                .connections()
                .connected_transports()
                .any(|t| t.outcome_ack_pending())
    }

    pub fn authentication_wait(&self, now: std::time::Instant) -> std::time::Duration {
        // Pausing cancels authority but still owns pending spawn/reap work.
        let wait = self.processes.authentication_wait(now);
        #[cfg(all(
            feature = "experimental-panel-loan",
            target_os = "linux",
            target_pointer_width = "64",
            target_has_atomic = "64"
        ))]
        let wait = self
            .ready
            .iter()
            .flatten()
            .filter_map(|ready| {
                let ShellComponentService::Bar(bar) = &ready.service else {
                    return None;
                };
                bar.panel_sheet_deadline()
                    .map(|at| at.saturating_duration_since(now))
            })
            .fold(wait, std::cmp::min);
        #[cfg(feature = "experimental-panel-transfer")]
        if let Some(pilot) = &self.pilot
            && self.available
            && !self.stopping
        {
            return pilot.limit_wait(now, wait);
        }
        wait
    }

    /// Exact connected attempt plus current presentation permission is required
    /// on every borrow. Retained old service metadata grants no IPC authority.
    pub fn with_service<T>(
        &mut self,
        key: ComponentConnectionKey,
        service: impl FnOnce(&mut ShellComponentService, &mut ShellTransportConnection<'_>) -> T,
    ) -> Result<T> {
        if !self.available || self.stopping {
            return Err("component service paused".into());
        }
        let ready = self
            .ready
            .get_mut(key.slot)
            .and_then(Option::as_mut)
            .filter(|ready| ready.key == key)
            .ok_or("component service has no negotiated owner")?;
        Ok(self
            .processes
            .with_connection(key, |transport| service(&mut ready.service, transport))?)
    }

    /// `with_service` lending the slot's combined row beside the transport
    /// (G3-5c C2; the production bar branch from gate 4 C3): the same checks
    /// in the same order.
    #[cfg(all(
        feature = "experimental-combined-frame-job",
        feature = "experimental-native-frame-transaction",
        feature = "native-session"
    ))]
    pub(crate) fn with_combined_service<T>(
        &mut self,
        key: ComponentConnectionKey,
        service: impl FnOnce(
            &mut ShellComponentService,
            &mut ShellTransportConnection<'_>,
            &mut crate::shell_component_connections::combined_row::CombinedRow,
        ) -> T,
    ) -> Result<T> {
        if !self.available || self.stopping {
            return Err("component service paused".into());
        }
        let ready = self
            .ready
            .get_mut(key.slot)
            .and_then(Option::as_mut)
            .filter(|ready| ready.key == key)
            .ok_or("component service has no negotiated owner")?;
        Ok(self
            .processes
            .with_connection_and_row(key, |transport, row| {
                service(&mut ready.service, transport, row)
            })?)
    }
    /// A revoked peer cannot read an outcome, but its last flip can
    /// still land while the native owner drains.
    pub(in crate::live_session) fn before_detach(
        owner: Option<&mut Self>,
    ) -> impl FnOnce(&LiveProductionVisualRuntime) + '_ {
        move |runtime| {
            if let Some(components) = owner {
                components.processes.settle_retired_presentations(runtime);
            }
        }
    }
    pub fn settle_revocations(
        &mut self,
        runtime: Option<&mut LiveProductionVisualRuntime>,
    ) -> Result<usize> {
        let Some(runtime) = runtime else {
            return Ok(0);
        };
        // A disconnected peer cannot poll its terminal, even if the frame lands later.
        self.processes.settle_retired_presentations(runtime);
        let settled = self.revoked.settle_with(Some(&mut |grant| {
            Ok::<_, Box<dyn std::error::Error>>(
                runtime.revoke_shell_content_retirement_claims(grant),
            )
        }))?;
        Ok(settled.grants)
    }
    /// A head can move or disappear while its component is disconnected.
    pub(in crate::live_session) fn reproject_work_area(
        &mut self,
        bounds: &[(sophia_protocol::OutputId, sophia_protocol::Rect)],
        root: sophia_protocol::Rect,
    ) {
        for ready in self.ready.iter_mut().flatten() {
            let content = match &mut ready.service {
                ShellComponentService::Bar(bar) | ShellComponentService::Edge(bar) => {
                    &mut bar.content
                }
                ShellComponentService::Dock(dock) => &mut dock.content,
                ShellComponentService::Launcher { .. } => continue,
            };
            content.reproject_work_area(bounds, root);
        }
    }

    /// A successor replaces each output's reservation at its own first presentation.
    pub fn work_area_bands(&self) -> Vec<sophia_engine::ShellReservationBand> {
        let mut bands = Vec::new();
        self.write_work_area_bands(&mut bands);
        bands
    }

    pub fn write_work_area_bands(&self, bands: &mut Vec<sophia_engine::ShellReservationBand>) {
        bands.clear();
        for ready in self.ready.iter().flatten() {
            match &ready.service {
                ShellComponentService::Bar(bar) | ShellComponentService::Edge(bar) => {
                    bar.content.append_work_area_bands(bands)
                }
                ShellComponentService::Dock(dock) => dock.content.append_work_area_bands(bands),
                ShellComponentService::Launcher { .. } => {}
            }
        }
    }

    pub fn collect(&mut self) -> ContentEpochAccounting {
        self.processes.collect()
    }

    /// Only after the caller transfers the real final backend/CPU consumers.
    /// Pending process custody or grant cleanup returns that owner unchanged.
    pub fn finish_after_backend_drop<B>(
        &mut self,
        backend: B,
    ) -> std::result::Result<(usize, ContentEpochAccounting), B> {
        if !self.stopping || self.revoked.len() != 0 {
            return Err(backend);
        }
        self.processes.finish_after_backend_drop(backend)
    }
    pub fn phase(&self, key: ComponentConnectionKey) -> Result<ComponentConnectionPhase> {
        Ok(self.processes.phase(key)?)
    }
}
