//! A single panel on an already admitted r17 connection. Session chooses
//! geometry once. Keep the allocation pending until the worker is ready.
use super::super::PanelComponentService;
use super::*;
use sophia_backend_live::sheet_cadence::{self, Phase};
use sophia_backend_live::{LiveProductionVisualRuntime, LiveRenderDeviceIdentitySnapshot};
use sophia_linux_peer::panel_sheet::Supervision;
use sophia_protocol::{ContentAllocationRequest, ContentGrant, TransactionId};
use sophia_renderer_live::panel_exchange::InitialClaim;
use sophia_renderer_live::panel_exchange::{
    Controller, CopyBudget, Launch, PanelClock, Placement, Record, SheetRequest,
};
use sophia_runtime::{ContentResourceLease, image_budget::ImageBudget};
use std::os::unix::net::UnixStream;
use std::time::Instant;

mod admission;
mod verification;
use admission::Admission;

type Request = (TransactionId, ContentAllocationRequest);
const EXTENT: u64 = 4 * 1024 * 1024;

struct Opening {
    request: Request,
    snapshot: ContentAllocationSnapshot,
    output: HeadlessOutput,
}

// Selected exactly once after the parent reservation. Open the observation
// before spawning the worker. Keep it through the final teardown report.
struct Cadence(ContentGrant);
impl Cadence {
    fn finish(&self, partial: bool) {
        let Some(frames) = sheet_cadence::finish() else {
            return;
        };
        for (phase, sample) in ["setup", "ready", "copy", "retirement"]
            .into_iter()
            .zip(frames)
        {
            crate::session_println!(
                "sophia_panel_sheet schema=1 status=cadence connection_epoch={} content_grant_epoch={} phase={phase} measured={} over_period={} maximum_us={} unmeasured={} partial={}",
                self.0.connection_epoch,
                self.0.content_grant_epoch,
                sample.measured,
                sample.over_period,
                sample.maximum_us,
                sample.unmeasured,
                u8::from(partial)
            );
        }
    }
}

impl Drop for Cadence {
    fn drop(&mut self) {
        // A still-held reader may outlast the owner. Never count a timeout
        // or a lost teardown as observed retirement.
        self.finish(true);
    }
}

struct Running {
    admission: Admission,
    cadence: Cadence,
    controller: Controller,
    _record: Record,
    last: Option<(u64, u64)>,
    shown: bool,
}

impl Running {
    fn report(&mut self, grant: ContentGrant) {
        if matches!(self.last, Some((0, _))) {
            return;
        }
        let (held, retained) = self.controller.custody();
        if held == 0 {
            self.cadence.finish(false);
        }
        if self.last.replace((held, retained)) != Some((held, retained)) {
            crate::session_println!(
                "sophia_panel_sheet schema=1 status=custody connection_epoch={} content_grant_epoch={} held={held} retained={retained}",
                grant.connection_epoch,
                grant.content_grant_epoch
            );
        }
    }
}

/// A successor inherits only the old worker's cleanup and debit. No slot,
/// connection or image of that attempt can be used by the new service.
pub(super) struct Retirement {
    grant: ContentGrant,
    owner: Option<Running>,
    recovered: bool,
}

impl Retirement {
    fn recovery(&mut self, next: ContentGrant) -> bool {
        if self.recovered || next == self.grant {
            return false;
        }
        self.recovered = true;
        true
    }
}

pub(super) struct Sheet {
    grant: ContentGrant,
    output: HeadlessOutput,
    node: LiveRenderDeviceIdentitySnapshot,
    budget: ImageBudget,
    supervision: Option<Supervision>,
    verifier: Option<UnixStream>,
    wake: sophia_wake::Notifier,
    clock: Option<PanelClock>,
    covered: bool,
    opening: Option<Opening>,
    running: Option<Running>,
    stopped: Option<&'static str>,
}

impl PanelComponentService {
    pub(in crate::live_session::metadata_shell) fn has_sheet(&self) -> bool {
        self.content.sheet.is_some()
    }

