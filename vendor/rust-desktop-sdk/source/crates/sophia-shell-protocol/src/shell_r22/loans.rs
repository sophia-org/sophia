//! Loans of pixel sources at draft revision 22, one open loan for each source.
//! `SP1O` names the binding in the place of `topology`. No reply names a binding
//! or a source, so a reply is matched by the number of its offer and keeps the
//! binding that the offer was made under, whatever the source is bound to now.
//!
//! A bar and its popout share one source and take turns in it. A resource id is
//! for one target, a role on a source, and a target has two of them at most.
use super::discovery::TargetRole;
use super::record::Record;
use super::selection::{self, Limits};
use super::{Checked, SOURCES, require};
use crate::byte_cursor::Cursor;
use crate::shell_files::{
    ShellFileClass, ShellFileCodecError, ShellFileKind, ShellFilePayloadError,
    decode_shell_file_record, decode_shell_file_resource_released,
    decode_shell_file_resource_status,
};
use crate::{
    ContentAllocationId, ContentGrant, ContentOutputId, ContentReason, ContentResourceId,
    ShellContentRecord,
};

pub const OFFER_BYTES: usize = 128;
pub const EVENT_BYTES: usize = 96;
const CANCELLED: u64 = ContentReason::Cancelled as u64;

/// Pixels of one image.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// `SP1O`, a finished image that is lent to Session.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Offer {
    pub grant: ContentGrant,
    pub channel: u64,
    pub number: u64,
    pub resource: ContentResourceId,
    pub allocation: ContentAllocationId,
    pub output: ContentOutputId,
    pub binding_generation: u64,
    pub width: i32,
    pub height: i32,
    pub damage: Area,
}

/// `SP1Q`, the pixels that Session is about to copy.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Request {
    pub grant: ContentGrant,
    pub channel: u64,
    pub number: u64,
    pub resource: ContentResourceId,
    pub area: Area,
}

/// `SP1R`, the end of a loan.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Release {
    pub grant: ContentGrant,
    pub channel: u64,
    pub number: u64,
    pub resource: ContentResourceId,
    pub cancelled: bool,
}

impl Area {
    /// The size in bytes, if the area holds a pixel and a source can hold it.
    fn bytes(self) -> Option<u64> {
        let side = |at: i32, length: i32| {
            (at >= 0 && length > 0 && at.checked_add(length).is_some())
                .then_some(u64::from(length.unsigned_abs()))
        };
        let bytes = side(self.x, self.width)? * side(self.y, self.height)? * 4;
        (bytes <= u64::from(selection::BAR_SOURCE_BYTES)).then_some(bytes)
    }
}

impl Offer {
    fn image(&self) -> Area {
        Area {
            x: 0,
            y: 0,
            width: self.width,
            height: self.height,
        }
    }

    fn check(&self) -> Checked<()> {
        let words = [
            self.grant.connection_epoch,
            self.grant.content_grant_epoch,
            self.channel,
            self.number,
            self.resource.id,
            self.resource.generation,
            self.allocation.id,
            self.allocation.generation,
            self.output.id,
            self.output.generation,
            self.binding_generation,
        ];
        require(!words.contains(&0), ShellFilePayloadError::Identity)?;
        let d = self.damage;
        require(
            self.image().bytes().is_some()
                && d.bytes().is_some()
                && d.x + d.width <= self.width
                && d.y + d.height <= self.height,
            ShellFilePayloadError::Value,
        )
    }

    /// # Errors
    /// Any value that [`Offer::decode`] would refuse.
    pub fn encode(&self) -> Checked<[u8; OFFER_BYTES]> {
        self.check()?;
        let mut bytes = Vec::with_capacity(OFFER_BYTES);
        bytes.extend(b"SP1O");
        bytes.extend((OFFER_BYTES as u32).to_le_bytes());
        for word in [
            self.grant.connection_epoch,
            self.grant.content_grant_epoch,
            self.channel,
            self.number,
            self.resource.id,
            self.resource.generation,
            self.allocation.id,
            self.allocation.generation,
            self.output.id,
            self.output.generation,
            self.binding_generation,
        ] {
            bytes.extend(word.to_le_bytes());
        }
        let d = self.damage;
        // The stride, then the one format.
        for word in [self.width, self.height, self.width * 4, 1] {
            bytes.extend(word.to_le_bytes());
        }
        for word in [d.x, d.y, d.width, d.height] {
            bytes.extend(word.to_le_bytes());
        }
        bytes
            .try_into()
            .map_err(|_| ShellFileCodecError::Length.into())
    }

