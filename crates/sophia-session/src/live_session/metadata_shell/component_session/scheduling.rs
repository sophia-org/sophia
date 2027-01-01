//! Bounded launch selection, separate from bounded process/negotiation polling.
use super::super::component_launch::ComponentProgram;
use super::*;
use std::time::{Duration, Instant};

/// The consecutive failure count at which the retry first spaces out. One
/// failure keeps the base interval, because a single transient loss should
/// recover at once rather than be punished.
const BACKOFF_BEGINS_AFTER: u32 = 2;
/// How long a capture slot waits for its endpoint before negotiating
/// without DMA-BUF. Endpoint installation is one bounded native round trip.
#[cfg(feature = "experimental-shell-capture")]
const CAPTURE_LAUNCH_WAIT: Duration = Duration::from_secs(2);
/// The base retry interval, and the ceiling the spacing grows to.
const RETRY_BASE: Duration = Duration::from_secs(1);
const RETRY_CEILING: Duration = Duration::from_secs(60);
/// A process that served this long before failing was not looping: its
/// failure starts the count afresh instead of adding to one that ended
/// before it came up. The ceiling is the natural bound, since a loop paced
/// at the ceiling fails at least this often.
const HEALTHY_TENURE: Duration = RETRY_CEILING;

/// Space a slot's retry by its consecutive failures: one second, then
/// doubling to a minute, and staying there.
///
/// The spacing never becomes infinite. A component that cannot start because
/// of a condition that later clears -- a device that appears late, an endpoint
/// still held by a retiring peer -- must still be able to come up without the
/// session being restarted, so this bounds the rate rather than the attempts.
fn retry_delay(attempts: u32) -> Duration {
    if attempts <= 1 {
        return RETRY_BASE;
    }
    RETRY_BASE
        .checked_mul(1_u32 << (attempts - 1).min(6))
        .unwrap_or(RETRY_CEILING)
        .min(RETRY_CEILING)
}

