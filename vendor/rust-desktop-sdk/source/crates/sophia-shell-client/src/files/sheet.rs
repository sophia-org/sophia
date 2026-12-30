//! One private read through the existing pipeline, including EOF and clunk.
use super::{Fid, O_RDONLY, O_WRONLY, Pipeline, Reply, Tag};
use crate::{
    ShellClientError as Error, ShellConnection,
    panel_sheet::{Layout, Offer, REVISION, Release, SELECTED, Status},
    wire::Inbound,
};
use sophia_shell_protocol::{
    ContentAllocationResult, ContentLimits, ContentOutputFacts, ContentOutputFactsEntry,
    ShellContentRecord, ShellV1ServerWelcome,
};
use std::collections::VecDeque;

const BAD: Error = Error::Protocol("invalid panel sheet");
const SIZE: usize = 128;

pub(super) struct Discovery {
    limits: ContentLimits,
    output: Option<(u64, ContentOutputFactsEntry)>,
    placement: Option<ContentAllocationResult>,
    phase: Phase,
}

enum Phase {
    Idle,
    Pending(Tag, Fid, Step),
    Open(Offers),
    Spent,
}

enum Step {
    Walk,
    Open,
    Read(Vec<u8>, u32),
    Clunk(Layout),
    WalkOffer(Layout),
    OpenOffer(Layout),
}

impl Discovery {
    pub(super) fn new(
        welcome: ShellV1ServerWelcome,
        inbox: &VecDeque<Inbound>,
    ) -> Option<Box<Self>> {
        if welcome.selected_revision != REVISION || welcome.capabilities != SELECTED {
            return None;
        }
        let limits = inbox.iter().find_map(|item| match item {
            Inbound::Content(_, ShellContentRecord::Limits(limits)) => Some(limits),
            _ => None,
        })?;
        Some(Box::new(Self {
            limits: limits.clone(),
            output: None,
            placement: None,
            phase: Phase::Idle,
        }))
    }

    pub(super) fn ready(&self) -> bool {
        matches!(&self.phase, Phase::Open(o) if !o.taken || o.redraw || o.release.is_some())
    }

    // Invalidate on publication, even when the owner defers the snapshot read.
    pub(super) fn changing_output(&mut self) -> Result<(), Error> {
        if self.placement.is_some() {
            return Err(BAD);
        }
        self.output = None;
        Ok(())
    }

    pub(super) fn outputs(&mut self, facts: &ContentOutputFacts) -> Result<(), Error> {
        let [output] = facts.outputs.as_slice() else {
            return Err(BAD);
        };
        if facts.grant != self.limits.grant
            || facts.facts_generation == 0
            || output.output.id == 0
            || output.output.generation == 0
            || output.scale_generation == 0
            || output.scale_numerator > self.limits.max_scale_numerator
            || output.scale_denominator > self.limits.max_scale_denominator
            || self.placement.is_some()
        {
            return Err(BAD);
        }
        self.output = Some((facts.facts_generation, output.clone()));
        Ok(())
    }

    pub(super) fn allocated(&mut self, a: &ContentAllocationResult) -> Result<(), Error> {
        let (_, output) = self.output.as_ref().ok_or(BAD)?;
        if self.placement.is_some()
            || a.status != 1
            || a.grant != self.limits.grant
            || a.output != output.output
            || a.allocation.id == 0
            || a.allocation.generation == 0
            || a.scale_generation != output.scale_generation
            || a.scale_numerator != output.scale_numerator
            || a.scale_denominator != output.scale_denominator
            || a.pixel.width == 0
            || a.pixel.height == 0
            || a.pixel.width > self.limits.max_width_px
            || a.pixel.height > self.limits.max_height_px
        {
            return Err(BAD);
        }
        self.placement = Some(a.clone());
        Ok(())
    }

