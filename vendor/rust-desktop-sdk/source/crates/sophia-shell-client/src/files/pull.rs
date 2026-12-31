//! Protected panel source. Only the attached bar can opt in. The
//! connection keeps the source from one complete offer through status and matching return.
use super::{FileWire, O_RDWR, connect::open_fixed};
use crate::{ShellClientError as Error, ShellConnection};
use sophia_9p_client::pipeline::Reply;
use sophia_9p_records::{Fid, Tag};
use sophia_image_producer::{ExclusivePanel, OwnedRingSlotFill, PanelLoans, RingUpload};
use sophia_shell_protocol::{
    ContentAllocationId, ContentAllocationResult, ContentResourceId,
    pixel_records::{Binding, Frame},
};
use std::time::Instant;

pub(super) const REQUIRED: u64 = 0x1004_0781;
pub(super) const PAIR: u64 = 0x3004_0781;

impl crate::ShellClientOptions {
    /// Exact revision 19 offer for a protected bar and one optional popout.
    /// Use [`ShellConnection::from_attached`] on the authenticated connection.
    pub const fn panel_pull(handshake_timeout: std::time::Duration) -> Self {
        Self {
            minimum_revision: 19,
            maximum_revision: 19,
            required_capabilities: PAIR,
            handshake_timeout,
        }
    }
}

/// The bar-only profile stays behind its explicit experimental feature.
pub(super) fn offered(caps: u64) -> bool {
    caps == PAIR || (caps == REQUIRED && cfg!(any(test, feature = "experimental-panel-pull")))
}
pub(super) fn selected(caps: u64) -> bool {
    caps & 2 != 0 && offered(caps ^ 2)
}
mod pair;
use pair::Pair;
const INVALID: Error = Error::Protocol("panel transfer ordering or binding");

#[derive(Clone, Copy)]
pub(super) enum Phase {
    Free,
    Filling,
    Request(Frame),
    Status(Frame),
    Release(Frame, bool),
    Released,
}
pub(super) struct Panel {
    pub(super) pair: Option<Pair>,
    fid: Fid,
    loans: PanelLoans,
    binding: Binding,
    topology: u64,
    number: u64,
    write: Option<Tag>,
    pub(super) phase: Phase,
}

fn extent(b: Binding) -> usize {
    b.width as usize * b.height as usize * 4
}
impl Panel {
    pub(super) fn status(&mut self, seq: u64, record: &[u8]) -> Result<(), Error> {
        self.phase.status(seq, record, self.pair.is_some())?;
        if let Some(pair) = &mut self.pair {
            pair.status(matches!(self.phase, Phase::Release(_, false)))?;
        }
        Ok(())
    }
    pub(super) fn observe(&mut self, item: &crate::wire::Inbound) -> Result<(), Error> {
        if let Some(pair) = &mut self.pair {
            pair.observe(self.binding, self.topology, item)?;
        }
        Ok(())
    }

    pub(super) fn reply(&mut self, tag: Tag, reply: &Reply) -> Result<bool, Error> {
        if let Some(pair) = &mut self.pair
            && pair.read == Some(tag)
        {
            pair.discovered(self.binding, self.topology, reply)?;
            return Ok(true);
        }
        if self.write != Some(tag) {
            return Ok(false);
        }
        if !matches!(reply, Reply::Write(128)) {
            return Err(INVALID);
        }
        self.write = None;
        Ok(true)
    }
    pub(super) fn allows(
        &self,
        value: &sophia_shell_protocol::shell_files::ShellFrameRecord,
    ) -> bool {
        self.number != 0
            && matches!(self.phase, Phase::Free)
            && match (&self.pair, value) {
                (Some(pair), sophia_shell_protocol::shell_files::ShellFrameRecord::Commit(c)) => {
                    pair.allows(self.binding, self.topology, c)
                }
                _ => matches_binding(self.binding, self.topology, value),
            }
    }
}

fn matches_binding(
    b: Binding,
    topology: u64,
    value: &sophia_shell_protocol::shell_files::ShellFrameRecord,
) -> bool {
    use sophia_shell_protocol::shell_files::ShellFrameRecord::*;
    match value {
        Open { key, .. } | Close { key, .. } => {
            key.grant == b.grant
                && key.allocation == b.allocation
                && key.output == b.output
                && key.facts_generation == topology
        }
        Commit(c) => {
            let v = &c.candidate;
            c.image.is_none()
                && v.grant == b.grant
                && v.output == b.output
                && v.facts_generation == topology
                && matches!(v.surfaces.as_slice(), [s] if s.allocation==b.allocation)
                && v.placements.len() == 1
        }
        _ => false,
    }
}

