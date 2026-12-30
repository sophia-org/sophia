//! One window's pixel ring and frames: the records of its ring file and
//! `frames`, their order and their checks. It touches no memory. Session does
//! that as [`PixelWork`] asks, and says here how it went.
//! Contract: `docs/sophia-shared-pixel-memory.md`.
//!
//! A second ring may follow a ready one. The older then takes no more offers,
//! and ends once the application gives it back or discards it and its last offer
//! is settled.
//!
//! shortcut: a request that does not fit now is refused at once. The contract
//! would let it wait until its deadline.
use std::collections::{BTreeSet, VecDeque};

use sophia_9p::Errno;
use sophia_protocol::application_files::WindowName;
use sophia_protocol::pixel_ring::{
    Checked, Damage, Epochs, Family, FrameOffer, Outcome, OutcomeCause, OutcomeResult, PixelFormat,
    Presented, PresentedResult, Record, Released, RingClosed, RingClosedReason, RingGeometry,
    RingGranted, RingLayout, RingReady, RingRef, RingRefused, RingRefusedReason, RingRequest,
    RingSource, Role, SlotUse, v2, window_target,
};

use super::accepted::{Accepted, Unwanted};
use super::configures::{Configures, Sized};
use super::pixel_channel::{ChannelState, PixelGrant};
use super::returned::Rings;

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
/// Rings of a window that exist or whose records are still owed.
const MAX_RINGS: usize = 2;

/// What Session has to do for an application with images, in this order.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PixelWork {
    /// A window without a size. Give it one with `configure`.
    Opened(WindowName),
    /// Its rings and its images end with it.
    Closed(WindowName),
    /// Reserve and create the source, send it in one image channel packet with
    /// `RingWork::source`, then call `ring_created`.
    Create(RingWork),
    /// Reserve images for a ring in the source that is kept under `returned`.
    /// Then call `ring_created`. Nothing is sent.
    Reuse { work: RingWork, returned: RingRef },
    /// The application has its mapping. Protect and map the source, then call
    /// `ring_secured`.
    Secure(RingWork),
    /// Keep the handle of this ring's source under the name `returned`, and
    /// drop the view of it.
    Keep { work: RingWork, returned: RingRef },
    /// Drop the source of this ring, in use or kept.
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

/// How the application gave up a ready ring.
#[derive(Clone, Copy, Eq, PartialEq)]
enum GivenUp {
    Returned,
    Discarded,
}

/// What the rings of a window share with those of its connection.
pub(super) struct Shared<'a> {
    pub grant: &'a PixelGrant,
    pub channel: ChannelState,
    pub rings: &'a mut Rings,
    pub work: &'a mut VecDeque<PixelWork>,
    pub now: u64,
}

struct Ring {
    work: RingWork,
    /// The returned memory that it is to use, until it is ready.
    claim: Option<RingRef>,
    /// A newer ring of the window has become ready.
    replaced: bool,
    given_up: Option<GivenUp>,
    request: u64,
    format: PixelFormat,
    stage: Stage,
    due: u64,
    slots: [Slot; 4],
}

impl Ring {
    /// It never became ready. `good`: memory that it had claimed is returned
    /// again.
    fn withdraw(self, good: bool, rings: &mut Rings, work: &mut VecDeque<PixelWork>) {
        let claimed = self.claim.and_then(|ring| rings.returned(ring));
        work.push_back(match (claimed, self.claim) {
            (Some(memory), Some(returned)) if good => {
                memory.claimed = false;
                PixelWork::Keep {
                    work: self.work,
                    returned,
                }
            }
            (_, claim) => {
                if let Some(ring) = claim {
                    rings.forget(ring);
                }
                PixelWork::End(self.work)
            }
        });
    }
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
    /// Oldest first. At most one is not ready.
    rings: Vec<Ring>,
    sequence: u64,
    /// Unread records, each with the number of its ring.
    ring_events: VecDeque<(u64, Vec<u8>)>,
    serial: u64,
    frame_events: VecDeque<(u64, Told)>,
    /// Admitted and not taken, oldest first.
    offers: VecDeque<Offer>,
    copying: Option<Offer>,
    /// An offer of another size was refused unread, so the next copy counts as
    /// changed everywhere.
    whole_next: bool,
    accepted: Accepted,
}

impl WindowPixels {
    #[cfg(any(test, feature = "native-pixel-pull"))]
    pub(super) fn requested_ring(&self) -> bool {
        self.last_request != 0
    }

    pub(super) fn close_ring_file(&mut self) {
        self.ring_open = false;
        self.last_control.clear();
    }