    fn decode(&self, data: &[u8]) -> Result<Layout, Error> {
        let (topology, _) = self.output.as_ref().ok_or(BAD)?;
        let a = self.placement.as_ref().ok_or(BAD)?;
        if data.len() != SIZE || &data[..4] != b"SS1D" || data[4..8] != (SIZE as u32).to_le_bytes()
        {
            return Err(BAD);
        }
        let word = |n: usize| u64::from_le_bytes(data[n..n + 8].try_into().unwrap());
        let narrow = |n| u32::try_from(word(n)).map_err(|_| BAD);
        let pitch = narrow(104)?;
        let bytes = word(112);
        let fourcc = narrow(120)?;
        if word(8) != a.grant.connection_epoch
            || word(16) != a.grant.content_grant_epoch
            || word(24) != *topology
            || word(32) != a.output.id
            || word(40) != a.output.generation
            || word(48) != a.allocation.id
            || word(56) != a.allocation.generation
            || word(64) != a.scale_generation
            || word(72) != u64::from(a.pixel.width)
            || word(80) != u64::from(a.pixel.height)
            || !pitch.is_multiple_of(4)
            || pitch / 4 < a.pixel.width
            || u64::from(pitch) * u64::from(a.pixel.height) > bytes
            || bytes > self.limits.max_resource_bytes.min(4 << 20)
            || fourcc != u32::from_le_bytes(*b"XR24")
        {
            return Err(BAD);
        }
        Ok(Layout {
            grant: a.grant,
            topology: *topology,
            output: a.output,
            allocation: a.allocation,
            scale_generation: a.scale_generation,
            width: a.pixel.width,
            height: a.pixel.height,
            render_major: narrow(88)?,
            render_minor: narrow(96)?,
            pitch,
            bytes,
            fourcc,
        })
    }

    pub(super) fn reply(
        &mut self,
        pipeline: &mut Pipeline,
        root: Fid,
        tag: Tag,
        reply: &Reply,
    ) -> Result<bool, Error> {
        if let Phase::Open(offers) = &mut self.phase {
            return offers.reply(tag, reply);
        }
        if !matches!(self.phase, Phase::Pending(t, _, _) if t == tag) {
            return Ok(false);
        }
        let Phase::Pending(_, fid, step) = std::mem::replace(&mut self.phase, Phase::Spent) else {
            unreachable!()
        };
        let (next, step) = match (step, reply) {
            (Step::Walk, Reply::Walk(q)) if q.len() == 1 => {
                (pipeline.lopen(fid, O_RDONLY)?, Step::Open)
            }
            (Step::Open, Reply::Lopen { iounit, .. }) => {
                let count = if *iounit == 0 {
                    SIZE as u32
                } else {
                    (*iounit).min(SIZE as u32)
                };
                (
                    pipeline.read(fid, 0, count)?,
                    Step::Read(Vec::with_capacity(SIZE), count),
                )
            }
            (Step::Read(mut data, unit), Reply::Read(chunk))
                if data.len() < SIZE && !chunk.is_empty() && chunk.len() <= SIZE - data.len() =>
            {
                data.extend_from_slice(chunk);
                let count = unit.min((SIZE - data.len()).max(1) as u32);
                (
                    pipeline.read(fid, data.len() as u64, count)?,
                    Step::Read(data, unit),
                )
            }
            (Step::Read(data, _), Reply::Read(chunk)) if data.len() == SIZE && chunk.is_empty() => {
                let layout = self.decode(&data)?;
                (pipeline.clunk(fid)?, Step::Clunk(layout))
            }
            (Step::Clunk(layout), Reply::Clunk) => {
                let (tag, file) = pipeline.walk(root, &[b"sheet-offer"])?;
                self.phase = Phase::Pending(tag, file, Step::WalkOffer(layout));
                return Ok(true);
            }
            (Step::WalkOffer(layout), Reply::Walk(q)) if q.len() == 1 => {
                (pipeline.lopen(fid, O_WRONLY)?, Step::OpenOffer(layout))
            }
            (Step::OpenOffer(layout), Reply::Lopen { iounit, .. })
                if *iounit == 0 || *iounit >= RECORD as u32 =>
            {
                self.phase = Phase::Open(Offers {
                    layout,
                    file: fid,
                    taken: false,
                    last: 0,
                    freshness: 0,
                    redraw: false,
                    held: None,
                    release: None,
                });
                return Ok(true);
            }
            _ => return Err(BAD),
        };
        self.phase = Phase::Pending(next, fid, step);
        Ok(true)
    }
}