impl Phase {
    fn status(&mut self, seq: u64, record: &[u8], pair: bool) -> Result<(), Error> {
        *self = match *self {
            Phase::Request(frame) if frame.status(seq, record, true)? => {
                Phase::Release(frame, true)
            }
            Phase::Status(frame) if pair && frame.status(seq, record, true)? => {
                Phase::Release(frame, true)
            }
            Phase::Status(frame) if frame.accepted(seq, record)? => Phase::Release(frame, false),
            _ => return Err(INVALID),
        };
        Ok(())
    }
    fn notice(&mut self, last: u64, record: &[u8]) -> Result<u64, Error> {
        let seq = u64::from_le_bytes(record.get(32..40).ok_or(INVALID)?.try_into().unwrap());
        if last.checked_add(1) != Some(seq) {
            return Err(INVALID);
        }
        *self = match *self {
            Phase::Request(frame) if record == frame.request(seq) => Phase::Status(frame),
            Phase::Release(frame, cancelled) if record == frame.return_loan(seq, cancelled) => {
                Phase::Released
            }
            _ => return Err(INVALID),
        };
        Ok(seq)
    }
}

impl FileWire {
    pub(super) fn panel_notice(&mut self) -> Result<bool, Error> {
        if self.object_fetch.is_some() || self.retained_event.is_some() || self.event_buf.len() < 8
        {
            return Ok(false);
        }
        if self.event_buf[4..8] != 96u32.to_le_bytes() {
            return Err(INVALID);
        }
        if self.event_buf.len() < 96 {
            return Ok(false);
        }
        self.ack_ready = self
            .pull
            .as_mut()
            .ok_or(INVALID)?
            .phase
            .notice(self.ack_ready, &self.event_buf[..96])?;
        self.event_buf.drain(..96);
        self.progress += 1;
        Ok(true)
    }
    fn panel_mut(&mut self) -> Result<&mut Panel, Error> {
        self.io_interest()?;
        self.pull.as_mut().ok_or(INVALID)
    }
}

