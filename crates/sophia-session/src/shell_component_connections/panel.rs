//! Single-use connection binding for the private, disposable panel pilot.
//! No command from a shell selects this path. The ordinary replacement gets
//! a new grant and returns through the unmodified image negotiation.
use super::*;
#[cfg(all(
    target_os = "linux",
    target_arch = "x86_64",
    feature = "native-pixel-pull"
))]
use crate::launch_authentication::startup::preparation::{NativePull, PullProfile};
#[cfg(all(
    test,
    target_os = "linux",
    target_arch = "x86_64",
    not(feature = "native-pixel-pull"),
    feature = "experimental-resident-transfer",
    feature = "experimental-native-frame-transaction"
))]
use sophia_runtime::private_transfer::PullPanel as NativePull;
use sophia_runtime::{PanelFault, private_transfer::Step};
#[cfg(target_os = "linux")]
use sophia_runtime::{image_budget::ImageBudget, private_transfer::PanelBudget};
use std::sync::mpsc::Receiver;
use std::time::Instant;

// Disposable policy. One component can use the prototype's 16 allocation
// slots. At two destinations each, 32 targets would fill a 64-place return
// queue. Byte, lock and actual return-place checks remain independent.
#[cfg(target_os = "linux")]
pub(super) const COMPONENT_SOURCES: u64 = 16;
#[cfg(target_os = "linux")]
pub(super) const ALL_SOURCES: u64 = 32;

// The private receiver counts both destinations and one queue allowance.
// This bounds our reservations, not kernel memory. The ordinary resource
// store still enforces its own resident and retiring limits.
#[cfg(target_os = "linux")]
pub(super) struct Accounts {
    pub(super) bytes: ImageBudget,
    pub(super) sources: ImageBudget,
}

#[cfg(target_os = "linux")]
impl Accounts {
    pub(super) fn new() -> Self {
        Self {
            bytes: ImageBudget::new(64 * MIB),
            sources: ImageBudget::new(ALL_SOURCES),
        }
    }

    pub(super) fn for_slot(&self) -> PanelBudget {
        PanelBudget {
            bytes: self.bytes.clone(),
            sources: self.sources.within(COMPONENT_SOURCES),
        }
    }

    // The worker and its failure belong to the entire pool. A reader
    // from an earlier grant can be the last one to release its bytes.
    #[cfg(feature = "experimental-resident-transfer")]
    pub(super) fn report(&self) {
        if let Some(reason) = self.bytes.take_disposal_fault() {
            crate::session_eprintln!(
                "sophia_panel_disposal schema=1 status=disabled cause={reason}"
            );
        }
    }
}

#[cfg(all(target_os = "linux", feature = "experimental-resident-transfer"))]
impl Drop for Accounts {
    fn drop(&mut self) {
        self.report();
    }
}

#[cfg(all(target_os = "linux", feature = "experimental-resident-transfer"))]
fn registration_detail(result: Result<(), sophia_runtime::private_transfer::Failure>) -> String {
    if let Err(sophia_runtime::private_transfer::Failure::Registration { stage, errno }) = result {
        let code = errno.map_or_else(|| "none".to_owned(), |n| n.to_string());
        return format!(" pin_stage={stage} pin_errno={code}");
    }
    String::new()
}

#[derive(Default)]
pub(super) struct Trial {
    #[cfg(all(
        any(test, feature = "native-pixel-pull"),
        target_os = "linux",
        target_arch = "x86_64",
        feature = "experimental-resident-transfer",
        feature = "experimental-native-frame-transaction"
    ))]
    pub(super) pull: Option<NativePull>,
    #[cfg(all(
        any(test, feature = "native-pixel-pull"),
        feature = "experimental-native-frame-transaction"
    ))]
    pub(super) retained: bool,
    cause: Option<&'static str>,
    // Fallback only. A transfer failure or an earlier setup receipt
    // collected by close wins over the reason for pausing presentation.
    pause: Option<&'static str>,
    reports: Option<Receiver<PanelFault>>,
    request: Option<(u64, u64, Instant)>,
    #[cfg(all(
        feature = "native-pixel-popout",
        target_os = "linux",
        target_arch = "x86_64"
    ))]
    popout: Option<(u64, u64, u32, u32)>,
    #[cfg(all(target_os = "linux", feature = "experimental-resident-transfer"))]
    setup: Option<sophia_runtime::private_transfer::PanelSetup>,
}

