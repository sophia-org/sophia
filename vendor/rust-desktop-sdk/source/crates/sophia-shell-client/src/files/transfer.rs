//! Private control lane. The 9P pipeline still owns all tags, reads and
//! acknowledgements. A second stream carries only requested pixel bytes.
use super::{Fid, O_RDWR, Pipeline, Reply, Tag};
use crate::panel_trial::{
    Area, Key, Outcome, Progress, REVISION, Released, SELECTED, Site, Target,
};
use crate::{ShellClientError as Error, ShellConnection};
use sophia_pixel_transfer::{Producer, Scope};
use sophia_shell_protocol::{
    ContentLimits, ContentOutputId, ContentReason, ContentResourceId, ContentResourceStatus,
};
use std::os::{fd::BorrowedFd, unix::net::UnixStream};

const BAD: Error = Error::Protocol("panel transfer");
const HEADER: usize = 40;
const ENTRY: usize = 48;
const RECORD: usize = 96;
const META: usize = 128;

fn word(record: &[u8], offset: usize) -> u64 {
    u64::from_le_bytes(record[offset..offset + 8].try_into().unwrap())
}
pub(super) fn prefix(record: &[u8]) -> bool {
    record.starts_with(b"PT3Q") || record.starts_with(b"PT3R")
}

struct Held {
    key: Key,
    write: Option<Tag>,
    status: Option<(Outcome, u16)>,
    receipt: Option<Released>,
}
struct Ready {
    scope: Scope,
    topology: u64,
    sites: Vec<Site>,
    producer: Producer<Vec<u8>>,
    lanes: Vec<Option<Held>>,
}
pub(super) struct Channel {
    limits: ContentLimits,
    topology: u64,
    outputs: Vec<ContentOutputId>,
    file: Fid,
    open: Option<(Tag, Opening)>,
    socket: Option<UnixStream>,
    ready: Option<Ready>,
}
enum Opening {
    Walk,
    Open,
    Read(Vec<u8>),
}
pub(super) struct Event {
    index: usize,
    key: Key,
    request: Option<(Area, u64)>,
    reason: u64,
}

impl Channel {
    fn discovery_size(&self) -> usize {
        HEADER + ENTRY * self.outputs.len()
    }
    fn discover(&mut self, record: &[u8]) -> Result<(), Error> {
        let limits = &self.limits;
        if record.len() != self.discovery_size()
            || &record[..4] != b"PT3D"
            || record[4..8] != (self.discovery_size() as u32).to_le_bytes()
        {
            return Err(BAD);
        }
        let scope = Scope {
            connection: word(record, 8),
            grant: word(record, 16),
            channel: word(record, 24),
        };
        let topology = word(record, 32);
        if scope.connection != limits.grant.connection_epoch
            || scope.grant != limits.grant.content_grant_epoch
            || topology == 0
            || topology != self.topology
        {
            return Err(BAD);
        }
        let site = |n| -> Result<Site, Error> {
            let target = Target {
                id: word(record, n),
                generation: word(record, n + 8),
                width: word(record, n + 32).try_into().map_err(|_| BAD)?,
                height: word(record, n + 40).try_into().map_err(|_| BAD)?,
            };
            let output = ContentOutputId {
                id: word(record, n + 16),
                generation: word(record, n + 24),
            };
            if output.id == 0
                || output.generation == 0
                || target.width > limits.max_width_px
                || target.height > limits.max_height_px
                || u64::from(target.width) * u64::from(target.height)
                    > limits.max_resource_bytes / 4
                || target.width > u32::MAX / 4
            {
                return Err(BAD);
            }
            Ok(Site { target, output })
        };
        let mut sites = Vec::<Site>::with_capacity(self.outputs.len());
        for offset in (HEADER..record.len()).step_by(ENTRY) {
            let s = site(offset)?;
            if !self.outputs.contains(&s.output)
                || sites
                    .iter()
                    .any(|prev| prev.output.id == s.output.id || prev.target.id == s.target.id)
            {
                return Err(BAD);
            }
            sites.push(s);
        }
        let producer = Producer::new(
            scope,
            &sites.iter().map(|s| s.target).collect::<Vec<_>>(),
            self.socket.take().ok_or(BAD)?,
        )
        .map_err(|_| BAD)?;
        self.ready = Some(Ready {
            scope,
            topology,
            sites,
            producer,
            lanes: self.outputs.iter().map(|_| None).collect(),
        });
        Ok(())
    }

