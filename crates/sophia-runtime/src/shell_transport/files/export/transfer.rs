//! Private panel file for a disposable owner. No ordinary negotiation
//! selects it. The owner supplies the channel after the allocations exist.
use super::*;
use crate::private_transfer::{
    Failure, Funding, Grant, Input, Offer, Receiver, Request, Scope, Step, Target,
};
use crate::private_transfer::{
    PanelBudget,
    wire::{self, Loan},
};
use crate::shell_transport::files::journal::JournalReservation;
use crate::{ContentResourceStore, PanelReceiver, PanelUpload};
use crate::{EngineInstance, WindowImageLayout};
use sophia_9p::unix::Wake;
use sophia_protocol::ContentResourceBegin;
use sophia_protocol::{ContentReason, Rect, Size, SurfaceId};
use std::io::{self, IoSliceMut, Read};
use std::os::unix::net::UnixStream;

// A Session always has the content store. Only the unit fixture can act
// as a display itself and run the journal without a store.
#[cfg_attr(test, path = "../../../../tests/support/panel_display.rs")]
mod display;

const EVENT: usize = wire::EVENT_SIZE;
const STATUS: usize = SHELL_FILE_HEADER_BYTES + 56;
const META: usize = wire::OFFER_SIZE;
const LIMIT: Duration = Duration::from_secs(2);
#[cfg(all(test, feature = "experimental-panel-transfer"))]
pub(in crate::shell_transport) const CAPABILITIES: u64 =
    crate::shell_transport::negotiation_panel::WELCOME;
#[cfg(not(feature = "experimental-panel-transfer"))]
pub(in crate::shell_transport) const CAPABILITIES: u64 =
    sophia_protocol::SOPHIA_SHELL_CAPABILITY_DESCRIPTOR_SWITCHER
        | sophia_protocol::SOPHIA_SHELL_CAPABILITY_CONTENT_SURFACE
        | sophia_protocol::SOPHIA_SHELL_CAPABILITY_CONTENT_DISCRETE_INPUT
        | sophia_protocol::SOPHIA_SHELL_CAPABILITY_VIEW_INDICATORS
        | sophia_protocol::SOPHIA_SHELL_CAPABILITY_INDICATOR_ACTIVATION;

fn supports_transfer(capabilities: u64) -> bool {
    #[cfg(feature = "experimental-panel-transfer")]
    return crate::shell_transport::negotiation_panel::transfer_profile(capabilities);
    #[cfg(not(feature = "experimental-panel-transfer"))]
    return capabilities == CAPABILITIES;
}

#[cfg(all(
    target_os = "linux",
    target_arch = "x86_64",
    feature = "experimental-resident-transfer"
))]
use crate::private_transfer::{Pull, PullPanel};
#[cfg(all(
    feature = "native-pixel-pull",
    target_os = "linux",
    target_arch = "x86_64"
))]
mod reopen;
mod setup;
use std::os::fd::{AsFd, BorrowedFd};

pub(in crate::shell_transport) enum Feed {
    Socket(UnixStream),
    #[cfg(all(
        target_os = "linux",
        target_arch = "x86_64",
        feature = "experimental-resident-transfer"
    ))]
    Pull(Box<PullPanel>),
}
impl From<UnixStream> for Feed {
    fn from(s: UnixStream) -> Self {
        Self::Socket(s)
    }
}

enum Stream {
    Bytes(Arc<ChargedSocket>),
    #[cfg(all(
        target_os = "linux",
        target_arch = "x86_64",
        feature = "experimental-resident-transfer"
    ))]
    Pull(Pull),
}

impl AsFd for Stream {
    fn as_fd(&self) -> BorrowedFd<'_> {
        match self {
            Self::Bytes(stream) => stream.socket.as_fd(),
            #[cfg(all(
                target_os = "linux",
                target_arch = "x86_64",
                feature = "experimental-resident-transfer"
            ))]
            Self::Pull(p) => p.as_fd(),
        }
    }
}

// Keep this field order on setup failure as well as normal teardown.
struct ChargedSocket {
    socket: UnixStream,
    _queue: Arc<crate::private_transfer::QueueCharge>,
}

