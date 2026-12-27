//! One window's pixel ring and frames: the records of its ring file and
//! `frames`, their order and their checks. It touches no memory. Session does
//! that as [`PixelWork`] asks, and says here how it went.
//! Contract: `docs/sophia-shared-pixel-memory.md`.
//!
//! shortcut: one fresh ring for each window, which cannot be given back while
//! the window lives. RingReturn, RingDiscard of a ready ring and a second
//! RingRequest answer EAGAIN. Lift this before a window may change its size.
use std::collections::{BTreeSet, VecDeque};

use sophia_9p::Errno;
use sophia_protocol::application_files::WindowName;
use sophia_protocol::pixel_ring::{
    Checked, Damage, Epochs, Family, FrameOffer, Outcome, OutcomeCause, OutcomeResult, PixelFormat,
    Presented, PresentedResult, Record, Released, RingClosed, RingClosedReason, RingGeometry,
    RingGranted, RingLayout, RingReady, RingRef, RingRefused, RingRefusedReason, RingRequest,
    RingSource, Role, SlotUse, v2, window_target,
};

use super::configures::{Configures, Sized};
use super::pixel_channel::{ChannelState, PixelGrant};

/// The bytes of a ring record in the version of the grant.
macro_rules! encode {
    ($grant:expr, $record:expr) => {
        match $grant.guarantees() {
            None => Checked::new(Role::Application, $record).map(|record| record.encode()),
            Some(_) => v2::Checked::new(Role::Application, $record).map(|record| record.encode()),
        }
    };
}

/// A control record, which has the same fields in both versions.
enum Control {
    Request(RingRequest),
    Mapped(Epochs, RingRef),
    Discard(Epochs, RingRef),
    Return(Epochs, RingRef),
}

impl Control {
    /// Never tries the other version.
    fn decode(grant: &PixelGrant, data: &[u8]) -> Option<Self> {
        macro_rules! decode {
            ($record:path) => {{
                use $record as Record;
                match Record::decode(Role::Application, Family::Control, data).ok()? {
                    Record::RingRequest(request) => Some(Self::Request(*request)),
                    Record::RingMapped(record) => Some(Self::Mapped(record.epochs, record.ring)),
                    Record::RingDiscard(record) => Some(Self::Discard(record.epochs, record.ring)),
                    Record::RingReturn(record) => Some(Self::Return(record.epochs, record.ring)),
                    _ => None,
                }
            }};
        }
        match grant.guarantees() {
            None => decode!(sophia_protocol::pixel_ring::Record),
            Some(_) => decode!(sophia_protocol::pixel_ring::v2::Record),
        }
    }
}

pub(super) const EALREADY: Errno = Errno(114);
pub(super) const RING_RECORD_BYTES: usize = 120;
pub(super) const FRAME_RECORD_BYTES: usize = 80;

/// What Session has to do for an application with images, in this order.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PixelWork {
    /// A window without a size. Give it one with `configure`.
    Opened(WindowName),
    /// Its ring and its images end with it.
    Closed(WindowName),
    /// Reserve and create the source, send it in one image channel packet with
    /// `RingWork::source`, then call `ring_created`.
    Create(RingWork),
    /// The application has its mapping. Protect and map the source, then call
    /// `ring_secured`.
    Secure(RingWork),
    /// Drop the source of a ring that never became ready, or was closed.
    End(RingWork),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RingWork {
    pub window: WindowName,
    pub ring: RingRef,
    pub geometry: RingGeometry,
}

impl RingWork {
    pub fn layout(&self) -> RingLayout {
        self.geometry
            .layout(Role::Application)
            .expect("checked when it was granted")
    }

    /// The bytes that travel with the one handle.
    pub fn source(&self, grant: &PixelGrant) -> Vec<u8> {
        let source = RingSource {
            epochs: grant.channel().epochs,
            ring: self.ring,
            geometry: self.geometry,
        };
        encode!(grant, source).expect("checked when it was granted")
    }
}

/// One offered frame that Session is to copy now, whole.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FrameCopy {
    pub ring: RingRef,
    pub frame: u64,
    /// The slot's first byte in the source. Its pixels follow its header.
    pub slot: u64,
    pub generation: u64,
    pub width: u32,
    pub height: u32,
    pub format: PixelFormat,
    /// What changed since the offer that was taken before this one.
    pub damage: Damage,
    /// An unread offer was superseded in between. `damage` has its change too.
    pub skipped: bool,
}

