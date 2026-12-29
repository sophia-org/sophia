//! Join a single authenticated r17 bar to the copy lane. The Session caller
//! supplies current device evidence and decides whether to allow a launch.
//! Only the worker can deliver a handle. No frame or owner call waits for it.
use super::{Endpoint, Lane, Launch, Opening, Refusal, SheetRequest, timing::Timing};
use sophia_renderer_native_egl::exchange::handoff::{Delivery, Supervision};
use sophia_renderer_native_egl::exchange::{
    State,
    capture::{Job, PanelView, Picture, Receipt, Slot, Visibility},
};
use sophia_runtime::{
    ContentAllocationSnapshot, ContentResourceLease, PanelSheetBinding, PanelSheetLayout, SheetKey,
    SheetOffer, SheetOutcome, ShellTransportConnection,
};
use std::{
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc::TryRecvError,
    },
    time::{Duration, Instant},
};

pub struct Placement<'a> {
    pub request_id: u64,
    pub snapshot: &'a ContentAllocationSnapshot,
}

#[derive(Clone, Copy, Default, Debug, Eq, PartialEq)]
pub struct Statistics {
    pub late: u64,
    pub streak: u8,
    pub longest_streak: u8,
    pub copied: u64,
    pub withdrawn: u64,
    pub busy: u64,
}

/// This lease carries no plane or texture handle. The frame adapter must
/// acquire its own reading under the current visibility check before sampling.
#[derive(Clone)]
pub struct Frame {
    picture: Picture,
    destination: std::sync::Weak<Destination>,
    visible: Visibility,
}

impl Frame {
    pub fn view(&self) -> Option<PanelView> {
        self.picture.panel_view(&self.visible)
    }

    pub(crate) fn resolved_view(&self) -> Option<PanelView> {
        let destination = self.destination.upgrade()?;
        if !destination.key.alive() {
            return None;
        }
        destination.frame.view()
    }

    /// Recheck the resolved slot and exact logical key without prolonging either.
    pub fn publication_check(&self) -> impl Fn() -> bool + Send + Sync + 'static {
        let destination = self.destination.clone();
        move || {
            destination
                .upgrade()
                .is_some_and(|d| d.key.alive() && d.frame.view().is_some())
        }
    }

    pub fn serial(&self) -> u64 {
        self.picture.job().serial
    }
    pub fn visible(&self) -> bool {
        self.visible.visible()
    }
}

struct Flight<T> {
    token: T,
    job: Job,
    withdrawn: bool,
}

struct Copies<T> {
    lane: Lane,
    timing: Timing,
    pending: Option<Flight<T>>,
    visibility: Visibility,
    stats: Statistics,
    redraw_when_free: bool,
}

type Result<T> = std::result::Result<T, &'static str>;
const UNKNOWN: &str = "copy_unknown";

/// Comparison data from the verifier. Numbers alone do not authorize an import.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct InitialClaim {
    pub dev: u64,
    pub ino: u64,
    pub discovery: [u8; 128],
}

/// The socket can become readable before the worker reports online. Keep
/// exactly one request while waiting for the normal worker wake.
enum Initial<T> {
    Opening,
    Sent(T),
    Waiting(T, InitialClaim),
    Confirmed,
    Closed,
}

impl<T> Initial<T> {
    fn confirm(
        &mut self,
        claim: InitialClaim,
        online: bool,
        check: impl FnOnce(T) -> bool,
    ) -> Result<bool> {
        let sent = match std::mem::replace(self, Self::Closed) {
            Self::Sent(sent) => sent,
            Self::Waiting(sent, prior) if prior == claim => sent,
            _ => return Err("sheet_refused"),
        };
        if !online {
            *self = Self::Waiting(sent, claim);
            return Ok(false);
        }
        if !check(sent) {
            return Err("sheet_refused");
        }
        *self = Self::Confirmed;
        Ok(true)
    }

    fn confirmed(&self) -> bool {
        matches!(self, Self::Confirmed)
    }
}

impl<T> Copies<T> {
    fn new(lane: Lane, timing: Timing) -> Self {
        Self {
            lane,
            timing,
            pending: None,
            visibility: Visibility::default(),
            stats: Statistics::default(),
            redraw_when_free: false,
        }
    }