    /// # Errors
    /// Any record that the draft does not allow.
    pub fn decode(bytes: &[u8]) -> Checked<Self> {
        let mut r = open(bytes, b"SP1O", OFFER_BYTES)?;
        let mut word = || r.u64().map_err(|_| ShellFileCodecError::Length);
        let mut pair = || Ok::<_, ShellFileCodecError>((word()?, word()?));
        let (connection_epoch, content_grant_epoch) = pair()?;
        let (channel, number) = pair()?;
        let (resource, resource_generation) = pair()?;
        let (allocation, allocation_generation) = pair()?;
        let (output, output_generation) = pair()?;
        let (binding_generation, size) = pair()?;
        let (layout, at) = pair()?;
        let [width, height] = halves(size);
        let [x, y] = halves(at);
        let [damage_width, damage_height] = halves(word()?);
        let offer = Self {
            grant: ContentGrant {
                connection_epoch,
                content_grant_epoch,
            },
            channel,
            number,
            resource: ContentResourceId {
                id: resource,
                generation: resource_generation,
            },
            allocation: ContentAllocationId {
                id: allocation,
                generation: allocation_generation,
            },
            output: ContentOutputId {
                id: output,
                generation: output_generation,
            },
            binding_generation,
            width,
            height,
            damage: Area {
                x,
                y,
                width: damage_width,
                height: damage_height,
            },
        };
        offer.check()?;
        require(
            halves(layout) == [width * 4, 1],
            ShellFilePayloadError::Value,
        )?;
        Ok(offer)
    }
}

impl Request {
    /// `sequence` is the next one of the journal.
    ///
    /// # Errors
    /// Any record that the draft does not allow, or one out of turn.
    pub fn decode(bytes: &[u8], sequence: u64) -> Checked<Self> {
        let (grant, [channel, number], resource, tail) = event(bytes, b"SP1Q", sequence)?;
        let [[x, y], [width, height]] = [halves(tail[0]), halves(tail[1])];
        let area = Area {
            x,
            y,
            width,
            height,
        };
        require(
            area.bytes() == Some(tail[2]) && tail[3] == 0,
            ShellFilePayloadError::Value,
        )?;
        Ok(Self {
            grant,
            channel,
            number,
            resource,
            area,
        })
    }
}

impl Release {
    /// `sequence` is the next one of the journal.
    ///
    /// # Errors
    /// Any record that the draft does not allow, or one out of turn.
    pub fn decode(bytes: &[u8], sequence: u64) -> Checked<Self> {
        let (grant, [channel, number], resource, tail) = event(bytes, b"SP1R", sequence)?;
        let [0, 0, 0, reason @ (0 | CANCELLED)] = tail else {
            return Err(ShellFilePayloadError::Value);
        };
        Ok(Self {
            grant,
            channel,
            number,
            resource,
            cancelled: reason == CANCELLED,
        })
    }
}

/// The cursor after the magic and the length, both checked.
fn open<'a>(bytes: &'a [u8], magic: &[u8; 4], size: usize) -> Checked<Cursor<'a>> {
    require(bytes.len() == size, ShellFileCodecError::Length)?;
    let mut r = Cursor::new(bytes);
    let first = r.u64().map_err(|_| ShellFileCodecError::Length)?;
    require(
        first as u32 == u32::from_le_bytes(*magic),
        ShellFileCodecError::Kind,
    )?;
    require((first >> 32) as usize == size, ShellFileCodecError::Length)?;
    Ok(r)
}

fn halves(word: u64) -> [i32; 2] {
    [word as i32, (word >> 32) as i32]
}