    pub(super) fn close_frames_file(&mut self) {
        self.frames_open = false;
        self.last_offer.clear();
    }

    pub(super) fn read_ring(&mut self) -> Option<Vec<u8>> {
        self.ring_events.pop_front().map(|(_, record)| record)
    }

    pub(super) fn read_frames(&mut self) -> Option<Vec<u8>> {
        let (_, told) = self.frame_events.pop_front()?;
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
                let id = u64::from(source.ring);
                // Its ring may have ended, and its memory may be another ring's.
                if let Some(ring) = self.rings.iter_mut().find(|ring| ring.work.ring.id == id) {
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

    /// The rings that a record may name. A discard uses up its ring's name.
    pub(super) fn named(&self) -> impl Iterator<Item = RingRef> {
        let named = |ring: &&Ring| {
            ring.stage != Stage::Creating && ring.given_up != Some(GivenUp::Discarded)
        };
        self.rings.iter().filter(named).map(|ring| ring.work.ring)
    }

    /// One control record. `live` are the rings that the windows of this
    /// connection may name now.
    pub(super) fn control(
        &mut self,
        shared: &mut Shared<'_>,
        live: &[RingRef],
        window: WindowName,
        data: &[u8],
    ) -> Result<(), Errno> {
        let record = Control::decode(shared.grant, data).ok_or(Errno::EINVAL)?;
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
        if epochs != shared.grant.channel().epochs
            || matches!(shared.channel, ChannelState::Closed(_))
        {
            return Err(Errno::ESTALE);
        }
        let discard = matches!(record, Control::Discard(..));
        let ring = self.rings.iter_mut().find(|ring| {
            Some(ring.work.ring) == named && ring.given_up != Some(GivenUp::Discarded)
        });
        // Only a discard may name what another window gave back.
        let claimed = named
            .and_then(|named| shared.rings.returned(named))
            .filter(|memory| discard || memory.work.window == window)
            .map(|memory| memory.claimed);
        if named.is_some() && ring.is_none() && claimed.is_none() {
            return Err(Errno::ESTALE);
        }
        if data == self.last_control {
            return Ok(());
        }
        match (record, ring) {
            (Control::Request(request), _) => self.request(shared, live, window, &request)?,
            (Control::Mapped(..), Some(ring)) => match ring.stage {
                Stage::Creating => return Err(Errno::EAGAIN),
                Stage::Granted => {
                    ring.stage = Stage::Securing;
                    shared.work.push_back(PixelWork::Secure(ring.work));
                }
                Stage::Securing | Stage::Ready => return Err(EALREADY),
            },
            (Control::Mapped(..) | Control::Return(..), None) => return Err(EALREADY),
            (Control::Return(..), Some(ring)) => {
                if ring.stage != Stage::Ready || ring.given_up.is_some() {
                    return Err(Errno::EAGAIN);
                }
                ring.given_up = Some(GivenUp::Returned);
            }
            (Control::Discard(..), Some(ring)) => match ring.stage {
                Stage::Creating => return Err(Errno::ESTALE),
                Stage::Ready if ring.given_up.is_some() => return Err(Errno::EAGAIN),
                Stage::Ready => ring.given_up = Some(GivenUp::Discarded),
                Stage::Granted | Stage::Securing => {
                    self.refuse(shared, RingRefusedReason::Cancelled);
                }
            },
            (Control::Discard(_, named), None) => {
                if claimed == Some(true) {
                    return Err(Errno::EAGAIN);
                }
                if let Some(memory) = shared.rings.returned(named) {
                    shared.work.push_back(PixelWork::End(memory.work));
                }
                shared.rings.forget(named);
            }
        }
        data.clone_into(&mut self.last_control);
        self.finish(shared);
        Ok(())
    }

    fn request(
        &mut self,
        shared: &mut Shared<'_>,
        live: &[RingRef],
        window: WindowName,
        request: &RingRequest,
    ) -> Result<(), Errno> {
        if request.request <= self.last_request {
            return Err(EALREADY);
        }
        let limits = shared.grant.channel();
        let wanted = request.geometry;
        let memory = match request.returned {
            None => None,
            Some(ring) if live.contains(&ring) => return Err(Errno::EAGAIN),
            Some(ring) => {
                let memory = *shared.rings.returned(ring).ok_or(Errno::ESTALE)?;
                if memory.claimed {
                    return Err(Errno::EAGAIN);
                }
                let has = memory.work.geometry;
                if wanted.slots != has.slots || wanted.capacity > has.capacity {
                    return Err(Errno::EINVAL);
                }
                Some(memory)
            }
        };
        if shared.channel != ChannelState::Open {
            return Err(Errno::EAGAIN);
        }
        if wanted.capacity > limits.max_slot_bytes {
            return Err(Errno::EINVAL);
        }
        if self.rings.iter().any(|ring| ring.stage != Stage::Ready)
            || self.owing().len() >= MAX_RINGS
        {
            return Err(Errno::EAGAIN);
        }
        let number = shared.rings.number().ok_or(Errno::EAGAIN)?;
        let fresh = RingGeometry {
            slots: wanted.slots.min(limits.max_slots),
            capacity: wanted.capacity,
        };
        let work = RingWork {
            window,
            ring: RingRef {
                id: number,
                generation: number,
            },
            geometry: memory.map_or(fresh, |memory| memory.work.geometry),
        };
        let generations = memory.map_or([0; 4], |memory| memory.generations);
        self.last_request = request.request;
        self.rings.push(Ring {
            work,
            claim: request.returned,
            replaced: false,
            given_up: None,
            request: request.request,
            format: request.format,
            stage: Stage::Creating,
            due: (shared.now).saturating_add(u64::from(limits.validation_timeout_ms) * 1000),
            slots: generations.map(|generation| Slot {
                generation,
                used: false,
            }),
        });
        shared.work.push_back(match request.returned {
            None => PixelWork::Create(work),
            Some(returned) => {
                if let Some(memory) = shared.rings.returned(returned) {
                    memory.claimed = true;
                }
                PixelWork::Reuse { work, returned }
            }
        });
        Ok(())
    }

    /// The rings that hold places for records.
    fn owing(&self) -> BTreeSet<u64> {
        let rings = self.rings.iter().map(|ring| ring.work.ring.id);
        let told = self.ring_events.iter().map(|(ring, _)| *ring);
        let frames = self.frame_events.iter().map(|(ring, _)| *ring);
        rings
            .chain(told)
            .chain(frames)
            .chain(self.accepted.rings())
            .collect()
    }

    /// The ring at this stage, if it is still the one that Session means.
    fn at(&mut self, ring: RingRef, stage: Stage) -> Option<&mut Ring> {
        self.rings
            .iter_mut()
            .find(|current| current.work.ring == ring && current.stage == stage)
    }

    fn next_sequence(&mut self) -> u64 {
        self.sequence += 1;
        self.sequence
    }

    fn tell_ring(
        &mut self,
        ring: RingRef,
        record: Result<Vec<u8>, sophia_protocol::pixel_ring::PixelRingError>,
    ) {
        let record = record.expect("made from a checked request");
        self.ring_events.push_back((ring.id, record));
    }

    /// Ends the ring that is not ready.
    fn refuse(&mut self, shared: &mut Shared<'_>, reason: RingRefusedReason) {
        let not_ready = |ring: &Ring| ring.stage != Stage::Ready;
        let Some(at) = self.rings.iter().position(not_ready) else {
            return;
        };
        let ring = self.rings.remove(at);
        let sequence = self.next_sequence();
        let granted = ring.stage != Stage::Creating;
        self.tell_ring(
            ring.work.ring,
            encode!(
                shared.grant,
                RingRefused {
                    epochs: shared.grant.channel().epochs,
                    ring: granted.then_some(ring.work.ring),
                    sequence,
                    request: ring.request,
                    reason,
                }
            ),
        );
        // Memory that was good before stays so, unless it failed or was given up.
        let good = match reason {
            RingRefusedReason::LimitReached
            | RingRefusedReason::LimitPermanent
            | RingRefusedReason::Deadline => true,
            RingRefusedReason::Storage | RingRefusedReason::Cancelled => false,
        };
        ring.withdraw(good, shared.rings, shared.work);
    }

    /// The source exists and was sent, or the request is refused. False if there
    /// is no ring: drop the source, unless it is one that was returned.
    pub(super) fn created(
        &mut self,
        shared: &mut Shared<'_>,
        ring: RingRef,
        created: Result<(), RingRefusedReason>,
    ) -> bool {
        let Some(current) = self.at(ring, Stage::Creating) else {
            return false;
        };
        let late = (shared.now >= current.due).then_some(RingRefusedReason::Deadline);
        if let Some(reason) = created.err().or(late) {
            self.refuse(shared, reason);
            return false;
        }
        // The application still has its mapping of returned memory.
        let reused = current.claim.is_some();
        current.stage = if reused {
            shared.work.push_back(PixelWork::Secure(current.work));
            Stage::Securing
        } else {
            Stage::Granted
        };
        let grant = shared.grant;
        let (work, request, format) = (current.work, current.request, current.format);
        let sequence = self.next_sequence();
        let geometry = work.geometry;
        let epochs = grant.channel().epochs;
        let role = Role::Application;
        let record = match grant.guarantees() {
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
                    reused,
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
                    reused,
                },
            )
            .map(|record| record.encode()),
        };
        self.tell_ring(ring, record);
        true
    }