    fn lock(&mut self, locked: bool, now: Instant) {
        if locked == self.timing.locked() {
            return;
        }
        if locked {
            self.redraw_when_free = false;
            self.timing.lock(now);
            self.visibility.revoke();
            if let Some(flight) = &mut self.pending {
                flight.withdrawn = true;
                self.lane.withdraw();
            }
        } else {
            self.timing.unlock(now);
            self.visibility = Visibility::default();
        }
    }

    fn close(&mut self) {
        self.visibility.revoke();
        self.lane.stop();
    }

    fn shown(&mut self, frame: &Frame, now: Instant) {
        if frame.visible.same(&self.visibility) && frame.visible() {
            self.timing.shown(now);
        }
    }

    fn outcome(&mut self, status: SheetOutcome) {
        match status {
            SheetOutcome::Copied => {
                self.timing.timely();
                self.stats.copied = self.stats.copied.saturating_add(1);
                self.stats.streak = 0;
            }
            SheetOutcome::Late => {
                self.timing.late();
                self.stats.late = self.stats.late.saturating_add(1);
                self.stats.streak = self.stats.streak.saturating_add(1);
                self.stats.longest_streak = self.stats.longest_streak.max(self.stats.streak);
            }
            SheetOutcome::Withdrawn => {
                self.stats.withdrawn = self.stats.withdrawn.saturating_add(1)
            }
        }
    }

    /// If no operation crossed the mailbox the source is immediately unused.
    /// Do not wait for a busy destination or submit into a displayed slot.
    fn submit(
        &mut self,
        token: T,
        serial: u64,
        received: Instant,
    ) -> Result<Option<(T, SheetOutcome)>> {
        if self.pending.is_some() || self.lane.unknown() {
            return Err(UNKNOWN);
        }
        let status = if self.timing.locked() || self.timing.needs_redraw() {
            SheetOutcome::Withdrawn
        } else if received.elapsed() >= Duration::from_millis(500) {
            SheetOutcome::Late
        } else if let Some(slot) = [Slot::A, Slot::B]
            .into_iter()
            .find(|&slot| self.lane.available_for(slot))
        {
            let job = Job { serial, slot };
            if self.lane.offer_since(job, received) {
                self.pending = Some(Flight {
                    job,
                    token,
                    withdrawn: false,
                });
                return Ok(None);
            }
            if self.lane.unknown() {
                return Err(UNKNOWN);
            }
            SheetOutcome::Withdrawn
        } else {
            self.redraw_when_free = true;
            self.stats.busy = self.stats.busy.saturating_add(1);
            SheetOutcome::Withdrawn
        };
        self.outcome(status);
        Ok(Some((token, status)))
    }

    /// Timeouts win at equality. Always observe the lane even if the owner
    /// slept through both deadlines, to quarantine an ambiguous completion.
    fn collect(&mut self, now: Instant) -> Result<Option<Disposition<T>>> {
        let show = self.timing.deadline();
        let hard = self.lane.custody_deadline();
        let answer = self.lane.visit(now);
        let state = self.lane.clear_state(now);
        if self.lane.unknown() || state == State::Unknown {
            if let (Some(shown), Some(end)) = (show, hard)
                && shown < end
                && end <= now
            {
                return Err("first_shown");
            }
            return Err(UNKNOWN);
        }
        if let Some(reason) = self.timing.expired(now) {
            return Err(reason);
        }
        if self.lane.refused() || state == State::Retired {
            return Err("sheet_refused");
        }
        let Some(receipt) = answer else {
            // Busy and locked both return Withdrawn. Only the owner knows
            // which one needs a redraw on the last reader's notification.
            if self.redraw_when_free && self.lane.available() {
                self.redraw_when_free = false;
                self.timing.request();
            }
            return Ok(None);
        };
        let flight = self.pending.take().ok_or(UNKNOWN)?;
        let (job, status, picture) = match receipt {
            Receipt::Copied(p) => (p.job(), SheetOutcome::Copied, Some(p)),
            Receipt::Late(j) => (j, SheetOutcome::Late, None),
            Receipt::Withdrawn(j) => (j, SheetOutcome::Withdrawn, None),
        };
        if job != flight.job {
            return Err(UNKNOWN);
        }
        let status = if self.timing.locked() || flight.withdrawn {
            SheetOutcome::Withdrawn
        } else {
            status
        };
        self.outcome(status);
        let frame = picture
            .filter(|_| status == SheetOutcome::Copied)
            .map(|picture| Frame {
                picture,
                destination: Default::default(),
                visible: self.visibility.clone(),
            });
        Ok(Some(Disposition {
            token: flight.token,
            status,
            frame,
        }))
    }
}