#[cfg(all(target_os = "linux", feature = "experimental-resident-transfer"))]
impl Trial {
    /// Setup can fail inside the allocation request, before the next
    /// transfer turn. Consume the receipt there or on disconnect, once.
    pub(super) fn observe_backing(&mut self, key: ComponentConnectionKey) {
        let Some(r) = self.setup.as_ref().and_then(|s| s.result()) else {
            return;
        };
        self.setup = None;
        let status = match r.result {
            Ok(()) => "locked",
            Err(sophia_runtime::private_transfer::Failure::Budget) => "budget",
            Err(sophia_runtime::private_transfer::Failure::Unbacked) => "unbacked",
            Err(sophia_runtime::private_transfer::Failure::Registration { .. }) => "registration",
            Err(_) => "refused",
        };
        if r.result.is_err() {
            self.cause.get_or_insert(status);
        }
        let detail = registration_detail(r.result);
        crate::session_eprintln!(
            "sophia_panel_storage schema=1 status={status} epoch={} images={} extent={} required={} queue={} charged={}{detail}",
            key.grant.connection_epoch,
            r.images,
            r.extent,
            r.required,
            r.queue,
            r.charged
        );
    }
}

impl ShellComponentConnections {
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
        let bar = self
            .connections
            .get_mut(slot)
            .filter(|c| c.role == ShellComponentRole::Bar && c.id == selected.id)
            .ok_or(ComponentConnectionError::InvalidSelection)?;
        if bar
            .attempt
            .is_some_and(|(_, phase)| phase != ComponentConnectionPhase::Revoked)
        {
            return Err(ComponentConnectionError::Busy);
        }
        if selected.role != ShellComponentRole::Bar
            || selected.gpu != sophia_config::ShellGpuMode::Denied
            || selected.transport != bar.wire
            || self.shell_r20.is_some()
            || bar.output_bar.is_some() == selected.each_output
            || (selected.each_output && selected.preferred_output.is_some())
        {
            return Err(ComponentConnectionError::InvalidSelection);
        }
        bar.output_bar =
            selected
                .each_output
                .then_some(sophia_runtime::ContentPointerPermissions {
                    hover: selected.pointer.hover,
                    press: selected.pointer.press,
                    drag: selected.pointer.drag,
                });
        Ok(())
    }

    #[cfg(all(
        target_os = "linux",
        target_arch = "x86_64",
        feature = "native-pixel-pull"
    ))]
    pub(crate) fn pull_profile(
        &self,
        slot: usize,
    ) -> Result<PullProfile, ComponentConnectionError> {
        let connection = self
            .connections
            .get(slot)
            .ok_or(ComponentConnectionError::UnknownComponent)?;
        match connection.role {
            #[cfg(feature = "experimental-output-bindings")]
            ShellComponentRole::Bar if connection.output_bar.is_some() => {
                Ok(PullProfile::EachOutput)
            }
            ShellComponentRole::Bar if cfg!(feature = "native-pixel-popout") => {
                Ok(PullProfile::BarWithPopout)
            }
            ShellComponentRole::Bar | ShellComponentRole::ApplicationLauncher => {
                Ok(PullProfile::Single)
            }
            _ => Err(ComponentConnectionError::InvalidSelection),
        }
    }

    /// A reserved endpoint belongs to one component, including across retries.
    #[cfg(all(
        any(test, feature = "experimental-linux-shell"),
        feature = "native-pixel-pull",
        target_os = "linux",
        target_arch = "x86_64"
    ))]
    pub(crate) fn reserved_shell_socket(
        &self,
        key: ComponentConnectionKey,
        selected: &sophia_config::ShellComponentConfig,
    ) -> Result<&ReservedSocket, ComponentConnectionError> {
        self.require_phase(key, ComponentConnectionPhase::Reserved)?;
        let connection = &self.connections[key.slot];
        if connection.id != selected.id
            || connection.role != selected.role
            || connection.wire != selected.transport
        {
            return Err(ComponentConnectionError::InvalidSelection);
        }
        #[cfg(feature = "experimental-output-bindings")]
        if connection.output_bar.is_some() != selected.each_output {
            return Err(ComponentConnectionError::InvalidSelection);
        }
        connection
            .pull_socket
            .as_ref()
            .ok_or(ComponentConnectionError::InvalidSelection)?
            .checked(connection.transport.socket_path())
            .map_err(|_| ComponentConnectionError::InvalidSelection)
    }

    #[cfg(all(
        target_os = "linux",
        target_arch = "x86_64",
        feature = "native-pixel-pull"
    ))]
    pub(crate) fn prepare_native_pull(&mut self, slot: usize) -> Result<(), String> {
        let c = self.connections.get_mut(slot).ok_or("unknown component")?;
        if !matches!(
            c.role,
            ShellComponentRole::Bar | ShellComponentRole::ApplicationLauncher
        ) {
            return Err("unsupported native pixel role".into());
        }
        c.transport
            .prepare_panel_listener()
            .map_err(|e| e.to_string())?;
        // Record only the byte-only listener. The ordinary shell listener
        // stays open for a future attempt and must never enter this request.
        #[cfg(all(
            any(test, feature = "experimental-linux-shell"),
            feature = "native-pixel-pull",
            target_os = "linux",
            target_arch = "x86_64"
        ))]
        {
            let socket = ReservedSocket::shell(c.transport.socket_path()).map_err(|error| {
                c.transport.cancel_panel_listener();
                error.to_string()
            })?;
            c.pull_socket = Some(socket);
        }
        Ok(())
    }

    #[cfg(all(
        target_os = "linux",
        target_arch = "x86_64",
        feature = "native-pixel-pull"
    ))]
    pub(crate) fn native_pull_plan(
        &self,
        key: ComponentConnectionKey,
    ) -> Result<
        (
            sophia_runtime::private_transfer::Grant,
            sophia_runtime::private_transfer::PanelBudget,
            PullProfile,
        ),
        String,
    > {
        use sophia_runtime::private_transfer::{Grant, Pull, Receiver, Scope, Target};
        self.require_phase(key, ComponentConnectionPhase::Reserved)
            .map_err(|e| e.to_string())?;
        let connection = &self.connections[key.slot];
        // Every source on this connection is reserved before exec. Its later
        // allocations must fit the same bound in both axes and bytes.
        let capacity = 4 << 20;
        let axes = (3840, 2160);
        #[cfg(feature = "experimental-output-bindings")]
        let axes = if connection.output_bar.is_some() {
            // A wide, shallow bar can fit the byte limit even on a 5K head.
            let limits = connection
                .limits
                .as_ref()
                .filter(|limits| limits.grant == key.grant)
                .ok_or("missing output bar limits")?;
            (
                i32::try_from(limits.max_width_px).map_err(|_| "invalid bar width")?,
                i32::try_from(limits.max_height_px).map_err(|_| "invalid bar height")?,
            )
        } else {
            axes
        };
        let grant = Grant {
            scope: Scope {
                connection: key.grant.connection_epoch,
                grant: key.grant.content_grant_epoch,
                channel: key.grant.content_grant_epoch,
                target: Target::Component(sophia_protocol::SurfaceId::new(0, 1)),
            },
            max_width: axes.0,
            max_height: axes.1,
            capacity,
            queue_bytes: Receiver::<Pull>::source_charge(capacity)
                .map_err(|e| format!("source size: {e:?}"))?,
        };
        let profile = self.pull_profile(key.slot).map_err(|e| e.to_string())?;
        Ok((grant, connection.panel_budget.clone(), profile))
    }

    #[cfg(all(
        target_os = "linux",
        target_arch = "x86_64",
        feature = "native-pixel-pull"
    ))]
    pub(crate) fn bind_native_pull(
        &mut self,
        key: ComponentConnectionKey,
        pull: NativePull,
    ) -> Result<(), String> {
        self.require_phase(key, ComponentConnectionPhase::Reserved)
            .map_err(|e| e.to_string())?;
        let c = &mut self.connections[key.slot];
        let retained = match c.role {
            ShellComponentRole::Bar => true,
            ShellComponentRole::ApplicationLauncher => false,
            _ => return Err("unsupported native pixel role".into()),
        };
        if c.images.is_some() || c.trial.is_some() {
            return Err("shell already has an image path".into());
        }
        #[cfg(feature = "experimental-output-bindings")]
        if c.output_bar.is_some() != pull.each_output() {
            return Err("shell source set does not match its selection".into());
        }
        c.trial = Some(Trial {
            pull: Some(pull),
            retained,
            ..Trial::default()
        });
        Ok(())
    }

    pub(crate) fn check_trial_profile(&self, slot: usize) -> Result<(), &'static str> {
        // No host qualifies yet. Even a build with all experimental
        // features must refuse before creating a listener or launching a bar.
        if !cfg!(test) {
            return Err("unqualified_session_transfer");
        }
        let c = self.connections.get(slot).ok_or("unknown_component")?;
        #[cfg(all(
            feature = "experimental-panel-loan",
            target_os = "linux",
            target_pointer_width = "64",
            target_has_atomic = "64"
        ))]
        if c.sheet != sheet::Sheet::Ordinary {
            return Err("sheet_listener");
        }
        if c.role != ShellComponentRole::Bar {
            return Err("not_bar");
        }
        // In a default build the frame options describe the *next*
        // ordinary connection. The exact private grant takes the earlier
        // return in negotiation and never inherits these capabilities.
        if self.frame_transactions && !cfg!(feature = "experimental-panel-default") {
            return Err("frame_transactions");
        }
        Ok(())
    }

    #[cfg(feature = "experimental-resident-transfer")]
    pub(crate) fn prepare_panel_listener(&mut self, slot: usize) -> Result<(), &'static str> {
        self.check_trial_profile(slot)?;
        self.connections[slot]
            .transport
            .prepare_panel_listener()
            .map_err(|_| "descriptor_policy")
    }

    #[cfg(feature = "experimental-resident-transfer")]
    pub(crate) fn cancel_panel_listener(&mut self, slot: usize) {
        #[cfg(all(
            feature = "experimental-panel-loan",
            target_os = "linux",
            target_pointer_width = "64",
            target_has_atomic = "64"
        ))]
        if self.connections[slot].sheet != sheet::Sheet::Ordinary {
            return;
        }
        self.connections[slot].transport.cancel_panel_listener();
        #[cfg(all(
            any(test, feature = "experimental-linux-shell"),
            feature = "native-pixel-pull",
            target_os = "linux",
            target_arch = "x86_64"
        ))]
        {
            self.connections[slot].pull_socket = None;
        }
    }

    pub(crate) fn select_trial(
        &mut self,
        key: ComponentConnectionKey,
    ) -> Result<(), ComponentConnectionError> {
        self.require_phase(key, ComponentConnectionPhase::Reserved)?;
        self.check_trial_profile(key.slot)
            .map_err(|_| ComponentConnectionError::InvalidSelection)?;
        let c = &mut self.connections[key.slot];
        if c.images.is_some() || c.trial.is_some() {
            return Err(ComponentConnectionError::InvalidSelection);
        }
        c.trial = Some(Trial::default());
        Ok(())
    }

    // Only the authenticated attempt's published output facts count.
    pub(crate) fn trial_facts(
        &self,
        key: ComponentConnectionKey,
    ) -> Option<(u64, &[sophia_protocol::ContentOutputFactsEntry])> {
        self.phase(key).ok()?;
        self.connections[key.slot].trial.as_ref()?;
        let store = self.epochs.allocations(key.grant)?;
        Some((store.facts_generation(), store.outputs()))
    }

    pub(crate) fn note_trial_pause(&mut self, key: ComponentConnectionKey, reason: &'static str) {
        if reason == "topology_rebuild"
            && matches!(self.phase(key), Ok(phase) if phase != ComponentConnectionPhase::Revoked)
            && let Some(trial) = self.connections[key.slot].trial.as_mut()
        {
            trial.pause.get_or_insert("outputs_changed");
        }
    }

    pub(crate) fn trial_cause(&self, key: ComponentConnectionKey) -> Option<&'static str> {
        let connection = self.connections.get(key.slot)?;
        if let Some((grant, cause)) = connection.ended_trial
            && grant == key.grant
        {
            return Some(cause);
        }
        self.phase(key).ok()?;
        connection.trial.as_ref()?.cause
    }
}

