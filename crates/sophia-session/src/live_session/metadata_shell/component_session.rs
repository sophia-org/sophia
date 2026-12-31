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
mod polling;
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
        feature = "experimental-linux-shell",
        target_os = "linux",
        target_arch = "x86_64"
    ))]
    direct_shell: bool,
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

    /// The bar speaks draft shell revision 20 from its first attempt.
    #[cfg(all(
        feature = "experimental-target-pointer",
        target_os = "linux",
        target_arch = "x86_64"
    ))]
    pub(crate) fn enable_shell_r20(&mut self) -> Result<()> {
        Ok(self.processes.enable_shell_r20()?)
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
        // Preparing endpoints alone grants no content. Bind the login budget
        // before the first authenticated role can acquire launch authority.
        #[cfg(all(
            target_os = "linux",
            target_arch = "x86_64",
            feature = "native-pixel-pull"
        ))]
        if !cfg!(test) {
            if self.plans.iter().any(|plan| {
                let component = plan.selection();
                component.gpu != ShellGpuMode::Denied
                    || !matches!(
                        component.role,
                        ShellComponentRole::Bar | ShellComponentRole::ApplicationLauncher
                    )
            }) {
                return Err("the protected pixel profile requires a CPU bar or launcher".into());
            }
            self.processes.select_native_pixels(
                crate::namespace_launch::NativeLimits::from_environment(
                    "SOPHIA_SHELL_CGROUP_ROOT",
                )?,
            )?;
        }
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

    /// Give each component that names a service its reader endpoint beneath
    /// `directory`. Follows `authenticate`; the rest keep one endpoint.
    pub(crate) fn grant_services(
        &mut self,
        host: &sophia_runtime::service_files::HostServices,
        directory: &Path,
        launches: &crate::launch_authentication::LaunchCoordinator,
    ) -> Result<()> {
        for (slot, plan) in self.plans.iter().enumerate() {
            let selection = plan.selection();
            let services = &selection.services;
            if !services.is_empty() {
                self.processes.grant_services(
                    slot,
                    super::super::service_provider::grant(
                        &host.for_component(&selection.id),
                        services,
                        &selection.service_actions,
                    ),
                    // An identity has no dot, so this is no component's directory.
                    &directory.join(format!("services.{slot}")),
                    launches.endpoint(),
                )?;
            }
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
            #[cfg(all(
                feature = "experimental-linux-shell",
                target_os = "linux",
                target_arch = "x86_64"
            ))]
            direct_shell: false,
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
        let render = (evidence.major, evidence.minor);
        let (supervision, peer) = self.processes.take_sheet_authority(key).and_then(|authority| {
            let process = authority.operator_custody().0.try_clone_peer().ok()?;
            let stat = rustix::fs::fstat(&process).ok()?;
            Some((sophia_linux_peer::panel_sheet::Supervision::new(process, move || {
                authority.live().unwrap_or(false)
            }), (stat.st_dev, stat.st_ino)))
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
        sheet_launch::identify(&verifier, key, peer, render)?;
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
        self.sheet_start.unavailable(self.stopping);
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
        #[cfg(all(
            feature = "native-pixel-pull",
            target_os = "linux",
            target_arch = "x86_64"
        ))]
        if self.stopping {
            return self.processes.request_logout(key).map_err(Into::into);
        }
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