struct Disposition<T> {
    token: T,
    status: SheetOutcome,
    frame: Option<Frame>,
}

/// The registry owns logical lifetime. This pair holds the physical picture
/// without a second strong reference to the registry. A renderer reading
/// outlives both by retaining its own fenced generation.
struct Destination {
    key: SheetKey,
    frame: Frame,
}

impl Destination {
    fn index(frame: &Frame) -> usize {
        match frame.picture.job().slot {
            Slot::A => 0,
            Slot::B => 1,
        }
    }
}

/// A read-only snapshot for the compositor owner. It cannot keep the
/// controller, a resource or a destination alive across retirement.
#[derive(Clone, Default)]
pub struct PanelSources {
    slots: [Option<std::sync::Weak<Destination>>; 2],
}

impl PanelSources {
    pub(crate) fn resolve(&self, lease: &ContentResourceLease) -> Option<Frame> {
        self.slots
            .iter()
            .flatten()
            .filter_map(std::sync::Weak::upgrade)
            .find(|d| d.key.matches(lease) && d.frame.view().is_some())
            .map(|d| Frame {
                destination: Arc::downgrade(&d),
                ..d.frame.clone()
            })
    }
}

impl std::fmt::Debug for Frame {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Frame").field(&self.serial()).finish()
    }
}

pub struct Controller {
    // Input follows the last native presentation without pinning its slot.
    presented: std::sync::Weak<Destination>,
    slots: [Option<Arc<Destination>>; 2],
    wake: sophia_wake::Notifier,
    retained: Arc<AtomicU64>,
    device: SheetRequest,
    opening: Opening,
    supervision: Option<Supervision>,
    binding: Option<PanelSheetBinding>,
    initial: Initial<Delivery>,
    copies: Copies<SheetOffer>,
    stopped: Option<&'static str>,
}

impl Controller {
    /// The caller keeps Record through retirement. The process claim is
    /// spent by Launch::prepare before any of the allocations.
    pub fn begin(
        launch: Launch,
        wake: sophia_wake::Notifier,
        clock: Timing,
        supervision: Supervision,
    ) -> std::result::Result<Self, Refusal> {
        let device = launch.request;
        let retained = launch.debit.retained.clone();
        let (lane, opening) = launch.start(wake.clone())?;
        Ok(Self {
            presented: Default::default(),
            slots: [None, None],
            wake,
            retained,
            device,
            opening,
            supervision: Some(supervision),
            binding: None,
            initial: Initial::Opening,
            copies: Copies::new(lane, clock),
            stopped: None,
        })
    }
    pub fn deadline(&self) -> Option<Instant> {
        if self.stopped.is_some() {
            return None;
        }
        self.copies
            .lane
            .deadline()
            .into_iter()
            .chain(self.copies.timing.deadline())
            .min()
    }
    /// Cover old views before the first possible handoff on a lock transition,
    /// even when transport service is not due in this turn.
    pub fn cover(&mut self, locked: bool, now: Instant) {
        if self.stopped.is_none() {
            self.copies.lock(locked, now);
        }
    }

    /// Owner observations for diagnostics. These are not completion proofs.
    pub fn copy_outstanding(&self) -> bool {
        self.copies.pending.is_some()
    }

    pub fn worker_online(&self) -> bool {
        self.copies.lane.online()
    }