type Event = (ContentGrant, [u64; 2], ContentResourceId, [u64; 4]);

/// What `SP1Q` and `SP1R` share, then the last four words.
fn event(bytes: &[u8], magic: &[u8; 4], sequence: u64) -> Checked<Event> {
    let mut r = open(bytes, magic, EVENT_BYTES)?;
    let mut words = [0; 11];
    for word in &mut words {
        *word = r.u64().map_err(|_| ShellFileCodecError::Length)?;
    }
    let [
        connection_epoch,
        content_grant_epoch,
        channel,
        at,
        number,
        id,
        generation,
        tail @ ..,
    ] = words;
    require(
        !words[..7].contains(&0) && at == sequence,
        ShellFilePayloadError::Identity,
    )?;
    let grant = ContentGrant {
        connection_epoch,
        content_grant_epoch,
    };
    Ok((
        grant,
        [channel, number],
        ContentResourceId { id, generation },
        tail,
    ))
}

/// How far Session has come with a loan.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Phase {
    Offered,
    Requested,
    Accepted,
    Cancelled,
    /// `SP1R` is read. The source waits only for the answer to the write.
    Released,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Loan {
    pub offer: Offer,
    pub phase: Phase,
    /// The write of the offer has no answer yet.
    pub unanswered: bool,
}

/// An accepted picture that Session has not released yet.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Live {
    pub resource: ContentResourceId,
    /// Of the offer, and not of what the source is bound to now.
    pub binding_generation: u64,
    pub allocation: ContentAllocationId,
    /// Of the offer. The newest picture has the highest.
    pub number: u64,
}

/// The answer to the write of an offer.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Written {
    Taken,
    /// `ESTALE`: that allocation and generation take no more offers.
    Stale,
    /// Any other refusal. Nothing was copied.
    Refused,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Progress {
    Noted,
    /// The loan ended, under the binding of its offer.
    Settled {
        offer: Offer,
        cancelled: bool,
    },
    /// The picture is Session's no longer, under the binding of its offer.
    Released(Live),
}

/// A resource id, which stays with one target for good.
#[derive(Clone, Copy, Debug)]
struct Known {
    target: Target,
    /// The last generation that Session accepted.
    resource: ContentResourceId,
    /// The binding, allocation and offer number of the picture, while it is live.
    live: Option<(u64, ContentAllocationId, u64)>,
}

/// The index of a source, and a role on it.
type Target = (usize, TargetRole);

/// A picture is shown while the next one is filled.
const IDS_OF_A_TARGET: usize = 2;

#[derive(Clone, Copy, Debug, Default)]
struct Source {
    loan: Option<(TargetRole, Loan)>,
    /// The last allocation that takes no more offers, of the bar and the popout.
    stale: [Option<ContentAllocationId>; 2],
}

/// Where [`Source::stale`] keeps a role that can be lent.
fn place(role: TargetRole) -> Option<usize> {
    // shortcut: no overlay is lent. Add it with the overlay request.
    match role {
        TargetRole::Bar => Some(0),
        TargetRole::Popout => Some(1),
        TargetRole::Overlay => None,
    }
}

/// The loans of one connection. A method that fails has changed nothing, and
/// the caller must end the connection: the journal is shared by every source.
#[derive(Clone, Debug)]
pub struct Loans {
    grant: ContentGrant,
    channel: u64,
    /// The last offer number used, refused or not.
    number: u64,
    sources: Vec<Source>,
    /// In the order of their ids.
    known: Vec<Known>,
    max_ids: usize,
    /// Of live pictures and open loans together.
    max_live: usize,
    /// Of one picture. A source is larger.
    max_bytes: u64,
}

impl Loans {
    /// `limits` are those of the connection. `None` if they have no source, or
    /// fewer resource ids than live resources.
    pub fn new(limits: &Limits, channel: u64) -> Option<Self> {
        let content = &limits.base.base;
        let (max_ids, max_live) = (content.max_resource_ids, content.max_live_resources);
        let usable = SOURCES.contains(&u32::from(limits.max_bar_sources))
            && max_live != 0
            && max_live <= max_ids;
        usable.then(|| Self {
            grant: content.grant,
            channel,
            number: 0,
            sources: vec![Source::default(); usize::from(limits.max_bar_sources)],
            known: Vec::new(),
            max_ids: max_ids as usize,
            max_live: max_live as usize,
            max_bytes: content.max_resource_bytes,
        })
    }

