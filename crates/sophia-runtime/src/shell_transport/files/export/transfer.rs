//! Private panel file for a disposable owner. No ordinary negotiation
//! selects it. The owner supplies the channel after the allocations exist.
use super::*;
use crate::private_transfer::PanelBudget;
use crate::private_transfer::{
    Failure, Funding, Grant, Input, Offer, Receiver, Request, Scope, Step, Target,
};
use crate::shell_transport::files::journal::JournalReservation;
use crate::{ContentResourceStore, PanelReceiver, PanelUpload};
use crate::{EngineInstance, WindowImageLayout};
use sophia_9p::unix::Wake;
use sophia_protocol::ContentResourceBegin;
use sophia_protocol::{ContentReason, ContentResourceStatus, Rect, Size, SurfaceId};
use std::io::{self, IoSliceMut, Read};
use std::os::unix::net::UnixStream;

// A Session always has the content store. Only the unit fixture can act
// as a display itself and run the journal without a store.
#[cfg_attr(test, path = "../../../../tests/support/panel_display.rs")]
mod display;

const EVENT: usize = 96;
const STATUS: usize = SHELL_FILE_HEADER_BYTES + 56;
const META: usize = 128;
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

/// The producer knows only the byte stream. There is one outstanding
/// request on it, with separate frame histories for each allocation.
struct Stream(Arc<ChargedSocket>);

// Keep this field order on setup failure as well as normal teardown.
struct ChargedSocket {
    socket: UnixStream,
    _queue: Arc<crate::private_transfer::QueueCharge>,
}