    pub fn statistics(&self) -> Statistics {
        self.copies.stats
    }
    /// The two figures overlap until retirement. Never add them.
    pub fn custody(&mut self) -> (u64, u64) {
        self.copies.lane.clear_state(Instant::now());
        (
            self.copies.lane.held(),
            self.retained.load(Ordering::Acquire),
        )
    }
    pub fn stop(&mut self, reason: &'static str) {
        self.stopped.get_or_insert(reason);
        self.copies.close();
        self.opening.stop();
        self.supervision = None;
        self.binding = None;
        self.initial = Initial::Closed;
        self.copies.pending = None;
        self.slots = [None, None];
    }

    pub fn sources(&self) -> PanelSources {
        PanelSources {
            slots: self
                .slots
                .each_ref()
                .map(|s| s.as_ref().map(Arc::downgrade)),
        }
    }

    /// Called only on the launch verifier's channel for this exact controller.
    /// The verifier is responsible for authenticating the caller independently.
    /// Retry the same request after the worker wake only on Ok(false).
    pub fn confirm_initial_sheet(
        &mut self,
        wire: &mut ShellTransportConnection<'_>,
        claim: InitialClaim,
    ) -> Result<bool> {
        let result = if self.stopped.is_some() || self.copies.lane.unknown() {
            Err("sheet_refused")
        } else {
            self.initial
                .confirm(claim, self.copies.lane.online(), |sent| {
                    self.binding.as_ref().is_some_and(|binding| {
                        matches!(
                            wire.initial_sheet_matches(binding, &claim.discovery),
                            Ok(true)
                        )
                    }) && sent.matches(claim.dev, claim.ino)
                })
        };
        if let Err(reason) = result {
            self.stop(reason);
        }
        result
    }

    pub fn bound(&self) -> bool {
        self.binding.is_some()
    }

    /// Composition must resolve the actual candidate lease. Public resource
    /// numbers or a previous lock epoch cannot select a destination.
    pub fn resolve(&self, lease: &ContentResourceLease) -> Option<&Frame> {
        self.destination(lease).map(|d| &d.frame)
    }

    fn destination(&self, lease: &ContentResourceLease) -> Option<&Arc<Destination>> {
        if self.stopped.is_some() || self.copies.lane.unknown() {
            return None;
        }
        self.slots
            .iter()
            .flatten()
            .find(|d| d.key.matches(lease) && d.frame.visible())
    }

    /// Called only on the native presentation of that exact candidate.
    pub fn shown(&mut self, lease: &ContentResourceLease, now: Instant) {
        if let Some(d) = self.destination(lease).cloned() {
            self.copies.shown(&d.frame, now);
            self.presented = Arc::downgrade(&d);
        }
    }

    pub fn has_visible_picture(&self) -> bool {
        self.stopped.is_none()
            && !self.copies.lane.unknown()
            && self
                .presented
                .upgrade()
                .is_some_and(|d| d.key.alive() && d.frame.visible())
    }

    /// Called before any output submission, and on wake or deadline. Missing
    /// current authority must call stop instead. An error selects recovery.
    pub fn turn(
        &mut self,
        wire: &mut ShellTransportConnection<'_>,
        device: &SheetRequest,
        placement: Option<Placement<'_>>,
        locked: bool,
    ) -> Result<()> {
        if let Some(reason) = self.stopped {
            return Err(reason);
        }
        let turn = self.advance(wire, device, placement, locked);
        if let Err(reason) = turn {
            self.stop(reason);
        }
        turn
    }

