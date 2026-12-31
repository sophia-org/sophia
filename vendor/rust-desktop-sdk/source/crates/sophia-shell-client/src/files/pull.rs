//! Protected pixel source. Only an attached bar or launcher can opt in. The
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
pub(super) const LAUNCHER: u64 = 0x1000_09a0;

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

    /// Exact revision 19 offer for a protected launcher that draws in one
    /// inherited source. Use [`ShellConnection::from_attached`], then
    /// [`crate::NativeLauncherSession::pull_bind`].
    pub const fn launcher_pull(handshake_timeout: std::time::Duration) -> Self {
        Self {
            minimum_revision: 19,
            maximum_revision: 19,
            required_capabilities: LAUNCHER,
            handshake_timeout,
        }
    }
}

/// The one revision that each request may be made at. The bar-only
/// profile stays behind its explicit experimental feature.
pub(super) fn revision(required: u64) -> Option<u16> {
    match required {
        PAIR | LAUNCHER => Some(19),
        REQUIRED if cfg!(any(test, feature = "experimental-panel-pull")) => Some(19),
        #[cfg(feature = "experimental-target-pointer")]
        super::pointer::REQUIRED => Some(sophia_shell_protocol::shell_r20::REVISION),
        _ => None,
    }
}
pub(super) fn selected(caps: u64) -> bool {
    caps == LAUNCHER || caps & 2 != 0 && revision(caps ^ 2).is_some()
}
/// A bar with an optional popout.
pub(super) fn paired(caps: u64) -> bool {
    selected(caps) && caps != REQUIRED | 2 && caps != LAUNCHER
}
mod launcher;
mod pair;
use launcher::Launcher;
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
    launcher: Option<Launcher>,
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
/// A granted allocation that a source can hold.
fn valid(a: &ContentAllocationResult) -> bool {
    a.status == 1
        && a.reason == 0
        && ![
            a.grant.content_grant_epoch,
            a.output.id,
            a.output.generation,
            a.allocation.id,
            a.allocation.generation,
        ]
        .contains(&0)
        && (1..=ExclusivePanel::CAPACITY as u64 / 4)
            .contains(&(u64::from(a.pixel.width) * u64::from(a.pixel.height)))
}
fn binding(a: &ContentAllocationResult) -> Binding {
    Binding {
        prefix: *b"SP1",
        grant: a.grant,
        channel: a.grant.content_grant_epoch,
        allocation: a.allocation,
        output: a.output,
        width: a.pixel.width,
        height: a.pixel.height,
    }
}
impl Panel {
    pub(super) fn status(&mut self, seq: u64, record: &[u8]) -> Result<(), Error> {
        let late_cancel = self.pair.is_some() || self.launcher.is_some();
        self.phase.status(seq, record, late_cancel)?;
        if let Some(launcher) = &mut self.launcher
            && matches!(self.phase, Phase::Release(_, false))
        {
            launcher.accepted()?;
        }
        if let Some(pair) = &mut self.pair {
            pair.status(matches!(self.phase, Phase::Release(_, false)))?;
        }
        Ok(())
    }
    pub(super) fn observe(&mut self, item: &crate::wire::Inbound) -> Result<(), Error> {
        if let Some(pair) = &mut self.pair {
            pair.observe(self.binding, self.topology, item)?;
        }
        if let Some(launcher) = &mut self.launcher {
            launcher.observe(item);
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
        if let Some(launcher) = &mut self.launcher
            && launcher.read == Some(tag)
        {
            if !matches!(reply, Reply::Read(b) if *b == self.binding.discovery(self.topology)) {
                return Err(INVALID);
            }
            launcher.read = None;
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
    fn status(&mut self, seq: u64, record: &[u8], late_cancel: bool) -> Result<(), Error> {
        *self = match *self {
            Phase::Request(frame) if frame.status(seq, record, true)? => {
                Phase::Release(frame, true)
            }
            Phase::Status(frame) if late_cancel && frame.status(seq, record, true)? => {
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
    /// Open the pull file and check the first discovery, up to `deadline`.
    fn open_source(
        &mut self,
        source: ExclusivePanel,
        a: &ContentAllocationResult,
        topology: u64,
        deadline: Instant,
    ) -> Result<(), Error> {
        if a.grant.connection_epoch != self.epoch || topology == 0 || !valid(a) {
            return Err(INVALID);
        }
        let binding = binding(a);
        let pipeline = &mut self.pipeline;
        let fid = open_fixed(pipeline, self.root, b"pixel-pull-v1", O_RDWR, deadline)?;
        let bytes = if paired(self.capabilities) { 136 } else { 88 };
        let tag = pipeline.read(fid, 0, bytes)?;
        if !matches!(pipeline.wait(tag, deadline)?, Reply::Read(b) if b == binding.discovery(topology))
        {
            return Err(INVALID);
        }
        self.pull = Some(Panel {
            fid,
            pair: None,
            launcher: None,
            loans: PanelLoans::new(source),
            binding,
            topology,
            number: 0,
            write: None,
            phase: Phase::Free,
        });
        Ok(())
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
        if !selected(wire.capabilities)
            || wire.capabilities == LAUNCHER
            || revision(wire.capabilities ^ 2) != Some(self.welcome.selected_revision)
            || (paired(wire.capabilities)
                && (a.parent != ContentAllocationId::default()
                    || a.scale_generation == 0
                    || a.scale_numerator == 0
                    || a.scale_denominator == 0))
            || wire.pull.is_some()
            || a.grant.connection_epoch != wire.epoch
            || topology == 0
            || !valid(a)
        {
            return Err(INVALID);
        }
        let pair = if paired(wire.capabilities) {
            Some(Pair::new(a, wire.pair_limits.take().ok_or(INVALID)?)?)
        } else {
            None
        };
        wire.open_source(source, a, topology, deadline)?;
        wire.pull.as_mut().ok_or(INVALID)?.pair = pair;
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

#[cfg(all(test, feature = "experimental-target-pointer"))]
#[path = "../../tests/support/target_pointer.rs"]
mod pointer_tests;
#[cfg(test)]
#[path = "../../tests/support/panel_source.rs"]
mod tests;