#[cfg(not(feature = "experimental-resident-transfer"))]
pub(in crate::shell_transport) const SUPPLIED_QUEUE: u64 = 128 * 1024;
impl Input for Stream {
    fn try_receive(&mut self, to: &mut [IoSliceMut<'_>]) -> io::Result<usize> {
        (&self.0.socket).read_vectored(to)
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
    pub socket: UnixStream,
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
    opened: bool,
    last: u64,
    generations: std::collections::BTreeMap<u64, (usize, u64)>,
    id_limit: usize,
    uses_store: bool,
    work: Option<sophia_wake::Notifier>,
    chunk_limit: u32,
    sent: Option<Pending>,
    socket: Arc<ChargedSocket>,
    deadline: Option<Instant>,
}
impl Pilot {
    pub(super) fn new(role: &str) -> Self {
        if role == "bar" {
            Self::Eligible
        } else {
            Self::Off(Default::default())
        }
    }
}
fn numbered(magic: &[u8; 4], size: usize, words: &[u64]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(size);
    bytes.extend_from_slice(magic);
    bytes.extend_from_slice(&(size as u32).to_le_bytes());
    for n in words {
        bytes.extend_from_slice(&n.to_le_bytes());
    }
    bytes
}
fn word(b: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(b[at..at + 8].try_into().unwrap())
}
fn int(b: &[u8], at: usize) -> i32 {
    i32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}
fn result(p: &Pending, scope: Scope, seq: u64, event: Result<Request, ContentReason>) -> Vec<u8> {
    let mut b = numbered(
        if event.is_err() { b"ST1R" } else { b"ST1Q" },
        EVENT,
        &[
            scope.connection,
            scope.grant,
            scope.channel,
            seq,
            p.number,
            p.resource.id,
            p.resource.generation,
        ],
    );
    match event {
        Err(reason) => {
            b.resize(88, 0);
            b.extend_from_slice(&(reason as u64).to_le_bytes());
        }
        Ok(request) => {
            let r = request.area;
            for v in [r.x, r.y, r.width, r.height] {
                b.extend_from_slice(&v.to_le_bytes())
            }
            b.extend_from_slice(&(request.bytes as u64).to_le_bytes());
            b.resize(EVENT, 0);
        }
    }
    b
}

impl ShellFiles {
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
    pub(in crate::shell_transport) fn transfer_interest(&self) -> Option<(&UnixStream, Instant)> {
        let Pilot::Active(t) = &self.trial else {
            return None;
        };
        Some((&t.socket.socket, t.deadline?))
    }

    /// A test owner has already selected the content profile. No revision
    /// or image capability in a real hello discloses this file.
    pub(in crate::shell_transport) fn supply_transfer(
        &mut self,
        s: Supplied,
    ) -> Result<(), SupplyError> {
        let limits = self.content_limits.as_ref().ok_or(Errno::EACCES)?;
        let count = s.sites.len();
        if !matches!(self.trial, Pilot::Eligible)
            || self.revoked
            || !self.attached
            || !self.negotiated
            || !supports_transfer(self.capabilities)
            || self.image.is_some()
            || self.image_revision != 0
            || !self.content
            || limits.grant != s.grant
            || self.epoch != s.grant.connection_epoch
            || s.channel == 0
            || s.topology == 0
            || !matches!(count, 1 | 2)
            || (limits.max_outputs as usize) < count
            || (limits.max_allocations_total as usize) < count
            || limits.pixel_format_mask & 1 == 0
        {
            return Err(Errno::EACCES.into());
        }
        if let [a, b] = s.sites.as_slice()
            && (a.output[0] == b.output[0]
                || a.allocation[0] == b.allocation[0]
                || a.target == b.target)
        {
            return Err(Errno::EINVAL.into());
        }
        let stream = s.socket;
        #[cfg(feature = "experimental-resident-transfer")]
        let stream_bytes =
            crate::private_transfer::PanelPlan::queue(&stream).map_err(|_| Errno::EIO)?;
        #[cfg(not(feature = "experimental-resident-transfer"))]
        let stream_bytes = SUPPLIED_QUEUE;
        stream.set_nonblocking(true).map_err(|_| Errno::EIO)?;
        #[cfg(not(test))]
        if s.store_engine.is_none() {
            return Err(Errno::EACCES.into());
        }
        let mut lanes = Vec::with_capacity(count);
        let mut discovery = numbered(
            b"ST1D",
            40 + 48 * count,
            &[
                self.epoch,
                s.grant.content_grant_epoch,
                s.channel,
                s.topology,
            ],
        );
        let engine = s
            .store_engine
            .or_else(EngineInstance::next)
            .ok_or(Errno::ENOSPC)?;
        let grants = s
            .sites
            .iter()
            .map(|site| {
                let Size { width, height } = site.size;
                if width <= 0
                    || height <= 0
                    || width as u32 > limits.max_width_px
                    || height as u32 > limits.max_height_px
                    || site.scale.contains(&0)
                    || site.output.contains(&0)
                    || site.allocation.contains(&0)
                    || !site.target.is_valid()
                {
                    return Err(Errno::EINVAL);
                }
                let capacity = (width as usize)
                    .checked_mul(height as usize)
                    .and_then(|n| n.checked_mul(4))
                    .ok_or(Errno::EINVAL)?;
                if capacity as u64 > limits.max_resource_bytes {
                    return Err(Errno::EINVAL);
                }
                for v in site
                    .allocation
                    .into_iter()
                    .chain(site.output)
                    .chain([width as u64, height as u64])
                {
                    discovery.extend_from_slice(&v.to_le_bytes());
                }
                let scope = Scope {
                    connection: self.epoch,
                    grant: s.grant.content_grant_epoch,
                    channel: s.channel,
                    target: Target::Component(site.target),
                };
                Ok(Grant {
                    scope,
                    capacity,
                    max_width: width,
                    max_height: height,
                    queue_bytes: stream_bytes,
                })
            })
            .collect::<Result<Vec<_>, _>>()?;
        // Check the whole channel before reserving storage or return places.
        // Split only after both budgets agree. An unfinished attempt rolls back.
        let mut sources = s
            .budget
            .sources
            .reserve(count as u64)
            .map_err(|_| Errno::ENOSPC)?;
        let failure = |cause| match cause {
            Failure::Unbacked => Errno::EIO,
            Failure::Invalid => Errno::EINVAL,
            _ => Errno::ENOSPC,
        };
        #[cfg(feature = "experimental-resident-transfer")]
        let funds = match grants.as_slice() {
            [a] => Vec::from(
                Funding::resident([*a], &s.budget.bytes, s.prepaid.as_ref()).map_err(failure)?,
            ),
            [a, b] => Vec::from(
                Funding::resident([*a, *b], &s.budget.bytes, s.prepaid.as_ref())
                    .map_err(failure)?,
            ),
            _ => return Err(Errno::EINVAL.into()),
        };
        #[cfg(not(feature = "experimental-resident-transfer"))]
        let funds = match grants.as_slice() {
            [a] => Vec::from(
                Funding::supplied([*a], &s.budget.bytes, s.prepaid.as_ref()).map_err(failure)?,
            ),
            [a, b] => Vec::from(
                Funding::supplied([*a, *b], &s.budget.bytes, s.prepaid.as_ref())
                    .map_err(failure)?,
            ),
            _ => return Err(Errno::EINVAL.into()),
        };
        let stream = Arc::new(ChargedSocket {
            socket: stream,
            _queue: funds[0].queue.clone(),
        });
        let mut prepared = Vec::with_capacity(count);
        for (site, mut lane) in s.sites.into_iter().zip(funds) {
            lane.source = Some(sources.split(1).ok_or(Errno::EINVAL)?);
            let scope = lane.grant.scope;
            let wake = s.wake.clone();
            let work = s.work.clone();
            let notify = move || match &work {
                Some(n) => n.notify(),
                None => wake.wake(),
            };
            // The resident experiment either gets both allocations or fails
            // setup. A supplied receipt is a different test build.
            #[cfg(feature = "experimental-resident-transfer")]
            let result = Receiver::resident_on(Stream(stream.clone()), lane, notify);
            #[cfg(not(feature = "experimental-resident-transfer"))]
            let result = Receiver::from_supplied(
                Stream(stream.clone()),
                lane,
                |buf| {
                    buf.fill(0);
                    buf.len()
                },
                notify,
            );
            prepared.push((site, scope, result.map_err(failure)?));
        }
        #[cfg(feature = "experimental-resident-transfer")]
        Receiver::pin_panel(prepared.iter_mut().map(|(_, _, rx)| rx))
            .map_err(SupplyError::Registration)?;
        for (site, scope, rx) in prepared {
            let rx = PanelReceiver::new(rx, scope, engine).map_err(|_| Errno::EINVAL)?;
            #[cfg(feature = "experimental-panel-transfer")]
            let rx = {
                let mut rx = rx;
                rx.work = s.work.clone();
                rx
            };
            lanes.push(Lane {
                site,
                scope,
                rx,
                frame: 0,
                waiting: None,
            });
        }
        self.trial = Pilot::Active(Box::new(Transfer {
            report: s.report,
            grant: s.grant,
            channel: s.channel,
            topology: s.topology,
            lanes,
            display: Default::default(),
            discovery,
            opened: false,
            last: 0,
            generations: Default::default(),
            id_limit: limits.max_resource_ids as usize,
            uses_store: s.store_engine.is_some(),
            work: s.work,
            chunk_limit: limits.max_chunk_bytes,
            sent: None,
            socket: stream,
            deadline: None,
        }));
        Ok(())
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
        if !t.opened {
            return Err(Errno::EACCES);
        }
        if b.len() != META || &b[..4] != b"ST1O" || int(b, 4) != META as i32 {
            return Err(Errno::EINVAL);
        }
        if word(b, 8) != self.epoch
            || word(b, 16) != t.grant.content_grant_epoch
            || word(b, 24) != t.channel
            || word(b, 88) != t.topology
        {
            return Err(Errno::ESTALE);
        }
        let number = word(b, 32);
        let resource = ContentResourceId {
            id: word(b, 40),
            generation: word(b, 48),
        };
        if number == 0 || resource.id == 0 || resource.generation == 0 {
            return Err(Errno::EINVAL);
        }
        if number <= t.last {
            return Err(EALREADY);
        }
        let index = t
            .lanes
            .iter()
            .position(|lane| {
                lane.site.allocation == [word(b, 56), word(b, 64)]
                    && lane.site.output == [word(b, 72), word(b, 80)]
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
        if size.width != int(b, 96)
            || size.height != int(b, 100)
            || int(b, 104) != size.width * 4
            || int(b, 108) != 1
        {
            return Err(Errno::EINVAL);
        }
        let frame = lane.frame.checked_add(1).ok_or(Errno::ENOSPC)?;
        let layout = WindowImageLayout {
            frame,
            size,
            stride: size.width as u32 * 4,
            format: 1,
        };
        let extent = layout.bytes().ok_or(Errno::EINVAL)? as u64;
        let damage = Rect {
            x: int(b, 112),
            y: int(b, 116),
            width: int(b, 120),
            height: int(b, 124),
        };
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
                result(&w.pending, lane.scope, seq, Ok(request))
            }) {
                self.end_transfer();
                return Err(e);
            }
            t.deadline = Some(offer.deadline);
            t.sent = Some(lane.waiting.take().unwrap().pending);
            return Ok(Some(Step::Progress));
        }
        Ok(state)
    }

    /// The owner may stop waiting for a destination. This is legal only
    /// before the request. A delayed decision cannot cancel its successor.
    pub(in crate::shell_transport) fn cancel_waiting(
        &mut self,
        index: usize,
        number: u64,
    ) -> Result<(), Errno> {
        let Pilot::Active(t) = &mut self.trial else {
            return Err(Errno::ESTALE);
        };
        let lane = t.lanes.get_mut(index).ok_or(Errno::ESTALE)?;
        let w = lane
            .waiting
            .take_if(|w| w.pending.number == number)
            .ok_or(Errno::ESTALE)?;
        lane.rx.skip_panel_offer();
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
        self.terminal(p, reason, store)?;
        if outcome.is_err() {
            // An issued transfer failed. The stream is ambiguous, so
            // settle any unrequested work before retiring the channel.
            if let Some((index, number)) = waiting {
                self.cancel_waiting(index, number)?;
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
        let status = ContentResourceStatus {
            grant: t.grant,
            resource: p.resource,
            status: match reason {
                ContentReason::None => 2,
                ContentReason::Cancelled => 4,
                _ => 3,
            },
            reason: reason as u16,
            next_ordinal: 0,
            admitted_bytes: if reason == ContentReason::None {
                p.extent
            } else {
                0
            },
        };
        let record = ShellFileTransactionRecord {
            transaction: TransactionId::from_raw(p.number),
            record: ShellContentRecord::ResourceStatus(status),
        };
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
            .append_transfer_event(p.release, |seq| result(&p, scope, seq, Err(reason)))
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
