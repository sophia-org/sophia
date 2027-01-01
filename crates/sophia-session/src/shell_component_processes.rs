//! Process custody joined to the single Session component/content registry.
use crate::shell_component_connections::*;
use sophia_config::{MAX_SHELL_COMPONENTS, ShellComponentRole, ShellTransportSelection};
use sophia_runtime::*;
use std::path::Path;
use std::time::Duration;

#[cfg(feature = "native-session")]
mod authentication;

#[cfg(all(
    target_os = "linux",
    target_arch = "x86_64",
    feature = "native-pixel-pull"
))]
mod retirement;

#[cfg(all(
    feature = "experimental-output-bindings",
    target_os = "linux",
    target_arch = "x86_64"
))]
use crate::launch_authentication::startup::preparation::PullProfile;
#[cfg(all(
    target_os = "linux",
    target_arch = "x86_64",
    feature = "native-pixel-pull"
))]
use crate::namespace_launch::pressure::{self, Role};

#[cfg(all(test, feature = "native-session"))]
#[path = "../tests/support/component_reconnect/connection.rs"]
pub(crate) mod reconnect_fixture;

#[derive(Default)]
struct ProcessSlot {
    key: Option<ComponentConnectionKey>,
    #[cfg(all(
        feature = "native-pixel-pull",
        target_os = "linux",
        target_arch = "x86_64"
    ))]
    shutdown: Option<retirement::Shutdown>,
    process: Option<ProcessSupervisor>,
    #[cfg(all(
        target_os = "linux",
        target_arch = "x86_64",
        feature = "native-pixel-pull"
    ))]
    limit: Option<sophia_linux_peer::launch_limit::LaunchLimit>,
    #[cfg(all(
        target_os = "linux",
        target_arch = "x86_64",
        feature = "native-pixel-pull"
    ))]
    drain: Option<retirement::Drain>,
    #[cfg(feature = "native-session")]
    authentication: Option<authentication::ComponentAuthentication>,
}

impl ProcessSlot {
    fn stop_process(&mut self) -> Result<(), ProcessSupervisorError> {
        let Some(process) = self.process.as_mut() else {
            return Ok(());
        };
        #[cfg(all(
            feature = "native-pixel-pull",
            target_os = "linux",
            target_arch = "x86_64"
        ))]
        if self.limit.is_some() {
            return process.request_confined_termination();
        }
        process.request_termination()
    }

    fn draining(&self) -> bool {
        #[cfg(all(
            target_os = "linux",
            target_arch = "x86_64",
            feature = "native-pixel-pull"
        ))]
        {
            self.drain.is_some()
        }
        #[cfg(not(all(
            target_os = "linux",
            target_arch = "x86_64",
            feature = "native-pixel-pull"
        )))]
        {
            false
        }
    }

    fn retained(&self) -> bool {
        #[cfg(feature = "native-session")]
        if self
            .authentication
            .as_ref()
            .is_some_and(|auth| auth.retained())
        {
            return true;
        }
        self.process.is_some() || self.draining()
    }
}

#[derive(Debug)]
pub enum ComponentProcessEvent {
    ProcessRetired(ComponentConnectionKey, Result<(), ComponentConnectionError>),
    Failed(ComponentConnectionKey, String),
}
pub struct ComponentProcessVisit {
    pub processes: [Option<ComponentProcessEvent>; MAX_SHELL_COMPONENTS],
    pub negotiations: [Option<ComponentNegotiationEvent>; MAX_SHELL_COMPONENTS],
    pub stop_errors: [Option<(ComponentConnectionKey, String)>; MAX_SHELL_COMPONENTS],
}

pub struct ShellComponentProcesses {
    connections: ShellComponentConnections,
    #[cfg(all(
        target_os = "linux",
        target_arch = "x86_64",
        feature = "native-pixel-pull"
    ))]
    native: Option<crate::launch_authentication::startup::preparation::Queue>,
    slots: [ProcessSlot; MAX_SHELL_COMPONENTS],
    cursor: usize,
}
impl ShellComponentProcesses {
    /// Permit the terminal-only SFT option before reserving any connection.
    #[cfg(feature = "experimental-native-frame-transaction")]
    pub fn enable_terminal_frame_transactions(&mut self) -> Result<(), ComponentConnectionError> {
        self.connections.enable_terminal_frame_transactions()
    }