#[derive(Clone, Copy)]
struct Offer {
    frame: u64,
    size: Sized,
    copy: FrameCopy,
    source: SlotUse,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum Stage {
    Creating,
    Granted,
    Securing,
    Ready,
}

#[derive(Clone, Copy, Default)]
struct Slot {
    generation: u64,
    /// From an admitted offer until its Released is read.
    used: bool,
}

struct Ring {
    work: RingWork,
    request: u64,
    format: PixelFormat,
    stage: Stage,
    due: u64,
    slots: [Slot; 4],
}

/// A `frames` record that waits to be read. Its serial is given on reading.
#[derive(Clone, Copy)]
enum Told {
    Outcome(u64, OutcomeResult),
    Released(SlotUse),
    Presented(u64, PresentedResult),
}

#[derive(Default)]
pub(super) struct WindowPixels {
    pub(super) ring_open: bool,
    pub(super) frames_open: bool,
    /// The last record accepted through the file that is open now.
    last_control: Vec<u8>,
    last_offer: Vec<u8>,
    last_request: u64,
    last_frame: u64,
    ring: Option<Ring>,
    sequence: u64,
    ring_events: VecDeque<Vec<u8>>,
    serial: u64,
    frame_events: VecDeque<Told>,
    /// Admitted and not taken, oldest first.
    offers: VecDeque<Offer>,
    copying: Option<Offer>,
    /// An offer of another size was refused unread, so the next copy counts as
    /// changed everywhere.
    whole_next: bool,
    /// Accepted frames whose Presented is owed.
    accepted: BTreeSet<u64>,
}

impl WindowPixels {
    pub(super) fn close_ring_file(&mut self) {
        self.ring_open = false;
        self.last_control.clear();
    }

    pub(super) fn close_frames_file(&mut self) {
        self.frames_open = false;
        self.last_offer.clear();
    }

    pub(super) fn read_ring(&mut self) -> Option<Vec<u8>> {
        self.ring_events.pop_front()
    }

    pub(super) fn read_frames(&mut self) -> Option<Vec<u8>> {
        let told = self.frame_events.pop_front()?;
        self.serial += 1;
        let (serial, role) = (self.serial, Role::Application);
        let record = match told {
            Told::Outcome(frame, result) => Checked::new(
                role,
                Outcome {
                    serial,
                    frame,
                    result,
                },
            )
            .map(Record::from),
            Told::Released(source) => {
                if let Some(ring) = &mut self.ring
                    && ring.work.ring.id == u64::from(source.ring)
                {
                    ring.slots[source.slot as usize].used = false;
                }
                Checked::new(role, Released { serial, source }).map(Record::from)
            }
            Told::Presented(frame, result) => Checked::new(
                role,
                Presented {
                    serial,
                    frame,
                    result,
                },
            )
            .map(Record::from),
        };
        Some(record.expect("made from a checked offer").encode())
    }

    /// One control record. `next_ring` is above every ring of the connection.
    pub(super) fn control(
        &mut self,
        (grant, channel): (&PixelGrant, ChannelState),
        window: WindowName,
        next_ring: &mut u32,
        now: u64,
        data: &[u8],
    ) -> Result<Option<PixelWork>, Errno> {
        let record = Control::decode(grant, data).ok_or(Errno::EINVAL)?;
        let (epochs, named) = match &record {
            Control::Request(request) => {
                if window_target(window.as_bytes()) != Ok(request.target) {
                    return Err(Errno::EINVAL);
                }
                (request.epochs, None)
            }
            Control::Mapped(epochs, ring)
            | Control::Return(epochs, ring)
            | Control::Discard(epochs, ring) => (*epochs, Some(*ring)),
        };
        let current = self.ring.as_ref().map(|ring| ring.work.ring);
        if epochs != grant.channel().epochs
            || matches!(channel, ChannelState::Closed(_))
            || named.is_some() && named != current
        {
            return Err(Errno::ESTALE);
        }
        if data == self.last_control {
            return Ok(None);
        }
        let work = match (&record, self.ring.as_mut()) {
            (Control::Request(request), _) => {
                Some(self.request((grant, channel), window, next_ring, now, request)?)
            }
            (Control::Mapped(..), Some(ring)) => match ring.stage {
                Stage::Creating => return Err(Errno::EAGAIN),
                Stage::Granted => {
                    ring.stage = Stage::Securing;
                    Some(PixelWork::Secure(ring.work))
                }
                Stage::Securing | Stage::Ready => return Err(EALREADY),
            },
            (Control::Discard(..), Some(ring)) if ring.stage != Stage::Ready => {
                self.refuse(grant, RingRefusedReason::Cancelled)
            }
            _ => return Err(Errno::EAGAIN),
        };
        data.clone_into(&mut self.last_control);
        Ok(work)
    }