    /// The source is protected and mapped, or the ring is refused. False if
    /// the ring did not become ready.
    pub(super) fn secured(
        &mut self,
        shared: &mut Shared<'_>,
        ring: RingRef,
        secured: Result<(), RingRefusedReason>,
    ) -> bool {
        let Some(current) = self.at(ring, Stage::Securing) else {
            return false;
        };
        let late = (shared.now >= current.due).then_some(RingRefusedReason::Deadline);
        if let Some(reason) = secured.err().or(late) {
            self.refuse(shared, reason);
            return false;
        }
        current.stage = Stage::Ready;
        let request = current.request;
        if let Some(returned) = current.claim.take() {
            shared.rings.forget(returned);
        }
        // For good, whatever becomes of this one.
        for older in &mut self.rings {
            older.replaced = older.work.ring != ring;
        }
        let sequence = self.next_sequence();
        self.tell_ring(
            ring,
            encode!(
                shared.grant,
                RingReady {
                    epochs: shared.grant.channel().epochs,
                    ring,
                    sequence,
                    request,
                }
            ),
        );
        true
    }

    pub(super) fn expire(&mut self, shared: &mut Shared<'_>) {
        let late = |ring: &Ring| ring.stage != Stage::Ready && shared.now >= ring.due;
        if self.rings.iter().any(late) {
            self.refuse(shared, RingRefusedReason::Deadline);
        }
    }