    pub(super) fn reply(
        &mut self,
        pipeline: &mut Pipeline,
        tag: Tag,
        reply: &Reply,
    ) -> Result<bool, Error> {
        if let Some((_, step)) = self.open.take_if(|(t, _)| *t == tag) {
            self.open = match (step, reply) {
                (Opening::Walk, Reply::Walk(q)) if q.len() == 1 => {
                    Some((pipeline.lopen(self.file, O_RDWR)?, Opening::Open))
                }
                (Opening::Open, Reply::Lopen { .. }) => Some((
                    pipeline.read(self.file, 0, self.discovery_size() as u32)?,
                    Opening::Read(Vec::new()),
                )),
                (Opening::Read(mut buf), Reply::Read(b))
                    if !b.is_empty() && b.len() <= self.discovery_size() - buf.len() =>
                {
                    buf.extend(b);
                    if buf.len() == self.discovery_size() {
                        self.discover(&buf)?;
                        None
                    } else {
                        Some((
                            pipeline.read(
                                self.file,
                                buf.len() as u64,
                                (self.discovery_size() - buf.len()) as u32,
                            )?,
                            Opening::Read(buf),
                        ))
                    }
                }
                _ => return Err(BAD),
            };
            return Ok(true);
        }
        if let Some(ready) = &mut self.ready {
            for h in ready.lanes.iter_mut().flatten() {
                if h.write == Some(tag) {
                    if !matches!(reply, Reply::Write(n) if *n == META as u32) {
                        return Err(BAD);
                    }
                    h.write = None;
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    pub(super) fn event(&self, b: &[u8]) -> Result<(u64, Event), Error> {
        if b.len() != RECORD || !prefix(b) || b[4..8] != (RECORD as u32).to_le_bytes() {
            return Err(BAD);
        }
        let ready = self.ready.as_ref().ok_or(BAD)?;
        let index = ready
            .lanes
            .iter()
            .position(|l| l.as_ref().is_some_and(|h| h.key.number == word(b, 40)))
            .ok_or(BAD)?;
        let key = ready.lanes[index].as_ref().ok_or(BAD)?.key;
        if [
            word(b, 8),
            word(b, 16),
            word(b, 24),
            word(b, 48),
            word(b, 56),
        ] != [
            key.scope.connection,
            key.scope.grant,
            key.scope.channel,
            key.resource,
            key.generation,
        ] {
            return Err(BAD);
        }
        let reason = word(b, 88);
        let request = if b.starts_with(b"PT3Q") {
            if reason != 0 {
                return Err(BAD);
            }
            let field = |at: usize| u32::from_le_bytes(b[at..at + 4].try_into().unwrap());
            Some((
                Area {
                    x: field(64),
                    y: field(68),
                    width: field(72),
                    height: field(76),
                },
                word(b, 80),
            ))
        } else {
            if b[64..88] != [0; 24] {
                return Err(BAD);
            }
            None
        };
        Ok((
            word(b, 32),
            Event {
                index,
                key,
                request,
                reason,
            },
        ))
    }

    pub(super) fn status(&mut self, number: u64, s: &ContentResourceStatus) -> Result<(), Error> {
        let ready = self.ready.as_mut().ok_or(BAD)?;
        let h = ready
            .lanes
            .iter_mut()
            .flatten()
            .find(|h| h.key.number == number)
            .ok_or(BAD)?;
        if s.grant != self.limits.grant
            || s.resource.id != h.key.resource
            || s.resource.generation != h.key.generation
            || s.next_ordinal != 0
            || h.status.is_some()
        {
            return Err(BAD);
        }
        let outcome = match s.status {
            2 if s.reason == 0 => Outcome::Accepted,
            3 if s.reason != 0 => Outcome::Failed(s.reason),
            4 if s.reason == ContentReason::Cancelled as u16 => Outcome::Cancelled,
            _ => return Err(BAD),
        };
        ready
            .producer
            .status(h.key, outcome, s.admitted_bytes)
            .map_err(|_| BAD)?;
        h.status = Some((outcome, s.reason));
        Ok(())
    }

    pub(super) fn apply(&mut self, event: Event) -> Result<(), Error> {
        let ready = self.ready.as_mut().ok_or(BAD)?;
        let h = ready.lanes[event.index].as_mut().ok_or(BAD)?;
        if h.key != event.key || h.receipt.is_some() {
            return Err(BAD);
        }
        if let Some((area, bytes)) = event.request {
            return ready.producer.request(h.key, area, bytes).map_err(|_| BAD);
        }
        let (outcome, reason) = h.status.ok_or(BAD)?;
        if event.reason != u64::from(reason) {
            return Err(BAD);
        }
        let bytes = ready.producer.release(h.key, outcome).map_err(|_| BAD)?;
        h.receipt = Some(Released {
            key: h.key,
            outcome,
            bytes,
        });
        Ok(())
    }
}

impl ShellConnection {
    /// Begin the one private discovery walk after all panels have their
    /// allocations. poll_io continues it without a second reader of events.
    pub fn begin_panel_transfer(
        &mut self,
        limits: &ContentLimits,
        facts: &sophia_shell_protocol::ContentOutputFacts,
        socket: UnixStream,
    ) -> Result<(), Error> {
        self.wire.io_interest()?;
        let count = facts.outputs.len();
        if facts.facts_generation == 0
            || facts.grant != limits.grant
            || !matches!(count, 1 | 2)
            || facts
                .outputs
                .iter()
                .any(|f| f.output.id == 0 || f.output.generation == 0)
            || matches!(facts.outputs.as_slice(), [a,b] if a.output.id == b.output.id)
            || limits.validate().is_err()
            || self.wire.revision != REVISION
            || self.wire.capabilities != SELECTED
            || self.wire.epoch != limits.grant.connection_epoch
            || self.wire.trial.is_some()
            || self.wire.image_enabled
            || self.wire.descriptor
            || self.wire.native_launcher
            || limits.pixel_format_mask & 1 == 0
            || (limits.max_outputs as usize) < count
            || (limits.max_allocations_total as usize) < count
        {
            return Err(Error::MissingCapability);
        }
        let (tag, file) = self.wire.pipeline.walk(self.wire.root, &[b"pixel-trial"])?;
        self.wire.trial = Some(Box::new(Channel {
            limits: limits.clone(),
            topology: facts.facts_generation,
            outputs: facts.outputs.iter().map(|f| f.output).collect(),
            file,
            open: Some((tag, Opening::Walk)),
            socket: Some(socket),
            ready: None,
        }));
        Ok(())
    }

    /// Check the identities and dimensions against the allocation replies
    /// before drawing. Order need not match the site order in those replies.
    pub fn panel_sites(&self) -> Option<&[Site]> {
        Some(&self.wire.trial.as_ref()?.ready.as_ref()?.sites)
    }

    /// Queue metadata on the existing 9P connection. The SDK takes the
    /// immutable BGRA vector until terminal status AND release. A failed
    /// write has no retry on this trial stream.
    pub fn offer_panel(
        &mut self,
        number: u64,
        site: Site,
        resource: ContentResourceId,
        damage: Area,
        pixels: Vec<u8>,
    ) -> Result<Key, Error> {
        self.wire.io_interest()?;
        let channel = self.wire.trial.as_mut().ok_or(Error::MissingCapability)?;
        let ready = channel.ready.as_mut().ok_or(Error::QueueSaturated)?;
        let index = ready
            .sites
            .iter()
            .position(|s| *s == site)
            .ok_or(Error::InvalidArgument("panel site"))?;
        if ready.lanes[index].is_some() {
            return Err(Error::QueueSaturated);
        }
        let t = site.target;
        let key = Key {
            scope: ready.scope,
            number,
            target: t,
            resource: resource.id,
            generation: resource.generation,
        };
        let mut b = Vec::with_capacity(META);
        b.extend(b"PT3O");
        b.extend((META as u32).to_le_bytes());
        for v in [
            ready.scope.connection,
            ready.scope.grant,
            ready.scope.channel,
            number,
            resource.id,
            resource.generation,
            t.id,
            t.generation,
            site.output.id,
            site.output.generation,
            ready.topology,
        ] {
            b.extend(v.to_le_bytes());
        }
        for v in [
            t.width,
            t.height,
            t.width * 4,
            1,
            damage.x,
            damage.y,
            damage.width,
            damage.height,
        ] {
            b.extend(v.to_le_bytes());
        }
        ready
            .producer
            .offer(key, damage, pixels)
            .map_err(|_| Error::InvalidArgument("panel metadata or pixels"))?;
        let write = match self.wire.pipeline.write(channel.file, 0, &b) {
            Ok(tag) => tag,
            Err(e) => {
                ready.producer.close();
                return Err(e.into());
            }
        };
        ready.lanes[index] = Some(Held {
            key,
            write: Some(write),
            status: None,
            receipt: None,
        });
        Ok(key)
    }

    /// Poll this descriptor for OUT beside the normal connection. A source
    /// held for later display does not request writability.
    pub fn panel_writable(&self) -> Option<BorrowedFd<'_>> {
        self.wire
            .trial
            .as_ref()?
            .ready
            .as_ref()?
            .producer
            .writable()
    }

    /// One bounded write on the selected channel. Also call poll_io on
    /// each pass to receive the requests. A broken stream ends the trial.
    pub fn pump_panel(&mut self) -> Result<Progress, Error> {
        self.wire.io_interest()?;
        let channel = self.wire.trial.as_mut().ok_or(Error::MissingCapability)?;
        match &mut channel.ready {
            None => Ok(Progress::Idle),
            Some(r) => r
                .producer
                .turn()
                .map_err(|_| Error::Io("panel data stream".into())),
        }
    }

    /// Returns a source at most once, after terminal status, source release
    /// and the offer's write reply have all arrived.
    pub fn take_panel_release(&mut self) -> Option<Released> {
        let ready = self.wire.trial.as_mut()?.ready.as_mut()?;
        ready.take_release(None)
    }

    /// Drain only this output's exact offer. Leave a completed release
    /// for the other output until its presentation is visited.
    pub fn take_panel_release_for(&mut self, number: u64) -> Option<Released> {
        self.wire
            .trial
            .as_mut()?
            .ready
            .as_mut()?
            .take_release(Some(number))
    }

    /// True only for the exact negotiated private profile.
    pub fn is_panel_transfer(&self) -> bool {
        self.wire.revision == REVISION && self.wire.capabilities == SELECTED
    }
}

impl Ready {
    fn take_release(&mut self, number: Option<u64>) -> Option<Released> {
        let lane = self.lanes.iter_mut().find(|l| {
            l.as_ref().is_some_and(|h| {
                h.receipt.is_some() && h.write.is_none() && number.is_none_or(|n| n == h.key.number)
            })
        })?;
        lane.take()?.receipt
    }
}

#[cfg(test)]
#[path = "../../tests/support/transfer.rs"]
mod tests;