    fn request(
        &mut self,
        (grant, channel): (&PixelGrant, ChannelState),
        window: WindowName,
        next_ring: &mut u32,
        now: u64,
        request: &RingRequest,
    ) -> Result<PixelWork, Errno> {
        if request.request <= self.last_request {
            return Err(EALREADY);
        }
        if request.returned.is_some() {
            return Err(Errno::ESTALE);
        }
        if channel != ChannelState::Open {
            return Err(Errno::EAGAIN);
        }
        let limits = grant.channel();
        if request.geometry.capacity > limits.max_slot_bytes {
            return Err(Errno::EINVAL);
        }
        if self.ring.is_some() || !self.ring_events.is_empty() {
            return Err(Errno::EAGAIN);
        }
        let after = next_ring.checked_add(1).ok_or(Errno::EAGAIN)?;
        let number = u64::from(std::mem::replace(next_ring, after));
        let work = RingWork {
            window,
            ring: RingRef {
                id: number,
                generation: number,
            },
            geometry: RingGeometry {
                slots: request.geometry.slots.min(limits.max_slots),
                capacity: request.geometry.capacity,
            },
        };
        self.last_request = request.request;
        self.ring = Some(Ring {
            work,
            request: request.request,
            format: request.format,
            stage: Stage::Creating,
            due: now.saturating_add(u64::from(limits.validation_timeout_ms) * 1000),
            slots: Default::default(),
        });
        Ok(PixelWork::Create(work))
    }

    /// The ring at this stage, if it is still the one that Session means.
    fn at(&mut self, ring: RingRef, stage: Stage) -> Option<&mut Ring> {
        self.ring
            .as_mut()
            .filter(|current| current.work.ring == ring && current.stage == stage)
    }

    fn next_sequence(&mut self) -> u64 {
        self.sequence += 1;
        self.sequence
    }

    fn tell_ring(&mut self, record: Result<Vec<u8>, sophia_protocol::pixel_ring::PixelRingError>) {
        let record = record.expect("made from a checked request");
        self.ring_events.push_back(record);
    }

    /// Ends a ring that is not ready.
    fn refuse(&mut self, grant: &PixelGrant, reason: RingRefusedReason) -> Option<PixelWork> {
        let ring = self.ring.take()?;
        let sequence = self.next_sequence();
        let granted = ring.stage != Stage::Creating;
        self.tell_ring(encode!(
            grant,
            RingRefused {
                epochs: grant.channel().epochs,
                ring: granted.then_some(ring.work.ring),
                sequence,
                request: ring.request,
                reason,
            }
        ));
        Some(PixelWork::End(ring.work))
    }

    /// The source exists and was sent, or the request is refused. False if the
    /// ring has ended meanwhile: drop the source.
    pub(super) fn created(
        &mut self,
        grant: &PixelGrant,
        ring: RingRef,
        now: u64,
        created: Result<(), RingRefusedReason>,
    ) -> bool {
        let Some(current) = self.at(ring, Stage::Creating) else {
            return false;
        };
        let late = (now >= current.due).then_some(RingRefusedReason::Deadline);
        if let Some(reason) = created.err().or(late) {
            self.refuse(grant, reason);
            return false;
        }
        current.stage = Stage::Granted;
        let (work, request, format) = (current.work, current.request, current.format);
        let sequence = self.next_sequence();
        let geometry = work.geometry;
        let epochs = grant.channel().epochs;
        let role = Role::Application;
        self.tell_ring(match grant.guarantees() {
            None => Checked::new(
                role,
                RingGranted {
                    epochs,
                    ring,
                    sequence,
                    request,
                    geometry,
                    format,
                    reader_cannot_write: false,
                    reused: false,
                },
            )
            .map(|record| record.encode()),
            Some(guarantees) => v2::Checked::new(
                role,
                v2::RingGranted {
                    epochs,
                    ring,
                    sequence,
                    request,
                    geometry,
                    format,
                    guarantees,
                    reused: false,
                },
            )
            .map(|record| record.encode()),
        });
        true
    }