    /// Whether an offer of this ring waits or is being copied.
    fn unsettled(&self, ring: RingRef) -> bool {
        let of = |offer: &Offer| offer.copy.ring == ring;
        self.offers.iter().chain(&self.copying).any(of)
    }

    /// Whether this ring may still need a private image that is free now.
    pub(super) fn draws(&self, ring: RingRef) -> bool {
        let open = |one: &Ring| one.work.ring == ring && !one.replaced && one.given_up.is_none();
        self.rings.iter().any(open) || self.unsettled(ring)
    }

    /// Ends each ring that was given up and has no offer left. Its Released are
    /// queued before its RingClosed.
    fn finish(&mut self, shared: &mut Shared<'_>) {
        while let Some((at, how)) = self.rings.iter().enumerate().find_map(|(at, ring)| {
            let how = ring.given_up?;
            (!self.unsettled(ring.work.ring)).then_some((at, how))
        }) {
            let ring = self.rings.remove(at);
            let (work, returned) = (ring.work, ring.work.ring);
            let generations = ring.slots.map(|slot| slot.generation);
            let kept = how == GivenUp::Returned && shared.rings.keep(work, generations);
            let reason = match how {
                GivenUp::Discarded => RingClosedReason::Discarded,
                GivenUp::Returned if kept => RingClosedReason::Returned,
                GivenUp::Returned => RingClosedReason::Session,
            };
            self.close_ring(shared.grant, returned, reason);
            shared.work.push_back(if kept {
                PixelWork::Keep { work, returned }
            } else {
                PixelWork::End(work)
            });
        }
    }

    fn close_ring(&mut self, grant: &PixelGrant, ring: RingRef, reason: RingClosedReason) {
        let sequence = self.next_sequence();
        self.tell_ring(
            ring,
            encode!(
                grant,
                RingClosed {
                    epochs: grant.channel().epochs,
                    ring,
                    sequence,
                    reason,
                }
            ),
        );
    }

    /// The image grant or the channel has ended. Accepted frames stay. No ring
    /// follows, so the change of an offer refused here is never missed.
    pub(super) fn end_grant(&mut self, shared: &mut Shared<'_>) {
        self.refuse(shared, RingRefusedReason::Cancelled);
        for offer in self.copying.take().into_iter().chain(self.offers.drain(..)) {
            let refused = OutcomeResult::Refused(OutcomeCause::Cancelled);
            let told = Told::Outcome(offer.frame, refused);
            self.frame_events.push_back((offer.copy.ring.id, told));
        }
        for ring in std::mem::take(&mut self.rings) {
            let reason = match ring.given_up {
                Some(GivenUp::Discarded) => RingClosedReason::Discarded,
                _ => RingClosedReason::GrantEnded,
            };
            self.close_ring(shared.grant, ring.work.ring, reason);
            shared.work.push_back(PixelWork::End(ring.work));
        }
    }