    /// The open loan of a source, which are numbered from 1.
    pub fn loan(&self, source: u32) -> Option<&Loan> {
        let at = (source as usize).checked_sub(1)?;
        self.sources.get(at)?.loan.as_ref().map(|(_, loan)| loan)
    }

    /// The live pictures of a source, in the order of their ids.
    pub fn live(&self, source: u32) -> impl Iterator<Item = Live> {
        self.known
            .iter()
            .filter(move |known| known.target.0 + 1 == source as usize)
            .filter_map(Known::live)
    }

    /// Every live picture, in the order of their ids.
    pub fn pictures(&self) -> impl Iterator<Item = Live> {
        self.known.iter().filter_map(Known::live)
    }

    /// Whether Session may still use the popout's destinations. They are one
    /// pair for the connection, so no other popout can be asked for meanwhile.
    pub fn popout_in_use(&self) -> bool {
        let live = |known: &Known| known.live.is_some() && known.target.1 == TargetRole::Popout;
        let lent = |source: &Source| matches!(source.loan, Some((TargetRole::Popout, _)));
        self.known.iter().any(live) || self.sources.iter().any(lent)
    }

    /// The name for the next picture of row `at`: the lowest id of its target
    /// that is free, or else a new one. `None` while the target has no id left.
    pub fn name(&self, record: &Record, at: usize) -> Option<ContentResourceId> {
        let row = record.usable(at)?;
        let target = ((row.source as usize).checked_sub(1)?, row.role);
        let of_target = self.known.iter().filter(|known| known.target == target);
        let again = of_target.map(|known| ContentResourceId {
            id: known.resource.id,
            generation: known.resource.generation.saturating_add(1),
        });
        let highest = self.known.last().map_or(0, |known| known.resource.id);
        let new = ContentResourceId {
            id: highest.saturating_add(1),
            generation: 1,
        };
        again.chain([new]).find(|name| self.next(target, *name))
    }

    /// Whether Session has answered an offer for the allocation of row `at` with
    /// `ESTALE`. A new generation of it can be offered again.
    pub fn is_stale(&self, record: &Record, at: usize) -> bool {
        record.discovery().targets.get(at).is_some_and(|row| {
            let source = (row.source as usize).checked_sub(1);
            let source = source.and_then(|at| self.sources.get(at));
            let stale = source.zip(place(row.role)).and_then(|(s, at)| s.stale[at]);
            stale == Some(row.allocation)
        })
    }

    /// Lends the whole image of the bar or popout in row `at`, from the source
    /// of that row. `record` was judged after the last change of what the client knows.
    /// The caller has painted the source after its last loan ended, and writes
    /// the offer next.
    ///
    /// `None` changes nothing. The row may become fit for an offer later: the
    /// files are read apart from the journal, so a source can be seen bound
    /// again before the end of its last loan is read.
    pub fn start(
        &mut self,
        record: &Record,
        at: usize,
        resource: ContentResourceId,
    ) -> Option<Offer> {
        let target = record.usable(at)?;
        let connection = record.connection();
        let source = (target.source as usize).checked_sub(1)?;
        let slot = self.sources.get(source)?;
        place(target.role)?;
        let fit = (connection.grant, connection.channel) == (self.grant, self.channel)
            && usize::from(connection.max_bar_sources) == self.sources.len()
            && slot.loan.is_none()
            && !self.is_stale(record, at)
            // The order of two writes on one file is not promised.
            && !self.loans().any(|loan| loan.unanswered)
            && self.live(target.source).all(|l| l.binding_generation == target.binding_generation)
            && self.held() < self.max_live
            && target.width.checked_mul(target.height).is_some_and(|n| n <= self.max_bytes / 4)
            && self.next((source, target.role), resource);
        if !fit {
            return None;
        }
        let (width, height) = (
            i32::try_from(target.width).ok()?,
            i32::try_from(target.height).ok()?,
        );
        let offer = Offer {
            grant: self.grant,
            channel: self.channel,
            number: self.number.checked_add(1)?,
            resource,
            allocation: target.allocation,
            output: target.output,
            binding_generation: target.binding_generation,
            width,
            height,
            damage: Area {
                x: 0,
                y: 0,
                width,
                height,
            },
        };
        offer.check().ok()?;
        self.number = offer.number;
        let loan = Loan {
            offer,
            phase: Phase::Offered,
            unanswered: true,
        };
        self.sources[source].loan = Some((target.role, loan));
        Some(offer)
    }