    fn advance(
        &mut self,
        wire: &mut ShellTransportConnection<'_>,
        device: &SheetRequest,
        placement: Option<Placement<'_>>,
        locked: bool,
    ) -> Result<()> {
        for entry in &mut self.slots {
            if entry.as_ref().is_some_and(|d| !d.key.alive()) {
                *entry = None;
            }
        }
        let old = self.device;
        if device.render_device != old.render_device
            || device.filesystem != old.filesystem
            || device.inode != old.inode
            || device.width != old.width
            || device.height != old.height
            || device.reserved_bytes != old.reserved_bytes
        {
            return Err("device_changed");
        }
        if let Some(binding) = &self.binding {
            wire.check_panel_sheet(binding).map_err(|e| e.label())?;
        }
        let now = Instant::now();
        let copies = &mut self.copies;
        copies.lock(locked, now);
        let receipt = copies.collect(now)?;
        let Some(binding) = &self.binding else {
            if receipt.is_some() {
                return Err(UNKNOWN);
            }
            self.connect(wire, placement.ok_or("allocation_lost")?)?;
            return Ok(());
        };
        if placement.is_some() {
            return Err("allocation_lost");
        }
        if copies.timing.needs_redraw()
            && wire.request_panel_redraw(binding).map_err(|e| e.label())?
        {
            copies.timing.requested();
        }
        if let Some(result) = receipt {
            if result
                .frame
                .as_ref()
                .is_some_and(|f| self.slots[Destination::index(f)].is_some())
            {
                return Err(UNKNOWN);
            }
            let key = wire
                .release_panel_sheet(binding, result.token, result.status)
                .map_err(|e| e.label())?;
            match (key, result.frame) {
                (Some(key), Some(frame)) => {
                    let index = Destination::index(&frame);
                    self.slots[index] = Some(Arc::new(Destination { key, frame }));
                }
                (None, None) => {}
                _ => return Err(UNKNOWN),
            }
            if let Some(reason) = copies.timing.expired(Instant::now()) {
                return Err(reason);
            }
            return Ok(());
        }
        if copies.pending.is_none()
            && copies.lane.online()
            && let Some(offer) = wire.poll_panel_sheet(binding).map_err(|e| e.label())?
        {
            if !self.initial.confirmed() {
                return Err("sheet_refused");
            }
            let (number, received) = (offer.number(), offer.received());
            if let Some((offer, status)) = copies.submit(offer, number, received)? {
                wire.release_panel_sheet(binding, offer, status)
                    .map_err(|e| e.label())?;
                if let Some(reason) = copies.timing.expired(Instant::now()) {
                    return Err(reason);
                }
            }
        }
        Ok(())
    }

    fn connect(&mut self, wire: &mut ShellTransportConnection<'_>, p: Placement<'_>) -> Result<()> {
        let lane = &mut self.copies.lane;
        if lane.clear_state(Instant::now()) == State::Ready && !lane.proceed() {
            return Err("sheet_refused");
        }
        let request = match self.opening.try_take() {
            Ok(q) => q,
            Err(TryRecvError::Empty) => return Ok(()),
            Err(TryRecvError::Disconnected) => return Err("sheet_refused"),
        };
        let l = request.layout();
        let d = self.device;
        if !l.fits(d.reserved_bytes)
            || l.width != d.width
            || l.height != d.height
            || (l.width, l.height) != (p.snapshot.pixel.width, p.snapshot.pixel.height)
        {
            return Err("sheet_layout");
        }
        let layout = PanelSheetLayout {
            render_major: rustix::fs::major(d.render_device),
            render_minor: rustix::fs::minor(d.render_device),
            width: l.width,
            height: l.height,
            pitch: l.pitch,
            bytes: l.bytes,
        };
        // No allocation grant on a known end of the protected launch.
        let supervision = self
            .supervision
            .take()
            .filter(Supervision::live)
            .ok_or("custody_ended")?;
        wire.stage_panel_sheet(layout).map_err(|e| e.label())?;
        wire.grant_content_allocation(p.request_id, p.snapshot.clone(), &[])
            .map_err(|_| "allocation_lost")?;
        let (mut binding, actual, peer) = wire.take_panel_sheet().map_err(|e| e.label())?;
        if binding.snapshot() != p.snapshot || actual != layout {
            return Err("sheet_refused");
        }
        let recipient = supervision.bind(peer).map_err(|_| "custody_ended")?;
        let endpoint = Endpoint::supervised(recipient, l);
        self.initial = Initial::Sent(endpoint.delivery());
        if !request.reply(endpoint) {
            return Err("sheet_refused");
        }
        binding.notify_on_retirement(self.wake.clone());
        self.binding = Some(binding);
        Ok(())
    }
}

impl Drop for Controller {
    fn drop(&mut self) {
        self.stop("attempt_ended");
    }
}

#[cfg(test)]
#[path = "../../tests/support/panel_exchange_owner.rs"]
mod tests;