impl ShellConnection {
    /// Single bounded startup exchange after the acknowledged allocation.
    /// A failure requires disconnect. No rebinding or resizing this source.
    pub fn bind_panel_source(
        &mut self,
        source: ExclusivePanel,
        a: &ContentAllocationResult,
        topology: u64,
        deadline: Instant,
    ) -> Result<(), Error> {
        let wire = &mut self.wire;
        let (width, height) = (a.pixel.width, a.pixel.height);
        if self.welcome.selected_revision != 19
            || !selected(wire.capabilities)
            || (wire.capabilities == PAIR | 2
                && (a.parent != ContentAllocationId::default()
                    || a.scale_generation == 0
                    || a.scale_numerator == 0
                    || a.scale_denominator == 0))
            || wire.pull.is_some()
            || a.grant.connection_epoch != wire.epoch
            || a.grant.content_grant_epoch == 0
            || a.status != 1
            || a.reason != 0
            || [
                topology,
                a.output.id,
                a.output.generation,
                a.allocation.id,
                a.allocation.generation,
            ]
            .contains(&0)
            || !(1..=ExclusivePanel::CAPACITY as u64 / 4)
                .contains(&(u64::from(width) * u64::from(height)))
        {
            return Err(INVALID);
        }
        let pair = if wire.capabilities == PAIR | 2 {
            Some(Pair::new(a, wire.pair_limits.take().ok_or(INVALID)?)?)
        } else {
            None
        };
        let binding = Binding {
            prefix: *b"SP1",
            grant: a.grant,
            channel: a.grant.content_grant_epoch,
            allocation: a.allocation,
            output: a.output,
            width,
            height,
        };
        let fid = open_fixed(
            &mut wire.pipeline,
            wire.root,
            b"pixel-pull-v1",
            O_RDWR,
            deadline,
        )?;
        let tag = wire.pipeline.read(
            fid,
            0,
            if wire.capabilities == PAIR | 2 {
                136
            } else {
                88
            },
        )?;
        if !matches!(wire.pipeline.wait(tag,deadline)?,Reply::Read(b) if b==binding.discovery(topology))
        {
            return Err(INVALID);
        }
        wire.pull = Some(Panel {
            fid,
            pair,
            loans: PanelLoans::new(source),
            binding,
            topology,
            number: 0,
            write: None,
            phase: Phase::Free,
        });
        Ok(())
    }
    /// Lend exactly the allocated area to the existing direct-fill worker.
    pub fn panel_fill(&mut self, bytes: usize) -> Result<OwnedRingSlotFill, Error> {
        let p = self.wire.panel_mut()?;
        if !matches!(p.phase, Phase::Free)
            || (bytes != extent(p.binding)
                && p.pair
                    .as_ref()
                    .and_then(Pair::ready)
                    .is_none_or(|b| bytes != extent(b)))
        {
            return Err(INVALID);
        }
        let fill = p.loans.lend(bytes).ok_or(INVALID)?;
        if let Some(pair) = &mut p.pair {
            pair.fill = pair.ready().map(|b| b.allocation);
        }
        p.phase = Phase::Filling;
        Ok(fill)
    }
    /// Return an unpublished payload without spending a sequence number.
    pub fn panel_abort(&mut self, fill: &mut OwnedRingSlotFill) -> Result<(), Error> {
        let p = self.wire.panel_mut()?;
        if !matches!(p.phase, Phase::Filling) || !p.loans.reclaim(fill) {
            return Err(INVALID);
        }
        p.phase = Phase::Free;
        Ok(())
    }
    /// Queue exactly one full transfer. Never retry an ambiguous failure.
    pub fn panel_offer(
        &mut self,
        fill: &mut OwnedRingSlotFill,
        u: RingUpload,
    ) -> Result<u64, Error> {
        let wire = &mut self.wire;
        let p = wire.panel_mut()?;
        let b = if (u.allocation, u.allocation_generation)
            == (p.binding.allocation.id, p.binding.allocation.generation)
        {
            p.binding
        } else {
            let pair = p.pair.as_ref().ok_or(INVALID)?;
            pair.ready()
                .filter(|b| Some(b.allocation) == pair.fill)
                .ok_or(INVALID)?
        };
        let resource = ContentResourceId {
            id: u.resource,
            generation: u.resource_generation,
        };
        if !matches!(p.phase, Phase::Filling)
            || (u.width, u.height) != (b.width, b.height)
            || (u.allocation, u.allocation_generation) != (b.allocation.id, b.allocation.generation)
            || (u.output, u.output_generation) != (b.output.id, b.output.generation)
            || u.topology_generation != p.topology
            || u.resource == 0
            || u.resource_generation == 0
            || fill.pixels_mut().map_err(|_| INVALID)?.len() != extent(b)
            || p.pair
                .as_ref()
                .is_some_and(|pair| !pair.available(resource, b.allocation != p.binding.allocation))
            || !p.loans.reclaim(fill)
        {
            return Err(INVALID);
        }
        p.number = p.number.checked_add(1).ok_or(INVALID)?;
        if let Some(pair) = &mut p.pair {
            pair.offered(resource, b.allocation, b.allocation != p.binding.allocation);
        }
        let frame = b.frame(p.number, resource);
        let packet = frame.offer(p.topology);
        let fid = p.fid;
        let n = p.number;
        let tag = wire.pipeline.write(fid, 0, &packet)?;
        let p = wire.pull.as_mut().ok_or(INVALID)?;
        p.phase = Phase::Request(frame);
        p.write = Some(tag);
        Ok(n)
    }
    /// Release permits source reuse only. The retained resource still needs
    /// its own terminal and release from the ordered shell journal.
    pub fn panel_settle(&mut self, number: u64) -> Result<bool, Error> {
        let p = self.wire.panel_mut()?;
        if number != p.number || matches!(p.phase, Phase::Free | Phase::Filling) {
            return Err(INVALID);
        }
        if !matches!(p.phase, Phase::Released) || p.write.is_some() {
            return Ok(false);
        }
        p.phase = Phase::Free;
        Ok(true)
    }
}

#[cfg(test)]
#[path = "../../tests/support/panel_source.rs"]
mod tests;