#[cfg(not(feature = "experimental-resident-transfer"))]
pub(in crate::shell_transport) const SUPPLIED_QUEUE: u64 = 128 * 1024;
impl Input for Stream {
    #[cfg(all(
        target_os = "linux",
        target_arch = "x86_64",
        feature = "experimental-resident-transfer"
    ))]
    fn intake(&mut self) -> Option<&mut Pull> {
        match self {
            Self::Pull(p) => Some(p),
            Self::Bytes(_) => None,
        }
    }
    fn try_receive(&mut self, to: &mut [IoSliceMut<'_>]) -> io::Result<usize> {
        match self {
            Self::Bytes(stream) => (&stream.socket).read_vectored(to),
            #[cfg(all(
                target_os = "linux",
                target_arch = "x86_64",
                feature = "experimental-resident-transfer"
            ))]
            Self::Pull(_) => Err(io::ErrorKind::Unsupported.into()),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::shell_transport) struct Site {
    pub allocation: [u64; 2],
    pub output: [u64; 2],
    pub size: Size,
    pub scale: [u32; 2],
    pub target: SurfaceId,
}
/// The trusted receiver owns this diagnosis. The supervisor gets it
/// even if the producer exits before it can read the journal.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TransferFault {
    pub scope: Scope,
    pub number: u64,
    pub cause: Failure,
}
/// A registration failure belongs to the owner. Do not manufacture either
/// a frame number or a wire errno for a failure before the first offer.
pub(in crate::shell_transport) enum SupplyError {
    Wire(Errno),
    #[cfg(feature = "experimental-resident-transfer")]
    Registration(Failure),
}

impl From<Errno> for SupplyError {
    fn from(errno: Errno) -> Self {
        Self::Wire(errno)
    }
}

pub(in crate::shell_transport) struct Supplied {
    pub report: std::sync::mpsc::SyncSender<TransferFault>,
    pub grant: ContentGrant,
    pub channel: u64,
    pub topology: u64,
    pub sites: Vec<Site>,
    pub budget: PanelBudget,
    pub socket: Feed,
    pub prepaid: Option<Arc<crate::private_transfer::QueueCharge>>,
    pub wake: Wake,
    pub work: Option<sophia_wake::Notifier>,
    pub store_engine: Option<EngineInstance>,
}
struct Lane {
    site: Site,
    scope: Scope,
    rx: PanelReceiver<Stream>,
    frame: u64,
    waiting: Option<Waiting>,
}
struct Waiting {
    pending: Pending,
    layout: WindowImageLayout,
    damage: Rect,
    place: JournalReservation,
}
struct Pending {
    index: usize,
    resource: ContentResourceId,
    number: u64,
    extent: u64,
    status: JournalReservation,
    release: JournalReservation,
}
pub(super) enum Pilot {
    Off(display::Retained),
    Eligible,
    Active(Box<Transfer>),
}
pub(super) struct Transfer {
    report: std::sync::mpsc::SyncSender<TransferFault>,
    grant: ContentGrant,
    channel: u64,
    topology: u64,
    lanes: Vec<Lane>,
    display: display::Display,
    discovery: Vec<u8>,
    #[cfg(all(
        feature = "native-pixel-pull",
        target_os = "linux",
        target_arch = "x86_64"
    ))]
    parked: bool,
    opened: bool,
    last: u64,
    generations: std::collections::BTreeMap<u64, (usize, u64)>,
    id_limit: usize,
    uses_store: bool,
    work: Option<sophia_wake::Notifier>,
    chunk_limit: u32,
    sent: Option<Pending>,
    pull: bool,
    deadline: Option<Instant>,
}
impl Pilot {
    pub(super) fn new(role: &str) -> Self {
        if role == "bar" || (cfg!(feature = "native-pixel-pull") && role == "launcher") {
            Self::Eligible
        } else {
            Self::Off(Default::default())
        }
    }
}
fn result(
    pull: bool,
    p: &Pending,
    scope: Scope,
    seq: u64,
    event: Result<Request, ContentReason>,
) -> Vec<u8> {
    Loan {
        number: p.number,
        resource: p.resource,
    }
    .event(pull, scope, seq, event)
}