    /// Permit lean SFT commits (bit 20, with terminal-only) before any attempt is reserved.
    #[cfg(feature = "experimental-native-frame-transaction")]
    pub fn enable_lean_frame_transactions(&mut self) -> Result<(), ComponentConnectionError> {
        self.connections.enable_lean_frame_transactions()
    }

    /// Enable the bar's explicit SFT negotiation before reserving any attempt.
    #[cfg(feature = "experimental-native-frame-transaction")]
    pub fn enable_frame_transactions(&mut self) -> Result<(), ComponentConnectionError> {
        self.connections.enable_frame_transactions()
    }

    /// Serve the bar draft shell revision 20, before reserving any attempt.
    #[cfg(all(
        feature = "experimental-target-pointer",
        target_os = "linux",
        target_arch = "x86_64"
    ))]
    pub fn enable_shell_r20(
        &mut self,
        pointer: sophia_runtime::ContentPointerPermissions,
    ) -> Result<(), ComponentConnectionError> {
        self.connections.enable_shell_r20(pointer)
    }

    pub fn new() -> Result<Self, ComponentConnectionError> {
        Ok(Self {
            connections: ShellComponentConnections::new()?,
            #[cfg(all(
                target_os = "linux",
                target_arch = "x86_64",
                feature = "native-pixel-pull"
            ))]
            native: None,
            slots: std::array::from_fn(|_| ProcessSlot::default()),
            cursor: 0,
        })
    }
    pub fn add(
        &mut self,
        id: &str,
        role: ShellComponentRole,
        directory: &Path,
        uid: u32,
    ) -> Result<usize, ComponentConnectionError> {
        self.connections.add(id, role, directory, uid)
    }
    pub fn add_with_transport(
        &mut self,
        id: &str,
        role: ShellComponentRole,
        directory: &Path,
        uid: u32,
        wire: ShellTransportSelection,
    ) -> Result<usize, ComponentConnectionError> {
        self.connections
            .add_with_transport(id, role, directory, uid, wire)
    }
    pub fn attempt(&self, slot: usize) -> Option<ComponentConnectionKey> {
        self.slots.get(slot).and_then(|s| s.key)
    }
    #[cfg(all(
        feature = "experimental-output-bindings",
        target_os = "linux",
        target_arch = "x86_64"
    ))]
    pub(crate) fn select_bar_output(
        &mut self,
        slot: usize,
        selected: &sophia_config::ShellComponentConfig,
    ) -> Result<(), ComponentConnectionError> {
        if self.slots.get(slot).is_some_and(ProcessSlot::retained) {
            return Err(ComponentConnectionError::Busy);
        }
        self.connections.select_bar_output(slot, selected)
    }

    /// Select the protected source path before any component is started.
    #[cfg(all(
        target_os = "linux",
        target_arch = "x86_64",
        feature = "native-pixel-pull"
    ))]
    pub(crate) fn select_native_pixels(
        &mut self,
        limits: crate::namespace_launch::NativeLimits,
    ) -> Result<(), String> {
        if self.native.is_some() || self.slots.iter().any(|slot| slot.key.is_some()) {
            return Err("native shell launch selection is already fixed".into());
        }
        self.native =
            Some(crate::launch_authentication::startup::preparation::Queue::start(limits)?);
        Ok(())
    }
    #[cfg(all(
        target_os = "linux",
        target_arch = "x86_64",
        feature = "native-pixel-pull"
    ))]
    pub(crate) fn pressure_suspended(&self) -> bool {
        self.native.is_some() && pressure::check(Role::Shell, pressure::SHELL_LAUNCH).is_err()
    }

    #[cfg(all(
        feature = "experimental-output-bindings",
        target_os = "linux",
        target_arch = "x86_64"
    ))]
    pub(crate) fn output_launch_suspended(&self, slot: usize) -> bool {
        self.native.is_some()
            && self.connections.pull_profile(slot) == Ok(PullProfile::EachOutput)
            && pressure::check(Role::Shell, PullProfile::EachOutput.projection()).is_err()
    }

    /// Reserve before preparing device policy. A failed preparation burns its
    /// epoch. The actual supervisor is installed before spawning, so a returned
    /// launch/negotiation error cannot discard a still-running child.
    pub fn start(
        &mut self,
        slot: usize,
        prepare: impl FnOnce(ComponentConnectionKey, &Path) -> Result<ProcessLaunchSpec, String>,
        policy: ShellContentAdmissionPolicy,
    ) -> Result<ComponentConnectionKey, String> {
        self.start_with(slot, |owner, key| owner.prepare_named(key, prepare), policy)
    }

    #[cfg(all(
        feature = "experimental-linux-shell",
        target_os = "linux",
        target_arch = "x86_64"
    ))]
    pub(crate) fn start_linux_shell(
        &mut self,
        slot: usize,
        plan: &crate::live_session::metadata_shell::component_launch::ShellComponentLaunch,
        policy: ShellContentAdmissionPolicy,
    ) -> Result<ComponentConnectionKey, String> {
        if self.native.is_none() {
            return Err("direct shell needs protected pixel placement".into());
        }
        self.start_with(
            slot,
            |owner, key| {
                let request = plan
                    .linux_request(owner, key, policy)
                    .map_err(|e| e.to_string())?;
                if request.key != key {
                    return Err("shell attempt changed".into());
                }
                ProcessLaunchSpec::linux_shell(request.executable, request.inputs)
                    .map_err(|e| e.to_string())
            },
            policy,
        )
    }

    fn start_with(
        &mut self,
        slot: usize,
        prepare: impl FnOnce(&Self, ComponentConnectionKey) -> Result<ProcessLaunchSpec, String>,
        policy: ShellContentAdmissionPolicy,
    ) -> Result<ComponentConnectionKey, String> {
        if self.slots.get(slot).is_none_or(ProcessSlot::retained) {
            return Err("component process busy or unknown".into());
        }
        #[cfg(all(
            feature = "experimental-output-bindings",
            target_os = "linux",
            target_arch = "x86_64"
        ))]
        if self.native.is_none()
            && self.connections.pull_profile(slot) == Ok(PullProfile::EachOutput)
        {
            return Err("per-output bar requires protected pixel placement".into());
        }
        #[cfg(all(
            target_os = "linux",
            target_arch = "x86_64",
            feature = "native-pixel-pull"
        ))]
        if self.native.is_some() {
            let projected = pressure::SHELL_LAUNCH;
            #[cfg(feature = "experimental-output-bindings")]
            let projected = projected.max(
                self.connections
                    .pull_profile(slot)
                    .map_err(|e| e.to_string())?
                    .projection(),
            );
            pressure::check(Role::Shell, projected).map_err(|e| e.to_string())?;
            if self.slots[slot].authentication.is_none()
                || policy
                    != (ShellContentAdmissionPolicy::Granted {
                        discrete_input: true,
                    })
            {
                return Err("protected shell pixel admission is unavailable".into());
            }
            self.connections.prepare_native_pull(slot)?;
            let result = self
                .reserve_start(slot)
                .and_then(|key| self.start_reserved(key, prepare, policy));
            if result.is_err() {
                self.connections.cancel_panel_listener(slot);
            }
            return result;
        }
        let key = self.reserve_start(slot)?;
        self.start_reserved(key, prepare, policy)
    }

    #[cfg(all(
        feature = "experimental-panel-loan",
        target_os = "linux",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    pub(crate) fn start_panel_sheet(
        &mut self,
        slot: usize,
        prepare: impl FnOnce(ComponentConnectionKey, &Path) -> Result<ProcessLaunchSpec, String>,
        policy: ShellContentAdmissionPolicy,
    ) -> Result<ComponentConnectionKey, String> {
        #[cfg(all(
            target_os = "linux",
            target_arch = "x86_64",
            feature = "native-pixel-pull"
        ))]
        if self.native.is_some() {
            return Err("a native pixel launch cannot use a panel sheet".into());
        }
        let owner = self.slots.get(slot).ok_or("unknown component")?;
        if owner.retained() || owner.authentication.is_none() {
            return Err("panel sheet requires fresh authentication".into());
        }
        if !matches!(
            policy,
            ShellContentAdmissionPolicy::Granted {
                discrete_input: true
            }
        ) {
            return Err("panel sheet requires discrete input".into());
        }
        self.connections
            .prepare_sheet_listener(slot)
            .map_err(|e| e.to_string())?;
        let key = self.reserve_start(slot).inspect_err(|_| {
            self.connections.cancel_sheet_listener(slot);
        })?;
        if let Err(error) = self.connections.select_sheet(key) {
            let cleanup = self.request_stop(key).err();
            return Err(format!("{error}; cleanup={cleanup:?}"));
        }
        self.start_reserved(key, |owner, key| owner.prepare_named(key, prepare), policy)
    }

    fn reserve_start(&mut self, slot: usize) -> Result<ComponentConnectionKey, String> {
        let key = self
            .connections
            .reserve_attempt(slot)
            .map_err(|e| e.to_string())?;
        self.slots[slot].key = Some(key);
        Ok(key)
    }

    // This path grants endpoint directories to the wrapped component.
    // A direct launch uses only the pins in its typed request.
    fn prepare_named(
        &self,
        key: ComponentConnectionKey,
        prepare: impl FnOnce(ComponentConnectionKey, &Path) -> Result<ProcessLaunchSpec, String>,
    ) -> Result<ProcessLaunchSpec, String> {
        let slot = key.slot;
        let path = self
            .connections
            .socket_path(slot)
            .map_err(|e| e.to_string())?;
        let mut spec = prepare(key, path)?;
        if spec.protection_domain.is_none() {
            return Err("component requires protected launch".into());
        }
        let wire = self
            .connections
            .transport_selection(slot)
            .map_err(|e| e.to_string())?;
        // Strip the retired variable and any supplied 9P endpoint. Only
        // this owner's protected endpoint may reach the child.
        spec.environment.retain(|(name, _)| {
            name != "SOPHIA_SHELL_SOCKET"
                && name != ShellTransportSelection::NineP2000L.socket_env()
                && name != SOPHIA_SERVICE_9P_SOCKET_ENV
        });
        spec = spec.env(wire.socket_env(), path).process_group();
        #[cfg(feature = "native-session")]
        if let Some(authentication) = &self.slots[slot].authentication {
            return authentication.offer_services(spec);
        }
        Ok(spec)
    }

    fn start_reserved(
        &mut self,
        key: ComponentConnectionKey,
        prepare: impl FnOnce(&Self, ComponentConnectionKey) -> Result<ProcessLaunchSpec, String>,
        policy: ShellContentAdmissionPolicy,
    ) -> Result<ComponentConnectionKey, String> {
        let slot = key.slot;
        let result = (|| {
            let spec = prepare(self, key)?;
            #[cfg(feature = "native-session")]
            if let Some(authentication) = self.slots[slot].authentication.as_mut() {
                #[cfg(all(
                    target_os = "linux",
                    target_arch = "x86_64",
                    feature = "native-pixel-pull"
                ))]
                let plan = self
                    .native
                    .as_ref()
                    .map(|queue| {
                        self.connections
                            .native_pull_plan(key)
                            .map(|plan| (queue, plan))
                    })
                    .transpose()?;
                let _pending = authentication.start(spec, policy)?;
                #[cfg(all(
                    target_os = "linux",
                    target_arch = "x86_64",
                    feature = "native-pixel-pull"
                ))]
                if let Some((queue, plan)) = plan {
                    _pending.prepare_pull(queue, plan);
                }
                #[cfg(all(
                    feature = "experimental-panel-loan",
                    target_os = "linux",
                    target_pointer_width = "64",
                    target_has_atomic = "64"
                ))]
                {
                    _pending.retain_sheet_authority = self.connections.sheet_selected(key);
                }
                crate::session_println!(
                    "sophia_shell_component schema=1 status=launch_requested slot={} connection_epoch={}",
                    key.slot,
                    key.grant.connection_epoch
                );
                return Ok(key);
            }
            let process = self.slots[slot]
                .process
                .insert(ProcessSupervisor::new(SupervisedProcessKind::Shell, spec));
            process
                .apply(SupervisorCommand::StartProcess {
                    process: SupervisedProcessKind::Shell,
                    delay: Duration::ZERO,
                })
                .map_err(|e| e.to_string())?;
            let evidence = process
                .protection_evidence()
                .ok_or("missing component protection evidence")?
                .clone();
            // The unauthenticated compatibility path has no image channel.
            // Advertise that limit instead of granting unusable CPU content.
            let policy = match policy {
                ShellContentAdmissionPolicy::Granted { .. } => {
                    ShellContentAdmissionPolicy::Unavailable
                }
                other => other,
            };
            self.connections
                .begin_negotiation(key, &evidence, Duration::from_secs(5), policy)
                .map_err(|e| e.to_string())?;
            Ok(key)
        })();
        if let Err(error) = result {
            let cleanup = self.request_stop(key).err();
            return Err(format!("{error}; cleanup={cleanup:?}"));
        }
        result
    }
    /// Reject a known mismatch before spending an epoch or asking the
    /// launch owner for a child. Selection still checks the reserved key.
    #[cfg(feature = "experimental-panel-transfer")]
    pub(crate) fn check_trial_launch(&mut self, slot: usize) -> Result<(), &'static str> {
        self.connections.check_trial_profile(slot)?;
        if self.slots[slot].authentication.is_none() {
            return Err("no_fresh_authentication");
        }
        #[cfg(feature = "experimental-resident-transfer")]
        self.connections.prepare_panel_listener(slot)?;
        Ok(())
    }

    #[cfg(feature = "experimental-resident-transfer")]
    pub(crate) fn cancel_panel_listener(&mut self, slot: usize) {
        self.connections.cancel_panel_listener(slot);
    }

    #[cfg(feature = "experimental-panel-transfer")]
    pub(crate) fn note_trial_pause(&mut self, key: ComponentConnectionKey, reason: &'static str) {
        self.connections.note_trial_pause(key, reason);
    }

    #[cfg(feature = "experimental-panel-transfer")]
    pub(crate) fn select_trial(
        &mut self,
        key: ComponentConnectionKey,
    ) -> Result<ComponentConnectionKey, String> {
        if self.slots[key.slot].authentication.is_some()
            && self.connections.select_trial(key).is_ok()
        {
            return Ok(key);
        }
        self.request_stop(key)?;
        Err("panel trial requires a fresh authenticated bar".into())
    }
    /// Revoke connection authority first, then signal without blocking neighboring
    /// service. Errors retain the exact process and prevent replacement.
    pub fn request_stop(&mut self, key: ComponentConnectionKey) -> Result<(), String> {
        let slot = self.slots.get_mut(key.slot).ok_or("unknown component")?;
        if slot.key != Some(key) {
            return Err("stale component process".into());
        }
        let revoke = self.connections.close(key).map_err(|e| e.to_string());
        #[cfg(feature = "native-session")]
        if let Some(authentication) = slot.authentication.as_mut() {
            // Closing the local wire removes all service authority immediately.
            // The next authentication visit cancels/reaps a pending spawn and
            // retires the registration before allowing another attempt.
            authentication.stop();
        }
        let signal = slot.stop_process().map_err(|e| e.to_string());
        revoke.and(signal)
    }
    pub fn visit(&mut self, negotiation_bytes: usize) -> ComponentProcessVisit {
        let mut events = std::array::from_fn(|_| None);
        for (offset, event) in events.iter_mut().enumerate() {
            let index = (self.cursor + offset) % MAX_SHELL_COMPONENTS;
            // Rechecked at the visit: a registration made while connected
            // excuses nothing once the component has left that phase.
            let steady = self.slots[index].key.is_some_and(|key| self.steady(key));
            let slot = &mut self.slots[index];
            #[cfg(all(
                target_os = "linux",
                target_arch = "x86_64",
                feature = "native-pixel-pull"
            ))]
            if slot.drain.is_some() {
                *event = slot.poll_drain();
                continue;
            }
            let (Some(key), Some(process)) = (slot.key, slot.process.as_mut()) else {
                continue;
            };
            let result = if process.child_id().is_none() {
                Ok(Some(SupervisorEvent::ProcessExited))
            } else if steady {
                process.poll_after_owner_wait()
            } else {
                process.poll()
            };
            match result {
                Ok(Some(SupervisorEvent::ProcessExited)) => {
                    let status = process.exit_status();
                    let exit = match status {
                        Some(status) if status.success() => "success",
                        Some(status) if status.code().is_some() => "failure",
                        Some(_) => "signal",
                        None => "unknown",
                    };
                    crate::session_println!(
                        "sophia_shell_component schema=1 status=process_exited slot={} connection_epoch={} exit={exit}",
                        key.slot,
                        key.grant.connection_epoch
                    );
                    #[cfg(all(
                        feature = "native-pixel-pull",
                        target_os = "linux",
                        target_arch = "x86_64"
                    ))]
                    drop(slot.shutdown.take());
                    slot.process = None;
                    #[cfg(all(
                        feature = "experimental-panel-loan",
                        target_os = "linux",
                        target_pointer_width = "64",
                        target_has_atomic = "64"
                    ))]
                    if let Some(auth) = slot.authentication.as_mut() {
                        auth.sheet_authority = None;
                    }
                    let closed = self.connections.close(key);
                    #[cfg(all(
                        target_os = "linux",
                        target_arch = "x86_64",
                        feature = "native-pixel-pull"
                    ))]
                    if let Some(limit) = slot.limit.take() {
                        // Revoke now even if the kernel still reports a task.
                        slot.drain = Some(retirement::Drain::new(key, closed, limit, status));
                        *event = slot.poll_drain();
                        continue;
                    }
                    *event = Some(ComponentProcessEvent::ProcessRetired(key, closed));
                }
                Ok(_) => {}
                Err(error) => {
                    let stop = self.request_stop(key).err();
                    *event = Some(ComponentProcessEvent::Failed(
                        key,
                        format!("{error}; stop={stop:?}"),
                    ));
                }
            }
        }
        self.cursor = (self.cursor + 1) % MAX_SHELL_COMPONENTS;
        let negotiations = self
            .connections
            .poll_negotiations(negotiation_bytes.min(64 * 1024));
        let mut stop_errors = std::array::from_fn(|_| None);
        for (index, (key, result)) in negotiations.iter().flatten().enumerate() {
            if result.is_err()
                && let Err(error) = self.request_stop(*key)
            {
                stop_errors[index] = Some((*key, error));
            }
        }
        ComponentProcessVisit {
            processes: events,
            negotiations,
            stop_errors,
        }
    }
    #[cfg(all(
        feature = "experimental-panel-loan",
        target_os = "linux",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    pub(crate) fn connected_sheet(
        &self,
        key: ComponentConnectionKey,
    ) -> Result<bool, ComponentConnectionError> {
        self.connections.connected_sheet(key)
    }

    pub fn with_connection<R>(
        &mut self,
        key: ComponentConnectionKey,
        service: impl FnOnce(&mut ShellTransportConnection<'_>) -> R,
    ) -> Result<R, ComponentConnectionError> {
        self.connections.with_connection(key, service)
    }
    /// `with_connection` lending the slot's combined row too (G3-5c C2).
    #[cfg(all(
        feature = "experimental-combined-frame-job",
        feature = "experimental-native-frame-transaction",
        feature = "native-session"
    ))]
    pub(crate) fn with_connection_and_row<R>(
        &mut self,
        key: ComponentConnectionKey,
        service: impl FnOnce(
            &mut ShellTransportConnection<'_>,
            &mut crate::shell_component_connections::combined_row::CombinedRow,
        ) -> R,
    ) -> Result<R, ComponentConnectionError> {
        self.connections.with_connection_and_row(key, service)
    }
    /// Step 1 of the combined turn: every slot's hooked image service
    /// (G3-5d d-2b1; production from gate 4 C3).
    #[cfg(all(
        feature = "experimental-combined-frame-job",
        feature = "experimental-native-frame-transaction",
        feature = "native-session"
    ))]
    pub(crate) fn turn_combined_images<N: sophia_backend_live::ShellContentNative>(
        &mut self,
        turn: &mut crate::shell_component_connections::combined_row::CombinedTurn<'_, N>,
    ) -> [Option<(ComponentConnectionKey, ShellTransportError)>; MAX_SHELL_COMPONENTS] {
        self.connections.turn_combined_images(turn)
    }
    /// Step 3 of the combined turn: every slot's walk (G3-5d d-2b1;
    /// production from gate 4 C3).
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
        self.connections.turn_combined_walk(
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
    /// Gate 4 C3b: the slots the hooked images step is expected to visit.
    #[cfg(all(
        feature = "experimental-combined-frame-job",
        feature = "experimental-native-frame-transaction",
        feature = "native-session",
        feature = "diagnostic-combined-witness"
    ))]
    pub(crate) fn witness_expected_slots(&self) -> Vec<usize> {
        self.connections.witness_expected_slots()
    }
    /// Gate 4 C3b: the closing inventory; the number of slots it covers.
    #[cfg(all(
        feature = "experimental-combined-frame-job",
        feature = "experimental-native-frame-transaction",
        feature = "native-session",
        feature = "diagnostic-combined-witness"
    ))]
    pub(crate) fn witness_inventory(&self) -> usize {
        self.connections.witness_inventory()
    }
    pub fn poll_fds(&self) -> Vec<rustix::event::PollFd<'_>> {
        self.connections.poll_fds()
    }
    pub fn visit_poll_fds<'a>(&'a self, visit: impl FnMut(rustix::event::PollFd<'a>)) {
        self.connections.visit_poll_fds(visit)
    }

    pub fn subscribe_wait<'a>(
        &'a self,
        fds: &mut smallvec::SmallVec<[rustix::event::PollFd<'a>; 64]>,
    ) -> crate::shell_component_connections::ComponentWaits<'a> {
        self.connections.subscribe_wait(fds)
    }

    /// Steady service is a connected component of a native session. A slot
    /// that is negotiating, refused, revoked or stopping is not steady.
    fn steady(&self, key: ComponentConnectionKey) -> bool {
        cfg!(feature = "native-session")
            && matches!(
                self.connections.phase(key),
                Ok(ComponentConnectionPhase::Connected)
            )
    }

    /// Supervisors of steady components, whose reap `visit` may leave to
    /// the owner wait's observation.
    #[cfg_attr(not(feature = "native-session"), allow(dead_code))]
    pub(crate) fn steady_supervisors(&self) -> impl Iterator<Item = &ProcessSupervisor> {
        self.slots.iter().filter_map(|slot| {
            slot.process
                .as_ref()
                .filter(|_| slot.key.is_some_and(|key| self.steady(key)))
        })
    }

    /// The connection owner, for wait subscriptions made beside other descriptors.
    #[cfg_attr(not(feature = "native-session"), allow(dead_code))]
    pub(crate) fn connections(
        &self,
    ) -> &crate::shell_component_connections::ShellComponentConnections {
        &self.connections
    }

    #[cfg(feature = "native-session")]
    pub(crate) fn fd_readiness(&self) -> crate::shell_component_connections::ComponentFdReadiness {
        self.connections.fd_readiness()
    }

    pub fn discard_readiness(&self) {
        self.connections.discard_readiness();
    }
    pub fn output_pending(&self) -> bool {
        self.connections.output_pending()
    }
    pub fn authentication_wait(&self, now: std::time::Instant) -> Duration {
        #[cfg(feature = "native-session")]
        if self.slots.iter().any(|slot| {
            slot.draining()
                || slot
                    .authentication
                    .as_ref()
                    .is_some_and(|auth| auth.needs_visit())
        }) {
            return self
                .connections
                .authentication_wait(now)
                .min(Duration::from_millis(10));
        }
        self.connections.authentication_wait(now)
    }
    pub fn turn_connected(
        &mut self,
    ) -> [Option<(ComponentConnectionKey, ShellTransportError)>; MAX_SHELL_COMPONENTS] {
        self.connections.turn_connected()
    }
    #[cfg(feature = "experimental-shell-capture")]
    pub(crate) fn retire_capture_imports<E>(
        &mut self,
        remaining: &mut usize,
        evict: &mut impl FnMut(&std::sync::Arc<ContentCapturedImage>) -> Result<(), E>,
    ) -> Result<(), E> {
        self.connections.retire_capture_imports(remaining, evict)
    }
    #[cfg(feature = "experimental-shell-capture")]
    #[cfg_attr(not(feature = "native-session"), allow(dead_code))]
    pub(crate) fn capture_retirement_pending(&self) -> bool {
        self.connections.capture_retirement_pending()
    }

    #[cfg(feature = "experimental-shell-capture")]
    #[cfg_attr(not(feature = "native-session"), allow(dead_code))]
    pub(crate) fn set_capture_destination_reuse(&mut self, enabled: bool) {
        self.connections.set_capture_destination_reuse(enabled);
    }

    #[cfg(feature = "experimental-shell-capture")]
    #[cfg_attr(not(feature = "native-session"), allow(dead_code))]
    pub(crate) fn grant_capture_device(
        &mut self,
        slot: usize,
        device: Option<u64>,
    ) -> Result<(), ComponentConnectionError> {
        self.connections.grant_capture_device(slot, device)
    }
    #[cfg(feature = "experimental-shell-capture")]
    #[cfg_attr(not(feature = "native-session"), allow(dead_code))]
    pub(crate) fn capture_launch_ready(&self, slot: usize) -> bool {
        self.connections.capture_launch_ready(slot)
    }

    #[cfg(all(feature = "experimental-shell-capture", feature = "native-session"))]
    pub(crate) fn service_capture_maintenance(
        &mut self,
        native: &mut sophia_backend_live::LiveProductionNativeScanout,
        available: bool,
        wake: &sophia_wake::Notifier,
    ) -> (
        std::io::Result<()>,
        Vec<(crate::shell_capture_owner::Binding, ShellTransportError)>,
    ) {
        let installation = self
            .connections
            .service_capture_endpoint(native, available, wake);
        // Even a failed/closing installation must reconcile old receipts.
        let errors = self.connections.service_capture_completions();
        // Maintenance publishes after the component input turn; deliver those
        // records now without consuming another peer request or Source packet.
        self.connections.flush_capture_publications();
        (installation, errors)
    }
    #[cfg(feature = "native-session")]
    pub(crate) fn settle_retired_presentations(
        &mut self,
        runtime: &sophia_backend_live::LiveProductionVisualRuntime,
    ) {
        let mut settled = false;
        for (grant, candidates) in self.connections.retired_submissions() {
            for head in runtime.input_projections() {
                let Some(binding) = head.content.iter().find(|b| b.grant == grant) else {
                    continue;
                };
                // A retained input projection alone cannot prove a new frame landed.
                let generation = binding.candidate_generation;
                if let Some(epoch) =
                    runtime.shell_content_presentation_epoch(head.output, grant, generation)
                {
                    // A stale match leaves the newer submission in custody.
                    if candidates
                        .presented(binding.output, generation, epoch, 1, 1)
                        .is_ok()
                    {
                        settled = true;
                        crate::session_println!(
                            "sophia_shell_component schema=1 status=retired_presentation connection_epoch={} content_grant_epoch={} output={} output_generation={} presented_generation={generation}",
                            grant.connection_epoch,
                            grant.content_grant_epoch,
                            binding.output.id,
                            binding.output.generation,
                        );
                    }
                }
            }
        }
        if settled {
            self.connections.collect();
        }
    }
    pub fn finish_after_backend_drop<B>(
        &mut self,
        backend: B,
    ) -> Result<(usize, ContentEpochAccounting), B> {
        if self.slots.iter().any(ProcessSlot::retained) {
            return Err(backend);
        }
        self.connections.finish_after_backend_drop(backend)
    }
    pub fn accounting(&self) -> ContentEpochAccounting {
        self.connections.accounting()
    }

    #[cfg(all(test, feature = "experimental-native-frame-transaction"))]
    pub(crate) fn wire_turn_count(&self, key: ComponentConnectionKey) -> u64 {
        self.connections.wire_turn_count(key)
    }
    pub fn collect(&mut self) -> ContentEpochAccounting {
        self.connections.collect()
    }
    pub fn phase(
        &self,
        key: ComponentConnectionKey,
    ) -> Result<ComponentConnectionPhase, ComponentConnectionError> {
        self.connections.phase(key)
    }
    pub fn process_retained(&self, key: ComponentConnectionKey) -> bool {
        self.slots
            .get(key.slot)
            .is_some_and(|s| s.key == Some(key) && s.retained())
    }
}