    /// Only the protected launch owner can select a loan on this connection.
    /// The current device, output and parent charge remain Session's facts.
    pub fn attach_panel_sheet(
        &mut self,
        wire: &mut ShellTransportConnection<'_>,
        output: HeadlessOutput,
        node: &LiveRenderDeviceIdentitySnapshot,
        admission: (Supervision, Option<UnixStream>),
        wake: sophia_wake::Notifier,
        clock: PanelClock,
    ) -> Result<(), &'static str> {
        if self.content.sheet.is_some()
            || self.content.sheet_retirement.is_some()
            || self.content.facts_generation != 0
            || wire.content_grant() != Some(self.grant())
            || !node.is_render_node()
        {
            return Err("sheet_refused");
        }
        wire.check_sheet_opening().map_err(|e| e.label())?;
        crate::session_println!(
            "sophia_panel_sheet schema=1 status=start connection_epoch={} content_grant_epoch={} restart_scope=UNPROVEN",
            self.grant().connection_epoch,
            self.grant().content_grant_epoch
        );
        self.content.sheet = Some(Box::new(Sheet {
            grant: self.grant(),
            output,
            node: node.clone(),
            budget: ImageBudget::new(3 * EXTENT),
            supervision: Some(admission.0),
            verifier: admission.1,
            wake,
            covered: clock.locked(),
            clock: Some(clock),
            opening: None,
            running: None,
            stopped: None,
        }));
        Ok(())
    }

    /// Called by the visibility owner before any queued frame can cross
    /// the handoff on a lock. Unlock requests a fresh offer on the next turn.
    pub fn cover_panel_sheet(&mut self, locked: bool, now: Instant) {
        if let Some(sheet) = &mut self.content.sheet {
            sheet.cover(locked, now);
        }
    }

    pub fn stop_panel_sheet(&mut self, reason: &'static str) {
        if let Some(sheet) = &mut self.content.sheet {
            sheet.stop(reason);
        }
    }
    pub(in crate::live_session::metadata_shell) fn panel_sheet_wait_fd(
        &self,
    ) -> Option<rustix::event::PollFd<'_>> {
        self.content
            .sheet
            .as_ref()?
            .running
            .as_ref()?
            .admission
            .wait_fd()
    }

    pub fn panel_sheet_deadline(&self) -> Option<Instant> {
        let sheet = self.content.sheet.as_ref()?;
        if sheet.stopped.is_some() {
            return None;
        }
        match &sheet.running {
            None => sheet.clock.as_ref()?.deadline(),
            Some(owner) => owner
                .controller
                .deadline()
                .into_iter()
                .chain(owner.admission.deadline(Instant::now()))
                .min(),
        }
    }

    /// The retained amount overlaps the worker reservation until retirement.
    pub fn panel_sheet_custody(&mut self) -> Option<(u64, u64)> {
        let owner = if let Some(sheet) = &mut self.content.sheet {
            sheet.running.as_mut()?
        } else {
            self.content.sheet_retirement.as_mut()?.owner.as_mut()?
        };
        Some(owner.controller.custody())
    }
}

impl LiveContentSession {
    pub(super) fn archive_sheet(&mut self) {
        if let Some(mut sheet) = self.sheet.take() {
            sheet.stop("attempt_ended");
            self.sheet_retirement = Some(Box::new(Retirement {
                grant: sheet.grant,
                owner: sheet.running.take(),
                recovered: false,
            }));
        }
    }

    pub(in crate::live_session::metadata_shell) fn observe_sheet_retirement(&mut self) {
        if let Some(sheet) = &mut self.sheet
            && sheet.stopped.is_some()
            && let Some(owner) = &mut sheet.running
        {
            owner.report(sheet.grant);
        }
        if let Some(old) = &mut self.sheet_retirement
            && let Some(owner) = &mut old.owner
        {
            owner.report(old.grant);
        }
    }

    pub(super) fn sheet_presentation(&mut self, pending: &PendingPresentation, epoch: u64) {
        let status = if let (Some(sheet), Some(lease)) = (&mut self.sheet, &pending.sheet) {
            let Some(owner) = &mut sheet.running else {
                return;
            };
            owner.controller.shown(lease, Instant::now());
            if owner.shown || !owner.controller.has_visible_picture() {
                return;
            }
            owner.shown = true;
            "shown"
        } else if self
            .sheet_retirement
            .as_mut()
            .is_some_and(|old| old.recovery(pending.grant))
        {
            "recovery"
        } else {
            return;
        };
        crate::session_println!(
            "sophia_panel_sheet schema=1 status={status} connection_epoch={} content_grant_epoch={} candidate={} presentation_epoch={epoch}",
            pending.grant.connection_epoch,
            pending.grant.content_grant_epoch,
            pending.candidate_generation
        );
    }