    /// The window has closed. Memory that a request had claimed goes back.
    pub(super) fn close(self, rings: &mut Rings, work: &mut VecDeque<PixelWork>) {
        for ring in self.rings {
            if ring.claim.is_some() {
                ring.withdraw(true, rings, work);
            }
        }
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
            .rings
            .iter_mut()
            .find(|ring| {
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
        if ring.replaced || ring.given_up.is_some() {
            return Err(Errno::ESTALE);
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
        if let Some(older) = self.superseded(admitted.copy.ring, offer.configure, answered) {
            admitted.copy.damage = union(older.copy.damage, admitted.copy.damage);
            admitted.copy.skipped = true;
            self.settle(&older, OutcomeResult::Superseded);
        }
        self.offers.push_back(admitted);
        Ok(())
    }

    /// Takes the unread offer that a new one for this Configure in the same ring
    /// replaces. The first answer to a Configure is never replaced.
    fn superseded(&mut self, ring: RingRef, configure: u64, answered: u64) -> Option<Offer> {
        let same = |offer: &&Offer| offer.size.serial == configure;
        let last = self.offers.back().filter(same)?;
        if last.copy.ring != ring {
            return None;
        }
        let last = last.frame;
        let first = self.copying.iter().chain(&self.offers).find(same)?.frame;
        if answered != configure && first == last {
            return None;
        }
        self.offers.pop_back()
    }

    fn settle(&mut self, offer: &Offer, result: OutcomeResult) {
        let ring = offer.copy.ring.id;
        self.frame_events
            .push_back((ring, Told::Outcome(offer.frame, result)));
        self.frame_events
            .push_back((ring, Told::Released(offer.source)));
    }

    /// The next frame to copy. One window copies one at a time, in the order of
    /// the offers over all its rings. `has_image` says whether a private image of
    /// that ring is at hand: from now on nothing newer replaces the offer.
    pub(super) fn take_copy(
        &mut self,
        shared: &mut Shared<'_>,
        sizes: &Configures,
        has_image: impl Fn(RingRef) -> bool,
    ) -> Option<FrameCopy> {
        let copy = self.next_offer(sizes, has_image);
        self.finish(shared);
        copy
    }

    fn next_offer(
        &mut self,
        sizes: &Configures,
        has_image: impl Fn(RingRef) -> bool,
    ) -> Option<FrameCopy> {
        if self.copying.is_some() {
            return None;
        }
        while let Some(offer) = self.offers.front().copied() {
            let outdated = offer.size.serial < sizes.answered_serial();
            if !outdated && !has_image(offer.copy.ring) {
                return None;
            }
            self.offers.pop_front();
            if outdated {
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

    /// The next accepted frame that Engine should give back unused.
    pub(super) fn unwanted(
        &mut self,
        sizes: &Configures,
        has_image: impl Fn(RingRef) -> bool,
    ) -> Option<Unwanted> {
        let waits = self.offers.front().filter(|_| self.copying.is_none());
        let blocked = waits.map(|offer| offer.copy.ring);
        let blocked = blocked.filter(|ring| !has_image(*ring));
        let blocked = blocked.map(|ring| ring.id);
        self.accepted.unwanted(sizes.answered_serial(), blocked)
    }

    /// How the copy went. True: the frame is accepted, and the image goes to
    /// Engine now. False: it is no frame of this window any more.
    pub(super) fn copied(
        &mut self,
        shared: &mut Shared<'_>,
        sizes: &mut Configures,
        frame: u64,
        result: Result<(), OutcomeCause>,
    ) -> bool {
        let Some(offer) = self.copying.take_if(|offer| offer.frame == frame) else {
            return false;
        };
        let accepted = match result {
            Ok(()) => {
                let (ring, answers) = (offer.copy.ring.id, offer.size.serial);
                let answered = sizes.answered_serial();
                self.accepted.insert(frame, ring, answers, answered);
                sizes.accepted(offer.size);
                self.settle(&offer, OutcomeResult::Accepted);
                true
            }
            Err(cause) => {
                self.settle(&offer, OutcomeResult::Refused(cause));
                false
            }
        };
        self.finish(shared);
        accepted
    }

    /// The end of an accepted frame. False if it was told before.
    pub(super) fn presented(&mut self, frame: u64, result: PresentedResult) -> bool {
        let Some(ring) = self.accepted.remove(frame) else {
            return false;
        };
        let told = Told::Presented(frame, result);
        self.frame_events.push_back((ring, told));
        true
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