impl ShellComponentSession {
    #[cfg(all(
        feature = "experimental-linux-shell",
        target_os = "linux",
        target_arch = "x86_64"
    ))]
    pub(in crate::live_session) fn select_direct_shell(&mut self) {
        self.direct_shell = true;
    }

    /// Project the selected plan for a private comparison before startup.
    /// No caller-provided executable, endpoint or service grant.
    #[cfg(all(
        test,
        feature = "native-pixel-pull",
        target_os = "linux",
        target_arch = "x86_64"
    ))]
    fn linux_request(
        &self,
        key: ComponentConnectionKey,
    ) -> Result<super::super::component_launch::linux::ShellRequest<'_>> {
        if !self.available || self.stopping || self.revoked.len() != 0 {
            return Err("component presentation unavailable or cleanup retained".into());
        }
        let plan = self
            .plans
            .get(key.slot)
            .ok_or("unknown component selection")?;
        plan.linux_request(&self.processes, key, self.policy)
    }

    pub fn start(&mut self, slot: usize) -> Result<ComponentConnectionKey> {
        if !self.available || self.stopping || self.revoked.len() != 0 {
            return Err("component presentation unavailable or cleanup retained".into());
        }
        #[cfg(feature = "experimental-panel-transfer")]
        if self.pilot_blocked(slot) {
            return Err("panel rehearsal exhausted".into());
        }
        let previous = self.processes.attempt(slot);
        if let Some(key) = previous
            && (self.processes.phase(key)? != ComponentConnectionPhase::Revoked
                || self.processes.process_retained(key))
        {
            return Err("component attempt still owned".into());
        }
        let plan = self.plans.get(slot).ok_or("unknown component selection")?;
        if !plan.gpu.available() {
            return Err("direct shell GPU access has no admitted render device".into());
        }
        #[cfg(all(
            feature = "experimental-linux-shell",
            target_os = "linux",
            target_arch = "x86_64"
        ))]
        if self.direct_shell {
            if self.pilot.is_some() {
                return Err("a direct shell cannot substitute a rehearsal program".into());
            }
            let result = self.processes.start_linux_shell(slot, plan, self.policy);
            if let Ok(key) = result {
                self.launch_evidence[slot] = Some((key, None));
            }
            return self.finish_start(slot, previous, result);
        }
        #[cfg(feature = "experimental-panel-transfer")]
        let program = self
            .pilot
            .as_mut()
            .and_then(|p| p.take_program(slot, &plan.selection().executable));
        #[cfg(feature = "experimental-panel-transfer")]
        let trial = program.is_some();
        #[cfg(feature = "experimental-panel-transfer")]
        if trial && let Err(reason) = self.processes.check_trial_launch(slot) {
            if let Some(pilot) = &mut self.pilot {
                pilot.fail(reason);
            }
            return Err(reason.into());
        }
        #[cfg(not(feature = "experimental-panel-transfer"))]
        let program = None::<std::path::PathBuf>;
        let program = program.as_deref().map(ComponentProgram::Serve);
        #[cfg(all(
            feature = "experimental-panel-loan",
            target_os = "linux",
            target_pointer_width = "64",
            target_has_atomic = "64"
        ))]
        let (sibling, sheet) = self.sheet_start.take(slot).unzip();
        #[cfg(all(
            feature = "experimental-panel-loan",
            target_os = "linux",
            target_pointer_width = "64",
            target_has_atomic = "64"
        ))]
        let program = sibling.as_deref().map(ComponentProgram::Sheet).or(program);
        let prepare = |key: ComponentConnectionKey, socket: &Path| {
            let prepared = match program {
                Some(selected) => plan.prepare_program(key, socket, selected),
                None => plan.prepare(key, socket),
            };
            let (spec, evidence) = prepared.map_err(|e| e.to_string())?;
            self.launch_evidence[slot] = Some((key, evidence));
            Ok(spec)
        };
        #[cfg(all(
            feature = "experimental-panel-loan",
            target_os = "linux",
            target_pointer_width = "64",
            target_has_atomic = "64"
        ))]
        let result = if let Some(output) = sheet {
            let result = self.processes.start_panel_sheet(slot, prepare, self.policy);
            self.sheet_start
                .started(slot, output, result.as_ref().ok().copied());
            result
        } else {
            self.processes.start(slot, prepare, self.policy)
        };
        #[cfg(not(all(
            feature = "experimental-panel-loan",
            target_os = "linux",
            target_pointer_width = "64",
            target_has_atomic = "64"
        )))]
        let result = self.processes.start(slot, prepare, self.policy);
        #[cfg(feature = "experimental-panel-transfer")]
        let result = if trial {
            result.and_then(|key| self.processes.select_trial(key))
        } else {
            result
        };
        #[cfg(feature = "experimental-resident-transfer")]
        if trial && result.is_err() {
            self.processes.cancel_panel_listener(slot);
        }
        #[cfg(feature = "experimental-panel-transfer")]
        if let Some(pilot) = &mut self.pilot {
            pilot.started(slot, result.as_ref().ok().copied(), Instant::now());
        }
        self.finish_start(slot, previous, result)
    }

    fn finish_start(
        &mut self,
        slot: usize,
        previous: Option<ComponentConnectionKey>,
        result: std::result::Result<ComponentConnectionKey, String>,
    ) -> Result<ComponentConnectionKey> {
        match result {
            Ok(key) => Ok(key),
            Err(error) => {
                // A refused reservation leaves the already settled predecessor in the slot.
                if let Some(key) = self.processes.attempt(slot)
                    && Some(key) != previous
                {
                    self.revoked.record(key.grant)?;
                }
                Err(error.into())
            }
        }
    }

    /// A launcher awaiting its first connection or a restart is still selected.
    pub(in crate::live_session) fn has_launcher(&self) -> bool {
        self.plans
            .iter()
            .any(|plan| plan.selection().role == ShellComponentRole::ApplicationLauncher)
    }

    pub fn connected_roles(
        &self,
    ) -> [Option<(ComponentConnectionKey, ShellComponentRole)>; MAX_SHELL_COMPONENTS] {
        std::array::from_fn(|slot| {
            if !self.available || self.stopping {
                return None;
            }
            let ready = self.ready[slot].as_ref()?;
            (self.processes.phase(ready.key).ok() == Some(ComponentConnectionPhase::Connected))
                .then(|| (ready.key, self.plans[slot].selection().role))
        })
    }

    /// Retire only attempts whose direct grant changed. A missing device
    /// suspends launches without counting a failure against the slot.
    pub(crate) fn observe_gpu_device(
        &mut self,
        device: Option<&LiveRenderDeviceIdentitySnapshot>,
    ) -> Result<()> {
        for slot in 0..self.plans.len() {
            if !self.plans[slot].gpu.replace_device(device) {
                continue;
            }
            if let Some(key) = self.processes.attempt(slot)
                && self.processes.phase(key)? != ComponentConnectionPhase::Revoked
            {
                self.stop(key)?;
                crate::session_println!(
                    "sophia_shell_component schema=1 status=gpu_grant_revoked slot={slot} connection_epoch={} content_grant_epoch={}",
                    key.grant.connection_epoch,
                    key.grant.content_grant_epoch,
                );
            }
            #[cfg(feature = "experimental-shell-capture")]
            {
                self.capture_wait[slot] = None;
                self.processes
                    .grant_capture_device(slot, self.plans[slot].gpu.capture_device())?;
            }
        }
        Ok(())
    }

    /// At most one launch attempt per visit, alternating the first selection.
    /// The caller polls/reaps and settles exact runtime claims before this call.
    /// A denied or not-yet-prepared role does not block its neighbor.
    pub fn start_next(
        &mut self,
        now: Instant,
        mut role_ready: impl FnMut(ShellComponentRole) -> bool,
    ) -> Result<Option<ComponentConnectionKey>> {
        // Clear before selecting. A failure raised before any slot is chosen
        // must not be attributed to the previous visit's selection, and the
        // backoff transition belongs to the visit that caused it.
        self.last_start_slot = None;
        self.entered_backoff = None;
        if self.last_schedule.is_some_and(|last| now < last) {
            return Err("component scheduler clock regressed".into());
        }
        self.last_schedule = Some(now);
        #[cfg(all(
            target_os = "linux",
            target_arch = "x86_64",
            feature = "native-pixel-pull"
        ))]
        if self.processes.pressure_suspended() {
            // A suspended launch is neither an attempt nor a backoff failure.
            return Ok(None);
        }
        if !self.available || self.stopping || self.revoked.len() != 0 {
            return Ok(None);
        }
        #[cfg(feature = "experimental-panel-transfer")]
        {
            self.service_pilot(now)?;
            if self.revoked.len() != 0 {
                return Ok(None);
            }
        }
        let count = self.plans.len();
        for offset in 0..count {
            let slot = (self.start_cursor + offset) % count;
            #[cfg(all(
                feature = "experimental-output-bindings",
                target_os = "linux",
                target_arch = "x86_64"
            ))]
            if self.processes.output_launch_suspended(slot) {
                continue;
            }
            #[cfg(feature = "experimental-panel-transfer")]
            if self.pilot_blocked(slot) {
                continue;
            }
            if !self.plans[slot].gpu.available()
                || !role_ready(self.plans[slot].selection().role)
                || self.retry_at[slot].is_some_and(|deadline| now < deadline)
            {
                continue;
            }
            // Bounded launch wait: a capture slot negotiates once its endpoint
            // is live, or after the wait without DMA-BUF (a client requiring
            // it is then refused at negotiation, never silently downgraded).
            #[cfg(feature = "experimental-shell-capture")]
            if self.processes.capture_launch_ready(slot) {
                self.capture_wait[slot] = None;
            } else if now < *self.capture_wait[slot].get_or_insert(now) + CAPTURE_LAUNCH_WAIT {
                continue;
            }
            if let Some(key) = self.processes.attempt(slot)
                && (self.processes.phase(key)? != ComponentConnectionPhase::Revoked
                    || self.processes.process_retained(key))
            {
                continue;
            }
            self.start_cursor = (slot + 1) % count;
            // Record the selection before attempting it. `start` reports a
            // failure that does not name the slot, and the caller has no other
            // way to attribute the retained record.
            self.last_start_slot = Some(slot);
            let outcome = self.start(slot);
            // A start that succeeds does not clear the count: a component
            // that comes up and fails in service within its tenure is still
            // looping, and the next failure must be spaced as the one before.
            // Only serving through a healthy tenure clears it.
            let failures = match outcome {
                Ok(_) => {
                    self.started_at[slot] = Some(now);
                    0
                }
                Err(_) => {
                    let failures = self.count_failure(slot, now);
                    if failures == BACKOFF_BEGINS_AFTER {
                        self.entered_backoff = Some(slot);
                    }
                    failures
                }
            };
            self.retry_at[slot] = Some(
                now.checked_add(retry_delay(failures))
                    .ok_or("component retry deadline overflow")?,
            );
            return outcome.map(Some);
        }
        Ok(None)
    }

    /// Count a service failure against the slot's retry spacing, after the
    /// caller has stopped the component. Returns whether this failure is the
    /// one at which the spacing first widens, so the caller can record the
    /// transition once, as it does for a refused start.
    pub fn record_service_failure(&mut self, slot: usize, now: Instant) -> Result<bool> {
        if slot >= self.plans.len() {
            return Err("unknown component selection".into());
        }
        let failures = self.count_failure(slot, now);
        self.retry_at[slot] = Some(
            now.checked_add(retry_delay(failures))
                .ok_or("component retry deadline overflow")?,
        );
        Ok(failures == BACKOFF_BEGINS_AFTER)
    }

    /// One more consecutive failure for the slot, unless its process had
    /// served a healthy tenure, in which case this is the first of a new run.
    fn count_failure(&mut self, slot: usize, now: Instant) -> u32 {
        let healthy = self.started_at[slot]
            .is_some_and(|began| now.saturating_duration_since(began) >= HEALTHY_TENURE);
        let failures = if healthy {
            1
        } else {
            self.failures[slot].saturating_add(1)
        };
        self.failures[slot] = failures;
        self.started_at[slot] = None;
        failures
    }
}

#[path = "../../../../tests/support/metadata_shell_scheduling.rs"]
mod tests;