    fn resolve_sheet(
        &mut self,
        opening: &mut Option<Opening>,
        request: Request,
        outputs: &[HeadlessOutput],
    ) -> Result<(), &'static str> {
        let [output] = outputs else {
            return Err("outputs_changed");
        };
        if let Some(old) = opening {
            return if old.output != *output {
                Err("outputs_changed")
            } else if old.request != request {
                Err("allocation_lost")
            } else {
                Ok(())
            };
        }
        let req = &request.1;
        let facts = self.output_facts_entry(*output)?;
        if (req.operation, req.role, req.edge) != (1, 1, 1)
            || req.output != facts.output
            || req.desired_width != facts.local_width
            || req.margins != Default::default()
        {
            return Err("allocation_lost");
        }
        let snapshot = self
            .resolve_allocation(req, outputs, &[])
            .map_err(|_| "allocation_lost")?;
        *opening = Some(Opening {
            request,
            snapshot,
            output: *output,
        });
        Ok(())
    }

    pub(super) fn service_sheet(
        &mut self,
        wire: &mut ShellTransportConnection<'_>,
        runtime: &mut LiveProductionVisualRuntime,
        outputs: &[HeadlessOutput],
    ) -> Result<(), &'static str> {
        let mut sheet = self.sheet.take().ok_or("sheet_refused")?;
        let result = sheet.turn(self, wire, runtime, outputs);
        if let Err(reason) = result {
            sheet.stop(reason);
        }
        self.sheet = Some(sheet);
        result
    }
}

impl Sheet {
    fn cover(&mut self, locked: bool, now: Instant) {
        self.covered = locked;
        if let Some(clock) = &mut self.clock {
            if locked {
                clock.lock(now);
            } else {
                clock.unlock(now);
            }
        }
        if let Some(owner) = &mut self.running {
            owner.controller.cover(locked, now);
        }
    }

    pub(super) fn stop(&mut self, reason: &'static str) {
        if self.stopped.is_some() {
            return;
        }
        self.stopped = Some(reason);
        self.supervision = None;
        self.verifier = None;
        crate::session_println!(
            "sophia_panel_sheet schema=1 status=stop connection_epoch={} content_grant_epoch={} cause={reason}",
            self.grant.connection_epoch,
            self.grant.content_grant_epoch
        );
        if let Some(owner) = &mut self.running {
            // One summary at stop. Busy offers are a subset of withdrawals.
            let stats = owner.controller.statistics();
            crate::session_println!(
                "sophia_panel_sheet schema=1 status=summary connection_epoch={} content_grant_epoch={} copied={} late={} withdrawn={} busy={} streak={} peak={}",
                self.grant.connection_epoch,
                self.grant.content_grant_epoch,
                stats.copied,
                stats.late,
                stats.withdrawn,
                stats.busy,
                stats.streak,
                stats.longest_streak,
            );
            sheet_cadence::phase(Phase::Retirement);
            owner.admission.stop();
            owner.controller.stop(reason);
            owner.report(self.grant);
        }
    }