    /// Whether this is the next use of a resource id for this target.
    fn next(&self, target: Target, resource: ContentResourceId) -> bool {
        let of_target = self.known.iter().filter(|known| known.target == target);
        match self.known.iter().find(|k| k.resource.id == resource.id) {
            Some(known) => {
                known.target == target
                    && known.live.is_none()
                    && known.resource.generation.checked_add(1) == Some(resource.generation)
            }
            None => {
                resource.generation == 1
                    && self.known.len() < self.max_ids
                    && of_target.count() < IDS_OF_A_TARGET
                    && self
                        .known
                        .last()
                        .is_none_or(|last| resource.id > last.resource.id)
            }
        }
    }

    fn loans(&self) -> impl Iterator<Item = &Loan> {
        self.sources
            .iter()
            .filter_map(|source| source.loan.as_ref().map(|(_, loan)| loan))
    }

    /// What counts against `max_live_resources`.
    fn held(&self) -> usize {
        self.loans().count()
            + self
                .known
                .iter()
                .filter(|known| known.live.is_some())
                .count()
    }

    /// The source with the open loan of this offer.
    fn find(&self, number: u64) -> Checked<(Target, Loan)> {
        self.sources
            .iter()
            .enumerate()
            .find_map(|(at, source)| {
                source
                    .loan
                    .filter(|(_, loan)| loan.offer.number == number)
                    .map(|(role, loan)| ((at, role), loan))
            })
            .ok_or(ShellFilePayloadError::Identity)
    }

    /// Session has accepted the offer, so its resource generation is spent.
    fn accept(&mut self, target: Target, resource: ContentResourceId) {
        match self
            .known
            .iter_mut()
            .find(|known| known.resource.id == resource.id)
        {
            Some(known) => known.resource = resource,
            None => self.known.push(Known {
                target,
                resource,
                live: None,
            }),
        }
    }

    /// Takes the answer to the write of an offer, which may come after events
    /// of that offer.
    ///
    /// # Errors
    /// An answer that is not owed, or a refusal of an offer that Session has
    /// already acted on.
    pub fn written(&mut self, number: u64, answer: Written) -> Checked<()> {
        let (target, mut loan) = self.find(number)?;
        let slot = &mut self.sources[target.0];
        require(loan.unanswered, ShellFilePayloadError::Identity)?;
        if answer == Written::Taken {
            loan.unanswered = false;
            slot.loan = (loan.phase != Phase::Released).then_some((target.1, loan));
            self.accept(target, loan.offer.resource);
            return Ok(());
        }
        require(loan.phase == Phase::Offered, ShellFilePayloadError::Value)?;
        slot.loan = None;
        if let (Written::Stale, Some(place)) = (answer, place(target.1)) {
            slot.stale[place] = Some(loan.offer.allocation);
        }
        Ok(())
    }

    /// Takes one whole event of the journal: `SP1Q`, `SP1R`, or the
    /// `ResourceStatus` or `ResourceReleased` of a resource. `sequence`
    /// is the next one of the journal.
    ///
    /// # Errors
    /// Any event that no open loan or live picture explains.
    pub fn event(&mut self, bytes: &[u8], sequence: u64) -> Checked<Progress> {
        if bytes.starts_with(b"SP1Q") {
            return self.request(Request::decode(bytes, sequence)?);
        }
        if bytes.starts_with(b"SP1R") {
            return self.release(Release::decode(bytes, sequence)?);
        }
        let header = decode_shell_file_record(bytes, ShellFileClass::Event)?.header;
        require(
            (header.connection_epoch, header.sequence) == (self.grant.connection_epoch, sequence),
            ShellFilePayloadError::Identity,
        )?;
        match header.kind {
            ShellFileKind::ResourceStatus => self.status(bytes),
            ShellFileKind::ResourceReleased => self.released(bytes),
            _ => Err(ShellFileCodecError::Kind.into()),
        }
    }