impl ShellFiles {
    pub(super) fn transfer_name(&self) -> &'static [u8] {
        if matches!(&self.trial,Pilot::Active(t) if t.pull) {
            wire::FILE
        } else {
            b"pixel-transfer-v1"
        }
    }

    #[cfg(feature = "experimental-panel-transfer")]
    pub(in crate::shell_transport) fn issued_panel(&self) -> Option<(u64, u64)> {
        let Pilot::Active(t) = &self.trial else {
            return None;
        };
        let p = t.sent.as_ref()?;
        Some((p.number, t.lanes[p.index].site.output[0]))
    }

    /// Only an issued request can have data. A reader-blocked output
    /// must sleep on its wake, even if the producer has data queued.
    pub(in crate::shell_transport) fn transfer_interest(
        &self,
    ) -> Option<(BorrowedFd<'_>, Instant)> {
        let Pilot::Active(t) = &self.trial else {
            return None;
        };
        let lane = &t.lanes[t.sent.as_ref()?.index];
        Some((lane.rx.input.input.as_ref()?.as_fd(), t.deadline?))
    }

    /// A grant may cover several allocations. A retained resource can only
    /// appear on the target whose transfer established its identity.
    #[cfg(all(
        feature = "experimental-native-frame-transaction",
        feature = "experimental-panel-transfer"
    ))]
    pub(in crate::shell_transport) fn retained_target_matches(&self, grant: ContentGrant) -> bool {
        let Pilot::Active(t) = &self.trial else {
            return false;
        };
        let Some(ShellFrameRecord::Commit(c)) = self.peek_frame_request() else {
            return false;
        };
        let scene = &c.candidate;
        let [surface] = scene.surfaces.as_slice() else {
            return false;
        };
        let Some(index) = t.lanes.iter().position(|lane| {
            lane.site.output == [scene.output.id, scene.output.generation]
                && lane.site.allocation == [surface.allocation.id, surface.allocation.generation]
        }) else {
            return false;
        };
        self.disclose_transfer()
            && self.retained_frames()
            && c.image.is_none()
            && grant == t.grant
            && scene.grant == grant
            && t.topology == scene.facts_generation
            && scene
                .placements
                .iter()
                .map(|p| p.resource)
                .chain(c.retire.as_ref().map(|r| r.resource))
                .all(|id| {
                    t.generations
                        .get(&id.id)
                        .is_some_and(|(target, _)| *target == index)
                })
    }

    pub(in crate::shell_transport) fn disclose_transfer(&self) -> bool {
        !self.revoked && self.attached && matches!(self.trial, Pilot::Active(_))
    }
    pub(super) fn transfer_size(&self) -> u64 {
        if let Pilot::Active(t) = &self.trial
            && self.disclose_transfer()
        {
            t.discovery.len() as u64
        } else {
            0
        }
    }
    pub(super) fn open_transfer(&mut self) -> Result<Handle, Errno> {
        let Pilot::Active(t) = &mut self.trial else {
            return Err(Errno::ESTALE);
        };
        if t.opened {
            return Err(EBUSY);
        }
        t.opened = true;
        Ok(Handle::Plain)
    }
    pub(super) fn read_transfer(&self, offset: u64, count: u32) -> Result<ReadOutcome, Errno> {
        let Pilot::Active(t) = &self.trial else {
            return Err(Errno::ESTALE);
        };
        Ok(slice(&t.discovery, offset, count))
    }
    pub(in crate::shell_transport::files) fn end_transfer(&mut self) {
        if !matches!(self.trial, Pilot::Active(_)) {
            return;
        }
        let Pilot::Active(mut t) =
            std::mem::replace(&mut self.trial, Pilot::Off(Default::default()))
        else {
            unreachable!()
        };
        if let Some(p) = t.sent.take() {
            self.journal.release_reservation(p.status);
            self.journal.release_reservation(p.release);
        }
        for lane in &mut t.lanes {
            if let Some(w) = lane.waiting.take() {
                for place in [w.place, w.pending.status, w.pending.release] {
                    self.journal.release_reservation(place);
                }
            }
        }
        self.trial = Pilot::Off(t.display.finish(t.lanes));
    }

    pub(super) fn offer_transfer(&mut self, b: &[u8], now: Instant) -> Result<u32, Errno> {
        if !self.disclose_transfer() {
            return Err(Errno::ESTALE);
        }
        let Pilot::Active(t) = &mut self.trial else {
            return Err(Errno::ESTALE);
        };
        #[cfg(all(
            feature = "native-pixel-pull",
            target_os = "linux",
            target_arch = "x86_64"
        ))]
        if t.parked {
            return Err(Errno::ESTALE);
        }
        if !t.opened {
            return Err(Errno::EACCES);
        }
        let incoming = wire::Submission::decode(
            b,
            t.pull,
            [self.epoch, t.grant.content_grant_epoch, t.channel],
            t.topology,
        )?;
        let Loan { number, resource } = incoming.loan;
        if number <= t.last {
            return Err(EALREADY);
        }
        let index = t
            .lanes
            .iter()
            .position(|lane| {
                lane.site.allocation == incoming.allocation && lane.site.output == incoming.output
            })
            .ok_or(Errno::ESTALE)?;
        if t.sent.as_ref().is_some_and(|p| p.index == index) || t.lanes[index].waiting.is_some() {
            return Err(Errno::EAGAIN);
        }
        // A supplied resource is tied to one allocation for this trial.
        // Never treat a higher channel number as a resource generation.
        match t.generations.get(&resource.id) {
            Some(&(site, generation)) if site != index || resource.generation <= generation => {
                return Err(Errno::ESTALE);
            }
            None if t.generations.len() >= t.id_limit => return Err(Errno::ENOSPC),
            _ => {}
        }
        let lane = &mut t.lanes[index];
        let size = lane.site.size;
        let frame = lane.frame.checked_add(1).ok_or(Errno::ENOSPC)?;
        let layout = incoming.layout(frame, size)?;
        let extent = layout.bytes().ok_or(Errno::EINVAL)? as u64;
        let damage = incoming.damage;
        lane.rx
            .validate_panel_offer(layout, damage, number)
            .map_err(|e| {
                if e == Failure::Stale {
                    Errno::ESTALE
                } else {
                    Errno::EINVAL
                }
            })?;
        // Credit belongs to this output until cancellation or settlement.
        // A waiting reader never reserves the byte stream.
        let [place, status, release] = places(&mut self.journal)?;
        lane.waiting = Some(Waiting {
            layout,
            damage,
            place,
            pending: Pending {
                index,
                resource,
                number,
                extent,
                status,
                release,
            },
        });
        t.generations
            .insert(resource.id, (index, resource.generation));
        lane.frame = frame;
        t.last = number;
        if let Some(work) = &t.work {
            work.notify();
        }
        if t.sent.is_none() && !t.uses_store {
            self.start_ready(now, 0, None)?;
        }
        Ok(META as u32)
    }

    /// At most two candidates. Try the older one first, skipping a lane
    /// with no private destination. Only an issued request owns the socket.
    fn start_ready(
        &mut self,
        now: Instant,
        now_msec: u64,
        mut store: Option<&mut ContentResourceStore>,
    ) -> Result<Option<Step>, Errno> {
        let Pilot::Active(t) = &mut self.trial else {
            return Err(Errno::ESTALE);
        };
        debug_assert!(t.sent.is_none());
        let order = &mut [0, 1][..t.lanes.len()];
        order.sort_unstable_by_key(|&i| {
            t.lanes[i]
                .waiting
                .as_ref()
                .map_or(u64::MAX, |w| w.pending.number)
        });
        let mut state = None;
        for &index in order.iter() {
            let lane = &mut t.lanes[index];
            let Some(w) = lane.waiting.as_ref() else {
                continue;
            };
            let offer = Offer {
                layout: w.layout,
                damage: w.damage,
                deadline: now + LIMIT,
            };
            let start = if let Some(store) = store.as_deref_mut() {
                // Scale and geometry are fixed by the live allocation.
                let rows = t
                    .chunk_limit
                    .checked_div(w.layout.stride)
                    .filter(|r| *r != 0)
                    .ok_or(Errno::EINVAL)?;
                let height = w.layout.size.height as u32;
                let description = ContentResourceBegin {
                    grant: t.grant,
                    resource: w.pending.resource,
                    width_px: w.layout.size.width as u32,
                    height_px: height,
                    rendered_scale_numerator: lane.site.scale[0],
                    rendered_scale_denominator: lane.site.scale[1],
                    pixel_format: 1,
                    chunk_count: height.div_ceil(rows),
                    total_bytes: w.pending.extent,
                };
                lane.rx.start(
                    store,
                    PanelUpload {
                        description,
                        transaction: TransactionId::from_raw(w.pending.number),
                        transfer: w.pending.number,
                        offer,
                    },
                    now,
                    now_msec,
                )
            } else {
                display::without_store(&mut lane.rx)?.begin_numbered(
                    lane.scope,
                    offer,
                    w.pending.number,
                    now,
                )
            };
            let request = match start {
                Ok(r) => r,
                Err(Failure::Busy) => {
                    state = Some(Step::Waiting);
                    continue;
                }
                Err(_) => {
                    self.end_transfer();
                    return Err(Errno::ESTALE);
                }
            };
            if let Err(e) = self.journal.append_transfer_event(w.place, |seq| {
                result(t.pull, &w.pending, lane.scope, seq, Ok(request))
            }) {
                self.end_transfer();
                return Err(e);
            }
            #[cfg(all(
                target_os = "linux",
                target_arch = "x86_64",
                feature = "experimental-resident-transfer"
            ))]
            if t.pull && lane.rx.input.dispatch_pull(lane.scope).is_err() {
                self.end_transfer();
                return Err(Errno::EIO);
            }
            t.deadline = Some(offer.deadline);
            t.sent = Some(lane.waiting.take().unwrap().pending);
            return Ok(Some(Step::Progress));
        }
        Ok(state)
    }

    /// Only unissued pull work may be refused under pressure. Existing
    /// copies keep their original deadline, including a dismissed menu.
    #[cfg(feature = "experimental-panel-transfer")]
    pub(in crate::shell_transport) fn refuse_waiting_pull(
        &mut self,
        store: &mut ContentResourceStore,
    ) -> Result<bool, Errno> {
        let Pilot::Active(t) = &self.trial else {
            return Ok(false);
        };
        if !t.pull || t.sent.is_some() {
            return Ok(false);
        }
        if let Some((index, number)) = t
            .lanes
            .iter()
            .enumerate()
            .find_map(|(i, l)| l.waiting.as_ref().map(|w| (i, w.pending.number)))
        {
            self.cancel_waiting(index, number, Some(store))?;
            return Ok(true);
        }
        Ok(false)
    }

    /// The owner may stop waiting for a destination. This is legal only
    /// before the request. A delayed decision cannot cancel its successor.
    pub(in crate::shell_transport) fn cancel_waiting(
        &mut self,
        index: usize,
        number: u64,
        store: Option<&mut ContentResourceStore>,
    ) -> Result<(), Errno> {
        let Pilot::Active(t) = &mut self.trial else {
            return Err(Errno::ESTALE);
        };
        if t.uses_store != store.is_some() {
            return Err(Errno::ESTALE);
        }
        let lane = t.lanes.get_mut(index).ok_or(Errno::ESTALE)?;
        let w = lane
            .waiting
            .take_if(|w| w.pending.number == number)
            .ok_or(Errno::ESTALE)?;
        lane.rx.skip_panel_offer();
        if let Some(store) = store {
            store.skip_panel_generation(w.pending.resource);
        }
        self.journal.release_reservation(w.place);
        self.terminal(w.pending, ContentReason::Cancelled, None)
    }
    /// Called following a live custody check. No endpoint may be reused
    /// after expiry, a broken transfer or a change of topology.
    pub(in crate::shell_transport) fn visit_transfer(
        &mut self,
        topology: u64,
        now: Instant,
        now_msec: u64,
        mut store: Option<&mut ContentResourceStore>,
    ) -> Result<Option<Step>, Errno> {
        let Pilot::Active(t) = &mut self.trial else {
            return Ok(None);
        };
        if self.revoked
            || !self.attached
            || topology != t.topology
            || self
                .content_limits
                .as_ref()
                .is_none_or(|c| c.grant != t.grant)
        {
            self.end_transfer();
            return Err(Errno::ESTALE);
        }
        if t.uses_store != store.is_some() {
            self.end_transfer();
            return Err(Errno::ESTALE);
        }
        let Some(p) = t.sent.as_ref() else {
            return self.start_ready(now, now_msec, store);
        };
        let lane = &mut t.lanes[p.index];
        let progress = match store.as_deref_mut() {
            Some(store) => lane.rx.read(store, lane.scope, now),
            None => display::without_store(&mut lane.rx)?.turn(lane.scope, now),
        };
        match progress {
            Ok(step) => Ok(Some(step)),
            Err(e) => self.finish_transfer(topology, Some(e), store),
        }
    }
    /// Publication is separate so the owner can check custody again
    /// after the last read, before it exposes the private destination.
    pub(in crate::shell_transport) fn finish_transfer(
        &mut self,
        topology: u64,
        error: Option<Failure>,
        mut store: Option<&mut ContentResourceStore>,
    ) -> Result<Option<Step>, Errno> {
        let Pilot::Active(t) = &mut self.trial else {
            return Err(Errno::ESTALE);
        };
        if self.revoked
            || !self.attached
            || topology != t.topology
            || self
                .content_limits
                .as_ref()
                .is_none_or(|c| c.grant != t.grant)
        {
            self.end_transfer();
            return Err(Errno::ESTALE);
        }
        let p = t.sent.as_ref().ok_or(Errno::ESTALE)?;
        let lane = &mut t.lanes[p.index];
        if t.uses_store != store.is_some() {
            self.end_transfer();
            return Err(Errno::ESTALE);
        }
        let outcome = match (error, store.as_deref_mut()) {
            (Some(e), _) => Err(e),
            (None, Some(store)) => lane.rx.publish(store, lane.scope),
            (None, None) => display::without_store(&mut lane.rx)?
                .publish(lane.scope)
                .map(|_| Step::Complete),
        };
        t.deadline = None;
        let p = t.sent.take().unwrap();
        if let Err(cause) = outcome {
            // One place per trial, one issued failure ends it. Losing
            // the owner must never block settlement or keep custody.
            let _ = t.report.try_send(TransferFault {
                scope: lane.scope,
                number: p.number,
                cause,
            });
        }
        let waiting = t
            .lanes
            .iter()
            .enumerate()
            .find_map(|(i, l)| l.waiting.as_ref().map(|w| (i, w.pending.number)));
        let reason = match outcome {
            Ok(_) => ContentReason::None,
            Err(Failure::Deadline) => ContentReason::Timeout,
            Err(Failure::Format | Failure::WrongTransfer) => ContentReason::Malformed,
            Err(_) => ContentReason::Incomplete,
        };
        // An uncertain helper may still be reading. Closing the grant
        // abandons its loan. Never emit a reusable source release.
        if t.pull && outcome.is_err() {
            self.journal.release_reservation(p.status);
            self.journal.release_reservation(p.release);
            self.end_transfer();
            return Err(Errno::EIO);
        }
        self.terminal(p, reason, store.as_deref_mut())?;
        if outcome.is_err() {
            // An issued transfer failed. The stream is ambiguous, so
            // settle any unrequested work before retiring the channel.
            if let Some((index, number)) = waiting {
                self.cancel_waiting(index, number, store)?;
            }
            self.end_transfer();
        }
        Ok(outcome.ok())
    }

    fn terminal(
        &mut self,
        p: Pending,
        reason: ContentReason,
        store: Option<&mut ContentResourceStore>,
    ) -> Result<(), Errno> {
        let Pilot::Active(t) = &mut self.trial else {
            return Err(Errno::ESTALE);
        };
        let scope = t.lanes[p.index].scope;
        let record = Loan {
            number: p.number,
            resource: p.resource,
        }
        .status(t.grant, reason, p.extent);
        if let Some(store) = store
            && !store.claim_panel_status(record.transaction, &record.record)
        {
            self.journal.release_reservation(p.status);
            self.journal.release_reservation(p.release);
            self.end_transfer();
            return Err(Errno::ESTALE);
        }
        let status_result = encode_shell_file_resource_status_body(&record)
            .map_err(|_| Errno::EINVAL)
            .and_then(|body| {
                self.journal.append_consuming_reservation(
                    p.status,
                    ShellFileKind::ResourceStatus,
                    &body,
                    false,
                )
            });
        if let Err(e) = status_result {
            self.journal.release_reservation(p.status);
            self.journal.release_reservation(p.release);
            self.end_transfer();
            return Err(e);
        }
        if let Err(e) = self
            .journal
            .append_transfer_event(p.release, |seq| result(t.pull, &p, scope, seq, Err(reason)))
        {
            self.journal.release_reservation(p.release);
            self.end_transfer();
            return Err(e);
        }
        Ok(())
    }
}
fn places(journal: &mut Journal) -> Result<[JournalReservation; 3], Errno> {
    let q = journal.hold_reservation(EVENT).ok_or(Errno::EAGAIN)?;
    let Some(status) = journal.hold_reservation(STATUS) else {
        journal.release_reservation(q);
        return Err(Errno::EAGAIN);
    };
    let Some(release) = journal.hold_reservation(EVENT) else {
        journal.release_reservation(q);
        journal.release_reservation(status);
        return Err(Errno::EAGAIN);
    };
    Ok([q, status, release])
}