    /// The source is protected and mapped, or the ring is refused. False if
    /// the ring did not become ready: drop the source.
    pub(super) fn secured(
        &mut self,
        grant: &PixelGrant,
        ring: RingRef,
        now: u64,
        secured: Result<(), RingRefusedReason>,
    ) -> bool {
        let Some(current) = self.at(ring, Stage::Securing) else {
            return false;
        };
        let late = (now >= current.due).then_some(RingRefusedReason::Deadline);
        if let Some(reason) = secured.err().or(late) {
            self.refuse(grant, reason);
            return false;
        }
        current.stage = Stage::Ready;
        let request = current.request;
        let sequence = self.next_sequence();
        self.tell_ring(encode!(
            grant,
            RingReady {
                epochs: grant.channel().epochs,
                ring,
                sequence,
                request,
            }
        ));
        true
    }

    pub(super) fn expire(&mut self, grant: &PixelGrant, now: u64) -> Option<PixelWork> {
        self.ring
            .as_ref()
            .filter(|ring| ring.stage != Stage::Ready && now >= ring.due)?;
        self.refuse(grant, RingRefusedReason::Deadline)
    }

    /// The image grant or the channel has ended. Accepted frames stay.
    pub(super) fn end_grant(&mut self, grant: &PixelGrant) -> Option<PixelWork> {
        if self.ring.as_ref()?.stage != Stage::Ready {
            return self.refuse(grant, RingRefusedReason::Cancelled);
        }
        for offer in self.copying.take().into_iter().chain(self.offers.drain(..)) {
            self.frame_events.push_back(Told::Outcome(
                offer.frame,
                OutcomeResult::Refused(OutcomeCause::Cancelled),
            ));
        }
        let ring = self.ring.take()?;
        let sequence = self.next_sequence();
        self.tell_ring(encode!(
            grant,
            RingClosed {
                epochs: grant.channel().epochs,
                ring: ring.work.ring,
                sequence,
                reason: RingClosedReason::GrantEnded,
            }
        ));
        Some(PixelWork::End(ring.work))
    }

    /// One Offer. The order of the checks is the contract's. `sent` is the
    /// highest serial that `events` has sent.
    pub(super) fn offer(
        &mut self,
        grant: &PixelGrant,
        sizes: &Configures,
        sent: u64,
        data: &[u8],
    ) -> Result<(), Errno> {
        let record = Record::decode(Role::Application, Family::Frames, data);
        let Ok(Record::FrameOffer(offer)) = record else {
            return Err(Errno::EINVAL);
        };
        let ring = self
            .ring
            .as_mut()
            .filter(|ring| {
                ring.stage != Stage::Creating && ring.work.ring.id == u64::from(offer.source.ring)
            })
            .ok_or(Errno::ESTALE)?;
        if data == self.last_offer {
            return Ok(());
        }
        if offer.frame <= self.last_frame {
            return Err(EALREADY);
        }
        if ring.stage != Stage::Ready {
            return Err(Errno::EAGAIN);
        }
        if offer.source.slot >= ring.work.geometry.slots {
            return Err(Errno::EINVAL);
        }
        let slot = &mut ring.slots[offer.source.slot as usize];
        if offer.source.generation <= slot.generation {
            return Err(EALREADY);
        }
        if offer.configure > sent {
            return Err(Errno::EINVAL);
        }
        let size = sizes.live(offer.configure).ok_or(Errno::ESTALE)?;
        let bytes = u64::from(offer.width)
            .checked_mul(u64::from(offer.height))
            .and_then(|area| area.checked_mul(4));
        let limits = grant.channel();
        if (u64::from(offer.width), u64::from(offer.height)) != (size.width, size.height)
            || offer.width > limits.max_width
            || offer.height > limits.max_height
            || bytes.is_none_or(|bytes| bytes > ring.work.geometry.capacity)
        {
            return Err(Errno::EINVAL);
        }
        let answered = sizes.answered_serial();
        if !damage_is_valid(&offer, answered != offer.configure) {
            return Err(Errno::EINVAL);
        }
        if slot.used {
            return Err(Errno::EAGAIN);
        }
        *slot = Slot {
            generation: offer.source.generation,
            used: true,
        };
        let layout = ring.work.layout();
        let mut admitted = Offer {
            frame: offer.frame,
            size,
            source: offer.source,
            copy: FrameCopy {
                ring: ring.work.ring,
                frame: offer.frame,
                slot: layout
                    .slot_offset(offer.source.slot)
                    .expect("the slot is below the count"),
                generation: offer.source.generation,
                width: offer.width,
                height: offer.height,
                format: ring.format,
                damage: offer.damage,
                skipped: false,
            },
        };
        self.last_frame = offer.frame;
        data.clone_into(&mut self.last_offer);
        if let Some(older) = self.superseded(offer.configure, answered) {
            admitted.copy.damage = union(older.copy.damage, admitted.copy.damage);
            admitted.copy.skipped = true;
            self.settle(&older, OutcomeResult::Superseded);
        }
        self.offers.push_back(admitted);
        Ok(())
    }