impl Trial {
    fn observe_stop(&mut self, stop: sophia_runtime::PanelStop) -> &'static str {
        let mut reason = stop.label();
        if let Some(fault) = self.reports.as_ref().and_then(|r| r.try_recv().ok()) {
            use sophia_runtime::private_transfer::Failure::*;
            reason = match fault.cause {
                Invalid => "invalid",
                Budget => "budget",
                Unbacked => "unbacked",
                #[cfg(all(
                    any(
                        feature = "experimental-resident-transfer",
                        feature = "experimental-panel-loan"
                    ),
                    target_os = "linux"
                ))]
                Registration { .. } => "registration",
                Busy => "busy",
                Stale => "stale",
                Closed => "closed",
                Deadline => "deadline",
                Interrupted => "interrupted",
                Incomplete => "incomplete",
                WrongTransfer => "wrong_transfer",
                Format => "format",
                Link => "link",
            };
        }
        self.cause.get_or_insert(reason);
        reason
    }

    pub(super) fn end_reason(&self) -> Option<&'static str> {
        self.cause.or(self.pause)
    }
}

impl Connection {
    /// Bind only after the protected hello. Facts and allocations
    /// follow. No publication or legacy image listener precedes this.
    pub(super) fn arm_trial(
        &mut self,
        key: ComponentConnectionKey,
    ) -> Result<(), ShellTransportError> {
        let Some(trial) = self.trial.as_mut() else {
            return Ok(());
        };
        #[cfg(not(target_os = "linux"))]
        {
            let _ = key;
            trial.cause = Some("unsupported");
            Err(ShellTransportError::UnsupportedRevision)
        }
        #[cfg(target_os = "linux")]
        {
            let (tx, rx) = std::sync::mpsc::sync_channel(1);
            let budget = self.panel_budget.clone();
            #[cfg(all(
                any(test, feature = "native-pixel-pull"),
                target_os = "linux",
                target_arch = "x86_64",
                feature = "experimental-resident-transfer",
                feature = "experimental-native-frame-transaction"
            ))]
            if let Some(pull) = trial.pull.take() {
                #[cfg(feature = "native-pixel-pull")]
                match pull {
                    NativePull::Single(panel) => {
                        self.transport.arm_panel_pull(budget, tx, *panel)?
                    }
                    #[cfg(feature = "experimental-output-bindings")]
                    NativePull::Outputs(panels) => {
                        self.transport.arm_output_pull(budget, tx, *panels)?
                    }
                }
                #[cfg(not(feature = "native-pixel-pull"))]
                self.transport.arm_panel_pull(budget, tx, pull)?;
                trial.reports = Some(rx);
                return Ok(());
            }
            #[cfg(not(feature = "experimental-resident-transfer"))]
            let armed = self.transport.arm_panel_stream(budget, tx);
            #[cfg(feature = "experimental-resident-transfer")]
            let armed = {
                let limit = rustix::process::getrlimit(rustix::process::Resource::Memlock);
                #[cfg(feature = "experimental-panel-default")]
                let short = false;
                #[cfg(not(feature = "experimental-panel-default"))]
                let short = std::env::var("SOPHIA_T533_REHEARSAL").as_deref() == Ok("short");
                crate::session_eprintln!(
                    "sophia_panel_storage schema=1 status=arming epoch={} pid={} soft={} hard={} short={}",
                    key.grant.connection_epoch,
                    std::process::id(),
                    limit.current.unwrap_or(u64::MAX),
                    limit.maximum.unwrap_or(u64::MAX),
                    u8::from(short)
                );
                self.transport
                    .arm_resident_panel_stream(budget, tx, short)
                    .map(|setup| trial.setup = Some(setup))
            };
            if let Err(error) = armed {
                trial.cause = Some("listener");
                return Err(error);
            }
            trial.reports = Some(rx);
            crate::session_eprintln!(
                "sophia_panel_trial schema=1 status=listener slot={} connection_epoch={} revision=18",
                key.slot,
                key.grant.connection_epoch
            );
            Ok(())
        }
    }

    pub(super) fn trial_turn(
        &mut self,
        key: ComponentConnectionKey,
        epochs: &mut ContentEpochRegistry,
    ) -> Result<(), ShellTransportError> {
        let Some(_trial) = self.trial.as_mut() else {
            return Ok(());
        };
        let now = Instant::now();
        #[cfg(all(target_os = "linux", feature = "experimental-resident-transfer"))]
        _trial.observe_backing(key);
        #[cfg(all(target_os = "linux", feature = "native-pixel-pull"))]
        let critical = {
            use crate::namespace_launch::pressure::{self, Role};
            pressure::stop_new_reads(Role::Shell)
        };
        #[cfg(not(all(target_os = "linux", feature = "native-pixel-pull")))]
        let critical = false;
        #[cfg(all(
            feature = "native-pixel-popout",
            target_os = "linux",
            target_arch = "x86_64"
        ))]
        {
            let current = self.transport.panel_popout().map(|c| {
                (
                    c.allocation.id,
                    c.allocation.generation,
                    c.pixel.width,
                    c.pixel.height,
                )
            });
            if current != _trial.popout {
                for (status, site) in [("withdrawn", _trial.popout), ("bound", current)] {
                    if let Some((allocation, generation, width, height)) = site {
                        crate::session_eprintln!(
                            "sophia_panel_popout schema=1 status={status} connection_epoch={} allocation={allocation} generation={generation} width={width} height={height}",
                            key.grant.connection_epoch
                        );
                    }
                }
                _trial.popout = current;
            }
        }
        let step = self
            .transport
            .connection(epochs)
            .service_panel_under_pressure(now, content_now_msec(), critical);
        self.observe_trial_step(key, now, step)
    }

    fn observe_trial_step(
        &mut self,
        key: ComponentConnectionKey,
        now: Instant,
        step: Result<Option<Step>, sophia_runtime::PanelStop>,
    ) -> Result<(), ShellTransportError> {
        let trial = self
            .trial
            .as_mut()
            .ok_or(ShellTransportError::WrongContentGrant)?;
        match step {
            // Runtime tracks both loans independently. An aggregate step
            // has no single request number or issue time.
            #[cfg(all(
                feature = "experimental-output-bindings",
                target_os = "linux",
                target_arch = "x86_64"
            ))]
            Ok(_) if self.output_bar.is_some() => {}
            Ok(Some(Step::Progress)) if trial.request.is_none() => {
                // Access to this identity means a matched protected stream
                // and the actual registry were both checked before issue.
                let (number, output, pid) = self
                    .transport
                    .panel_request()
                    .ok_or(ShellTransportError::WrongContentGrant)?;
                trial.request = Some((number, output, now));
                #[cfg(all(
                    feature = "native-pixel-popout",
                    target_os = "linux",
                    target_arch = "x86_64"
                ))]
                if let Some([allocation, generation]) = self.transport.paired_request() {
                    crate::session_eprintln!(
                        "sophia_panel_trial schema=1 status=request connection_epoch={} number={number} output={output} matched_pid={pid} allocation={allocation} generation={generation}",
                        key.grant.connection_epoch
                    );
                    return Ok(());
                }
                crate::session_eprintln!(
                    "sophia_panel_trial schema=1 status=request connection_epoch={} number={number} output={output} matched_pid={pid}",
                    key.grant.connection_epoch
                );
            }
            #[cfg(all(
                feature = "native-pixel-pull",
                target_os = "linux",
                target_arch = "x86_64"
            ))]
            Ok(None) if trial.request.is_some() && self.transport.panel_request().is_none() => {
                // A dismissed launcher completed an issued read. The
                // receiver discarded it, so there is no accepted frame.
                trial.request = None;
            }
            Ok(Some(Step::Complete)) => {
                let (number, output, start) = trial
                    .request
                    .take()
                    .ok_or(ShellTransportError::WrongContentGrant)?;
                crate::session_eprintln!(
                    "sophia_panel_trial schema=1 status=accepted connection_epoch={} number={number} output={output} request_us={}",
                    key.grant.connection_epoch,
                    start.elapsed().as_micros()
                );
            }
            Ok(_) => {}
            Err(stop) => {
                let reason = trial.observe_stop(stop);
                return Err(ShellTransportError::Io(reason.into()));
            }
        }
        Ok(())
    }
}

#[path = "../../tests/support/private_panel_link.rs"]
pub(crate) mod tests;