impl ShellConnection {
    /// Queue one read-only discovery after the granted allocation. Drive it
    /// with the ordinary dispatch or poll_io loop on this connection.
    pub fn begin_panel_sheet(&mut self) -> Result<(), Error> {
        self.wire.io_interest()?;
        let sheet = self.wire.sheet.as_mut().ok_or(Error::MissingCapability)?;
        if !matches!(sheet.phase, Phase::Idle) || sheet.placement.is_none() {
            return Err(BAD);
        }
        sheet.phase = Phase::Spent;
        let (tag, fid) = self.wire.pipeline.walk(self.wire.root, &[b"sheet"])?;
        sheet.phase = Phase::Pending(tag, fid, Step::Walk);
        Ok(())
    }

    /// None while pending. A successful take consumes the only result.
    pub fn take_panel_sheet_layout(&mut self) -> Result<Option<Layout>, Error> {
        self.wire.io_interest()?;
        let sheet = self.wire.sheet.as_mut().ok_or(Error::MissingCapability)?;
        match sheet.phase {
            Phase::Pending(..) => Ok(None),
            Phase::Open(ref mut offers) if !offers.taken => {
                offers.taken = true;
                Ok(Some(offers.layout))
            }
            _ => Err(BAD),
        }
    }
}

pub(super) const RECORD: usize = 96;

pub(super) fn prefix(bytes: &[u8]) -> bool {
    bytes.starts_with(b"SS1R") || bytes.starts_with(b"SS1N")
}

struct Held {
    offer: Offer,
    superseded: bool,
    write: Option<Tag>,
    status: Option<Status>,
}

struct Offers {
    layout: Layout,
    file: Fid,
    taken: bool,
    last: u64,
    freshness: u64,
    redraw: bool,
    held: Option<Held>,
    release: Option<Release>,
}

pub(super) enum Notice {
    Redraw(u64),
    Released(Status),
}

impl Offers {
    fn record(
        &self,
        magic: &[u8; 4],
        sequence: u64,
        number: u64,
        freshness: u64,
        status: u64,
    ) -> [u8; RECORD] {
        let mut data = [0; RECORD];
        data[..4].copy_from_slice(magic);
        data[4..8].copy_from_slice(&(RECORD as u32).to_le_bytes());
        let l = self.layout;
        for (chunk, word) in data[8..].chunks_exact_mut(8).zip([
            l.grant.connection_epoch,
            l.grant.content_grant_epoch,
            l.topology,
            sequence,
            number,
            l.allocation.id,
            l.allocation.generation,
            l.output.id,
            l.output.generation,
            freshness,
            status,
        ]) {
            chunk.copy_from_slice(&word.to_le_bytes());
        }
        data
    }

    fn reply(&mut self, tag: Tag, reply: &Reply) -> Result<bool, Error> {
        let Some(held) = self.held.as_mut().filter(|h| h.write == Some(tag)) else {
            return Ok(false);
        };
        if !matches!(reply, Reply::Write(n) if *n == RECORD as u32) {
            return Err(BAD);
        }
        held.write = None;
        self.settle();
        Ok(true)
    }

    fn settle(&mut self) {
        if let Some(Held {
            offer,
            status: Some(status),
            ..
        }) = self
            .held
            .take_if(|h| h.write.is_none() && h.status.is_some())
        {
            self.release = Some(offer.released(status));
        }
    }
}