    /// Takes the unread offer that a new one for this Configure replaces. The
    /// first answer to a Configure is never replaced.
    fn superseded(&mut self, configure: u64, answered: u64) -> Option<Offer> {
        let same = |offer: &&Offer| offer.size.serial == configure;
        let last = self.offers.back().filter(same)?.frame;
        let first = self.copying.iter().chain(&self.offers).find(same)?.frame;
        if answered != configure && first == last {
            return None;
        }
        self.offers.pop_back()
    }

    fn settle(&mut self, offer: &Offer, result: OutcomeResult) {
        self.frame_events
            .push_back(Told::Outcome(offer.frame, result));
        self.frame_events.push_back(Told::Released(offer.source));
    }

    /// The next frame to copy. One window copies one at a time. Ask only with
    /// a private image at hand: from now on nothing newer replaces the offer.
    pub(super) fn take_copy(&mut self, sizes: &Configures) -> Option<FrameCopy> {
        if self.copying.is_some() {
            return None;
        }
        while let Some(offer) = self.offers.pop_front() {
            if offer.size.serial < sizes.answered_serial() {
                self.settle(&offer, OutcomeResult::Refused(OutcomeCause::Cancelled));
                self.whole_next = true;
                continue;
            }
            self.copying = Some(offer);
            let mut copy = offer.copy;
            if std::mem::take(&mut self.whole_next) {
                copy.damage = Damage {
                    x: 0,
                    y: 0,
                    width: copy.width,
                    height: copy.height,
                };
            }
            return Some(copy);
        }
        None
    }

    /// How the copy went. True: the frame is accepted, and the image goes to
    /// Engine now. False: it is no frame of this window any more.
    pub(super) fn copied(
        &mut self,
        sizes: &mut Configures,
        frame: u64,
        result: Result<(), OutcomeCause>,
    ) -> bool {
        let Some(offer) = self.copying.take_if(|offer| offer.frame == frame) else {
            return false;
        };
        match result {
            Ok(()) => {
                sizes.accepted(offer.size);
                self.accepted.insert(frame);
                self.settle(&offer, OutcomeResult::Accepted);
                true
            }
            Err(cause) => {
                self.settle(&offer, OutcomeResult::Refused(cause));
                false
            }
        }
    }

    /// The end of an accepted frame. False if it was told before.
    pub(super) fn presented(&mut self, frame: u64, result: PresentedResult) -> bool {
        let owed = self.accepted.remove(&frame);
        if owed {
            self.frame_events.push_back(Told::Presented(frame, result));
        }
        owed
    }
}

fn damage_is_valid(offer: &FrameOffer, whole: bool) -> bool {
    let damage = offer.damage;
    let inside = |start: u32, length: u32, side: u32| {
        u64::from(start) + u64::from(length) <= u64::from(side)
    };
    inside(damage.x, damage.width, offer.width)
        && inside(damage.y, damage.height, offer.height)
        && (!whole || (damage.width, damage.height) == (offer.width, offer.height))
}

/// The smallest rectangle around both. Both lie inside one image.
fn union(a: Damage, b: Damage) -> Damage {
    let empty = |damage: &Damage| damage.width == 0 || damage.height == 0;
    if empty(&a) {
        return b;
    }
    if empty(&b) {
        return a;
    }
    let (x, y) = (a.x.min(b.x), a.y.min(b.y));
    Damage {
        x,
        y,
        width: (a.x + a.width).max(b.x + b.width) - x,
        height: (a.y + a.height).max(b.y + b.height) - y,
    }
}