    fn turn(
        &mut self,
        content: &mut LiveContentSession,
        wire: &mut ShellTransportConnection<'_>,
        runtime: &mut LiveProductionVisualRuntime,
        outputs: &[HeadlessOutput],
    ) -> Result<(), &'static str> {
        if let Some(reason) = self.stopped {
            return Err(reason);
        }
        if outputs != [self.output] {
            return Err("outputs_changed");
        }
        if wire.content_grant() != Some(self.grant) {
            return Err("allocation_lost");
        }
        let locked = self.covered || runtime.session_lock().is_some();
        let now = Instant::now();
        if let Some(clock) = &mut self.clock {
            if locked {
                clock.lock(now);
            } else {
                clock.unlock(now);
            }
            if let Some(reason) = clock.expired(now) {
                return Err(reason);
            }
        }
        // A decision and its receipt go over a different stream than 9P.
        // Do not consume a queued offer until the issue receipt arrives.
        // A negative decision may already have stopped the controller.
        if let Some(owner) = &mut self.running
            && owner.admission.check_before_service()
            && !owner.admission.turn(now, |_| Err("sheet_refused"))?
        {
            return owner.controller.await_initial_receipt(locked, now);
        }
        let pending = wire.next_content_allocation_request();
        let bound = self.running.as_ref().is_some_and(|a| a.controller.bound());
        if bound {
            if pending.is_some() {
                return Err("allocation_lost");
            }
        } else {
            wire.check_sheet_opening().map_err(|e| e.label())?;
            let Some(request) = pending else {
                if self.opening.is_some() {
                    return Err("allocation_lost");
                }
                return Ok(());
            };
            if request.1.grant != self.grant || !wire.content_allocation_snapshots().is_empty() {
                return Err("allocation_lost");
            }
            content.resolve_sheet(&mut self.opening, request, outputs)?;
        }
        let opening = self.opening.as_ref().ok_or("allocation_lost")?;
        let snapshot = &opening.snapshot;
        let device = SheetRequest {
            render_device: self.node.device_number,
            filesystem: self.node.device,
            inode: self.node.inode,
            width: snapshot.pixel.width,
            height: snapshot.pixel.height,
            reserved_bytes: EXTENT,
        };
        if self.running.is_none() {
            let supervision = self
                .supervision
                .take()
                .filter(Supervision::live)
                .ok_or("custody_ended")?;
            let budget = CopyBudget {
                per_target: EXTENT,
                total: 3 * EXTENT,
            };
            let link = self.verifier.take().ok_or("verifier_missing")?;
            let (admission, register) = Admission::begin(link, now);
            let (launch, record) = Launch::prepare(&self.budget, device, budget, register)
                .map_err(|_| "sheet_refused")?;
            sheet_cadence::begin();
            let cadence = Cadence(self.grant);
            let controller = Controller::begin(
                launch,
                self.wake.clone(),
                self.clock.take().ok_or("attempt_ended")?,
                supervision,
            )
            .map_err(|_| "sheet_refused")?;
            self.running = Some(Running {
                admission,
                cadence,
                controller,
                _record: record,
                last: None,
                shown: false,
            });
        }
        let owner = self.running.as_mut().ok_or("sheet_refused")?;
        let controller = &mut owner.controller;
        let placement = (!bound).then_some(Placement {
            request_id: opening.request.1.allocation_request_id,
            snapshot,
        });
        controller.turn(wire, &device, placement, locked)?;
        if !owner.admission.check_before_service() {
            owner.admission.turn(Instant::now(), |claim| {
                controller.confirm_initial_sheet(wire, claim)
            })?;
        }
        if controller.worker_online() {
            sheet_cadence::phase(if controller.copy_outstanding() {
                Phase::Copy
            } else {
                Phase::Ready
            });
        }
        runtime.set_panel_sources(controller.sources());
        owner.report(self.grant);
        Ok(())
    }

    pub(super) fn current(&self, lease: Option<&ContentResourceLease>) -> bool {
        !self.covered
            && self.stopped.is_none()
            && self
                .running
                .as_ref()
                .is_some_and(|owner| lease.and_then(|l| owner.controller.resolve(l)).is_some())
    }

    pub(super) fn allows_input(&self) -> bool {
        !self.covered
            && self.stopped.is_none()
            && self
                .running
                .as_ref()
                .is_some_and(|owner| owner.controller.has_visible_picture())
    }

    pub(super) fn candidate(&self, bundle: &ContentRenderBundle) -> Option<ContentResourceLease> {
        let opening = self.opening.as_ref()?;
        let [surface] = bundle.surfaces.as_slice() else {
            return None;
        };
        let [p] = bundle.placements.as_slice() else {
            return None;
        };
        if self.stopped.is_some()
            || bundle.grant != self.grant
            || bundle.output != opening.snapshot.output
            || surface.allocation != opening.snapshot.allocation
            || p.surface_index != 0
            || p.destination_x_px != 0
            || p.destination_y_px != 0
        {
            return None;
        }
        let lease = bundle.resource(p.resource)?;
        self.current(Some(lease)).then(|| lease.clone())
    }
}

#[cfg(test)]
#[path = "../../../../tests/support/panel_allocation.rs"]
mod tests;

#[cfg(test)]
#[path = "../../../../tests/support/panel_verification.rs"]
mod verification_tests;