impl Discovery {
    pub(super) fn event(&self, record: &[u8]) -> Result<(u64, Notice), Error> {
        let Phase::Open(o) = &self.phase else {
            return Err(BAD);
        };
        if record.len() != RECORD {
            return Err(BAD);
        }
        let sequence = u64::from_le_bytes(record[32..40].try_into().unwrap());
        if record.starts_with(b"SS1N") {
            let next = o.freshness.checked_add(1).ok_or(BAD)?;
            if record != o.record(b"SS1N", sequence, 0, next, 0) {
                return Err(BAD);
            }
            return Ok((sequence, Notice::Redraw(next)));
        }
        let h = o.held.as_ref().filter(|h| h.status.is_none()).ok_or(BAD)?;
        let code = u64::from_le_bytes(record[88..].try_into().unwrap());
        let status = match code {
            1 => Status::Copied,
            2 => Status::Withdrawn,
            3 => Status::Late,
            _ => return Err(BAD),
        };
        if (h.superseded && status != Status::Withdrawn)
            || record
                != o.record(
                    b"SS1R",
                    sequence,
                    h.offer.number(),
                    h.offer.freshness(),
                    code,
                )
        {
            return Err(BAD);
        }
        Ok((sequence, Notice::Released(status)))
    }

    pub(super) fn apply(&mut self, notice: Notice) -> Result<(), Error> {
        let Phase::Open(o) = &mut self.phase else {
            return Err(BAD);
        };
        match notice {
            Notice::Redraw(next) => {
                o.freshness = next;
                o.redraw = true;
            }
            Notice::Released(status) => {
                o.held.as_mut().ok_or(BAD)?.status = Some(status);
                o.settle();
            }
        }
        Ok(())
    }
}

impl ShellConnection {
    /// Queue exactly the next offer after painting the current freshness.
    /// Keep the source immutable until this connection returns its release.
    pub fn offer_panel_sheet(&mut self, number: u64, freshness: u64) -> Result<Offer, Error> {
        self.queue_panel_sheet(number, freshness, false)
    }

    /// Finish a draw superseded by a redraw request before submission.
    /// Keep its original freshness and wait for a matching Withdrawn release.
    pub fn offer_superseded_panel_sheet(
        &mut self,
        number: u64,
        freshness: u64,
    ) -> Result<Offer, Error> {
        self.queue_panel_sheet(number, freshness, true)
    }

    fn queue_panel_sheet(
        &mut self,
        number: u64,
        freshness: u64,
        superseded: bool,
    ) -> Result<Offer, Error> {
        self.wire.io_interest()?;
        let sheet = self.wire.sheet.as_mut().ok_or(Error::MissingCapability)?;
        let Phase::Open(o) = &mut sheet.phase else {
            return Err(BAD);
        };
        if freshness > o.freshness {
            return Err(BAD);
        }
        if !o.taken
            || o.last.checked_add(1) != Some(number)
            || superseded != (freshness < o.freshness)
        {
            return Err(Error::InvalidArgument("sheet offer"));
        }
        if o.held.is_some() || o.release.is_some() {
            return Err(Error::QueueSaturated);
        }
        let data = o.record(b"SS1O", 0, number, freshness, 0);
        let tag = self.wire.pipeline.write(o.file, 0, &data)?;
        let (token, offer) = Offer::pair(number, freshness);
        o.last = number;
        o.held = Some(Held {
            offer,
            superseded,
            write: Some(tag),
            status: None,
        });
        Ok(token)
    }

    fn sheet_offers(&mut self) -> Option<&mut Offers> {
        self.wire.io_interest().ok()?;
        let Phase::Open(o) = &mut self.wire.sheet.as_mut()?.phase else {
            return None;
        };
        Some(o)
    }

    /// Only after both the full write reply and matching journal release.
    pub fn take_panel_sheet_release(&mut self) -> Option<Release> {
        self.sheet_offers()?.release.take()
    }

    /// Latest redraw generation, initially zero. A new generation does not release a loan.
    pub fn panel_sheet_freshness(&self) -> Option<u64> {
        self.wire.io_interest().ok()?;
        let Phase::Open(o) = &self.wire.sheet.as_ref()?.phase else {
            return None;
        };
        Some(o.freshness)
    }

    /// Consume the coalesced redraw wake. The current generation remains queryable.
    pub fn take_panel_sheet_redraw(&mut self) -> Option<u64> {
        let o = self.sheet_offers()?;
        std::mem::take(&mut o.redraw).then_some(o.freshness)
    }
}