    fn step(&mut self, target: Target, mut loan: Loan, phase: Phase) -> Progress {
        self.accept(target, loan.offer.resource);
        loan.phase = phase;
        let open = phase != Phase::Released || loan.unanswered;
        self.sources[target.0].loan = open.then_some((target.1, loan));
        Progress::Noted
    }

    fn request(&mut self, r: Request) -> Checked<Progress> {
        let (at, loan) = self.find(r.number)?;
        let offer = loan.offer;
        require(
            (r.grant, r.channel, r.resource) == (self.grant, self.channel, offer.resource),
            ShellFilePayloadError::Identity,
        )?;
        // The damage of every offer is the whole image.
        require(
            loan.phase == Phase::Offered && r.area == offer.damage,
            ShellFilePayloadError::Value,
        )?;
        Ok(self.step(at, loan, Phase::Requested))
    }

    fn status(&mut self, bytes: &[u8]) -> Checked<Progress> {
        let record = decode_shell_file_resource_status(bytes)?;
        let ShellContentRecord::ResourceStatus(status) = record.record else {
            return Err(ShellFileCodecError::Kind.into());
        };
        let (at, loan) = self.find(record.transaction.raw())?;
        require(
            (status.grant, status.resource) == (self.grant, loan.offer.resource),
            ShellFilePayloadError::Identity,
        )?;
        let whole = loan.offer.image().bytes().unwrap_or(0);
        let ending = (
            status.status,
            u64::from(status.reason),
            status.next_ordinal,
            status.admitted_bytes,
        );
        let phase = match loan.phase {
            Phase::Requested if ending == (2, 0, 0, whole) => Phase::Accepted,
            Phase::Offered | Phase::Requested if ending == (4, CANCELLED, 0, 0) => Phase::Cancelled,
            _ => return Err(ShellFilePayloadError::Value),
        };
        Ok(self.step(at, loan, phase))
    }

    fn release(&mut self, r: Release) -> Checked<Progress> {
        let (at, loan) = self.find(r.number)?;
        let offer = loan.offer;
        require(
            (r.grant, r.channel, r.resource) == (self.grant, self.channel, offer.resource),
            ShellFilePayloadError::Identity,
        )?;
        let ended = if r.cancelled {
            Phase::Cancelled
        } else {
            Phase::Accepted
        };
        require(loan.phase == ended, ShellFilePayloadError::Value)?;
        self.step(at, loan, Phase::Released);
        if !r.cancelled {
            for known in &mut self.known {
                if known.resource == offer.resource {
                    known.live = Some((offer.binding_generation, offer.allocation, offer.number));
                }
            }
        }
        Ok(Progress::Settled {
            offer,
            cancelled: r.cancelled,
        })
    }

    fn released(&mut self, bytes: &[u8]) -> Checked<Progress> {
        let record = decode_shell_file_resource_released(bytes)?.record;
        let ShellContentRecord::ResourceReleased(r) = record else {
            return Err(ShellFileCodecError::Kind.into());
        };
        require(r.grant == self.grant, ShellFilePayloadError::Identity)?;
        let (known, live) = self
            .known
            .iter_mut()
            .filter(|known| known.resource == r.resource)
            .find_map(|known| known.live().map(|live| (known, live)))
            .ok_or(ShellFilePayloadError::Identity)?;
        known.live = None;
        Ok(Progress::Released(live))
    }
}

impl Known {
    fn live(&self) -> Option<Live> {
        self.live
            .map(|(binding_generation, allocation, number)| Live {
                resource: self.resource,
                binding_generation,
                allocation,
                number,
            })
    }
}
