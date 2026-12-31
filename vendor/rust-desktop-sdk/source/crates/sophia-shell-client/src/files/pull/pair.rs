//! State specific to the exact two-target profile. A dismissed allocation
//! cannot authorize a new offer, but its outstanding loan still owns SP1R.
use super::*;
use crate::wire::Inbound;
use sophia_shell_protocol::{
    ContentLimits, ContentResourceRetire, ShellContentRecord, TransactionId,
    shell_files::{ShellFileKind, ShellFrameCommit, ShellFrameRecord},
};
use std::collections::BTreeMap;

struct Picture {
    popout: bool,
    generation: u64,
    accepted: Option<ContentAllocationId>,
    /// The retirement that Session will answer with ResourceReleased.
    retiring: Option<TransactionId>,
}

#[derive(Clone, Copy)]
struct Scene {
    transaction: TransactionId,
    generation: u64,
    stream: u64,
    pictures: [Option<ContentResourceId>; 2],
    retire: Option<(TransactionId, ContentResourceId)>,
}

pub(in crate::files) struct Pair {
    limits: Box<ContentLimits>,
    bar: ContentAllocationResult,
    child: Option<ContentAllocationResult>,
    last: Option<ContentAllocationId>,
    pub(super) read: Option<Tag>,
    pub(super) fill: Option<ContentAllocationId>,
    resources: BTreeMap<u64, Picture>,
    offer: Option<(ContentResourceId, ContentAllocationId)>,
    staged: Option<Scene>,
    /// Retirements queued with the group being encoded.
    staged_retires: Vec<(TransactionId, ContentResourceId)>,
    pending: Option<Scene>,
    shown: [Option<ContentResourceId>; 2],
}

fn discovery(bar: Binding, child: Binding, topology: u64) -> Vec<u8> {
    let mut bytes = bar.discovery(topology);
    bytes[4..8].copy_from_slice(&136u32.to_le_bytes());
    bytes.extend_from_slice(&child.discovery(topology)[40..]);
    bytes
}

pub(super) fn fits(l: &ContentLimits, a: &ContentAllocationResult) -> bool {
    let (w, h) = (a.pixel.width, a.pixel.height);
    l.grant == a.grant
        && (1..=l.max_width_px).contains(&w)
        && (1..=l.max_height_px).contains(&h)
        && u64::from(w) * u64::from(h) <= l.max_resource_bytes / 4
}
impl Pair {
    pub(super) fn new(
        a: &ContentAllocationResult,
        limits: Box<ContentLimits>,
    ) -> Result<Self, Error> {
        if !fits(&limits, a) {
            return Err(INVALID);
        }
        Ok(Self {
            limits,
            bar: a.clone(),
            child: None,
            last: None,
            read: None,
            fill: None,
            resources: BTreeMap::new(),
            offer: None,
            staged: None,
            staged_retires: Vec::new(),
            pending: None,
            shown: [None; 2],
        })
    }
    fn validate(&self, a: &ContentAllocationResult) -> Result<(), Error> {
        let b = &self.bar;
        let cap = self.limits.max_popout_extent_px;
        if self.child.is_some()
            || !fits(&self.limits, a)
            || self.limits.max_popouts_per_output == 0
            || self.limits.max_allocations_per_output < 2
            || self.limits.max_allocations_total < 2
            || a.grant != b.grant
            || a.output != b.output
            || a.parent != b.allocation
            || a.status != 1
            || a.reason != 0
            || a.allocation == b.allocation
            || self.last == Some(a.allocation)
            || a.allocation.id == 0
            || a.allocation.generation == 0
            || a.scale_generation != b.scale_generation
            || a.scale_numerator != b.scale_numerator
            || a.scale_denominator != b.scale_denominator
            || !(1..=cap).contains(&a.pixel.width)
            || !(1..=cap).contains(&a.pixel.height)
        {
            return Err(INVALID);
        }
        Ok(())
    }
    fn binding(&self) -> Option<Binding> {
        let a = self.child.as_ref()?;
        Some(Binding {
            prefix: *b"SP1",
            grant: a.grant,
            channel: a.grant.content_grant_epoch,
            allocation: a.allocation,
            output: a.output,
            width: a.pixel.width,
            height: a.pixel.height,
        })
    }
    pub(super) fn ready(&self) -> Option<Binding> {
        if self.read.is_some() {
            None
        } else {
            self.binding()
        }
    }
    pub(super) fn discovered(
        &mut self,
        bar: Binding,
        topology: u64,
        reply: &Reply,
    ) -> Result<(), Error> {
        let mut child = self.binding().ok_or(INVALID)?;
        child.channel = bar.channel;
        if !matches!(reply,Reply::Read(bytes) if *bytes==discovery(bar,child,topology)) {
            return Err(INVALID);
        }
        self.read = None;
        Ok(())
    }
    pub(super) fn available(&self, r: ContentResourceId, popout: bool) -> bool {
        match self.resources.get(&r.id) {
            None => {
                r.generation == 1
                    && self
                        .resources
                        .last_key_value()
                        .is_none_or(|(last, _)| r.id > *last)
                    && self.resources.len() < self.limits.max_resource_ids.min(4096) as usize
            }
            Some(old) => {
                old.popout == popout
                    && old.accepted.is_none()
                    && old.generation.checked_add(1) == Some(r.generation)
            }
        }
    }
    pub(super) fn offered(&mut self, r: ContentResourceId, a: ContentAllocationId, popout: bool) {
        self.resources.insert(
            r.id,
            Picture {
                generation: r.generation,
                popout,
                accepted: None,
                retiring: None,
            },
        );
        self.offer = Some((r, a));
    }
    pub(super) fn status(&mut self, accepted: bool) -> Result<(), Error> {
        let (r, a) = self.offer.take().ok_or(INVALID)?;
        if accepted {
            self.resources.get_mut(&r.id).ok_or(INVALID)?.accepted = Some(a);
        }
        Ok(())
    }

    pub(super) fn allows(&self, b: Binding, topology: u64, c: &ShellFrameCommit) -> bool {
        let v = &c.candidate;
        if self.pending.is_some()
            || c.image.is_some()
            || v.grant != b.grant
            || v.output != b.output
            || v.facts_generation != topology
            || !(1..=2).contains(&v.surfaces.len())
            || v.placements.len() != v.surfaces.len()
            || v.surfaces.len() > self.limits.max_candidate_surfaces as usize
            || v.placements.len() > self.limits.max_candidate_placements as usize
            || v.targets.len() > self.limits.max_candidate_targets as usize
        {
            return false;
        }
        let mut changed = 0;
        let mut replaced = None;
        for (i, (surface, place)) in v.surfaces.iter().zip(&v.placements).enumerate() {
            let a = if i == 0 {
                &self.bar
            } else if let Some(a) = self.child.as_ref().filter(|_| self.read.is_none()) {
                a
            } else {
                return false;
            };
            let Some(pic) = self.resources.get(&place.resource.id) else {
                return false;
            };
            if surface.allocation != a.allocation
                || surface.scale_generation != a.scale_generation
                || (i == 1 && surface.anchor_parent_rect != a.acknowledged_anchor)
                || pic.generation != place.resource.generation
                || pic.accepted != Some(a.allocation)
                || self.is_retiring(place.resource)
            {
                return false;
            }
            if self.shown[i] != Some(place.resource) {
                changed += 1;
                replaced = self.shown[i];
            }
        }
        if v.surfaces.len() == 1
            && let Some(old) = self.shown[1]
        {
            return changed == 0 && c.retire.is_some_and(|r| r.resource == old);
        }
        // Only the picture that this scene replaces may be retired with it.
        changed <= 1 && c.retire.is_none_or(|r| replaced == Some(r.resource))
    }
    fn is_retiring(&self, r: ContentResourceId) -> bool {
        self.resources
            .get(&r.id)
            .is_some_and(|p| p.retiring.is_some())
            || self.staged_retires.iter().any(|(_, staged)| *staged == r)
    }
    fn retire(&mut self, transaction: TransactionId, r: ContentResourceId) {
        if let Some(picture) = self.resources.get_mut(&r.id) {
            picture.retiring = Some(transaction);
        }
    }
    /// A picture on screen or in a waiting scene is retired only by the scene
    /// that replaces it. A refusal changes nothing.
    pub(in crate::files) fn stage_retire(
        &mut self,
        transaction: TransactionId,
        v: &ContentResourceRetire,
    ) -> Result<(), Error> {
        let r = v.resource;
        let used = |s: &Scene| s.pictures.contains(&Some(r)) || s.retire.is_some_and(|x| x.1 == r);
        if v.grant != self.limits.grant
            || !transaction.is_valid()
            || !self
                .resources
                .get(&r.id)
                .is_some_and(|p| p.generation == r.generation && p.accepted.is_some())
            || self.is_retiring(r)
            || self.shown.contains(&Some(r))
            || self.pending.iter().chain(&self.staged).any(used)
        {
            return Err(INVALID);
        }
        self.staged_retires.push((transaction, r));
        Ok(())
    }
    pub(in crate::files) fn stage(&mut self, value: &ShellFrameRecord) {
        if let ShellFrameRecord::Commit(c) = value {
            let v = &c.candidate;
            self.staged = Some(Scene {
                transaction: c.transaction,
                generation: v.candidate_generation,
                stream: v.pacing_permit,
                pictures: [
                    Some(v.placements[0].resource),
                    v.placements.get(1).map(|p| p.resource),
                ],
                retire: c.retire.map(|r| (r.transaction, r.resource)),
            });
        }
    }
    pub(in crate::files) fn commit(&mut self) {
        if let Some(v) = self.staged.take() {
            self.pending = Some(v);
        }
        for (transaction, r) in std::mem::take(&mut self.staged_retires) {
            self.retire(transaction, r);
        }
    }
    pub(in crate::files) fn cancel(&mut self) {
        self.staged = None;
        self.staged_retires.clear();
    }
    pub(super) fn observe(
        &mut self,
        b: Binding,
        topology: u64,
        item: &Inbound,
    ) -> Result<(), Error> {
        match item {
            Inbound::Content(transaction, ShellContentRecord::ResourceReleased(r)) => {
                let pic = self.resources.get_mut(&r.resource.id).ok_or(INVALID)?;
                if r.grant != b.grant
                    || pic.generation != r.resource.generation
                    || r.reason != 0
                    || pic.retiring != Some(*transaction)
                    || pic.accepted.is_none()
                {
                    return Err(INVALID);
                }
                pic.accepted = None;
                pic.retiring = None;
            }
            Inbound::Frame(ShellFrameRecord::Outcome {
                transaction,
                outcome,
                stream_id,
                allocation,
                facts_generation,
                ..
            }) => {
                let scene = self.pending.ok_or(INVALID)?;
                if *transaction != scene.transaction
                    || outcome.candidate_generation != scene.generation
                    || *stream_id != scene.stream
                    || outcome.grant != b.grant
                    || outcome.output != b.output
                    || *allocation != b.allocation
                    || *facts_generation != topology
                {
                    return Err(INVALID);
                }
                if outcome.kind == 2 {
                    self.shown = scene.pictures;
                    if let Some((transaction, r)) = scene.retire {
                        self.retire(transaction, r);
                    }
                }
                if outcome.kind != 1 {
                    self.pending = None;
                }
            }
            Inbound::Frame(ShellFrameRecord::Refused {
                transaction,
                grant,
                output,
                stream_id,
                candidate_generation,
                request_kind: ShellFileKind::FrameCommit,
                ..
            }) => {
                let scene = self.pending.ok_or(INVALID)?;
                if *transaction != scene.transaction
                    || *candidate_generation != scene.generation
                    || *stream_id != scene.stream
                    || *grant != b.grant
                    || *output != b.output
                {
                    return Err(INVALID);
                }
                self.pending = None;
            }
            _ => {}
        }
        Ok(())
    }
}
impl ShellConnection {
    /// Queue a same-fid discovery read after the child grant. Drive normal
    /// poll_io until panel_popout_ready or an error. Never opens a second source.
    pub fn bind_panel_popout(&mut self, a: &ContentAllocationResult) -> Result<(), Error> {
        let wire = &mut self.wire;
        wire.io_interest()?;
        let p = wire.pull.as_mut().ok_or(INVALID)?;
        let pair = p.pair.as_mut().ok_or(INVALID)?;
        pair.validate(a)?;
        pair.read = Some(wire.pipeline.read(p.fid, 0, 136)?);
        pair.child = Some(a.clone());
        Ok(())
    }
    /// Only a checked reply for the current grant enables popout offers.
    pub fn panel_popout_ready(&self) -> bool {
        self.wire
            .pull
            .as_ref()
            .and_then(|p| p.pair.as_ref()?.ready())
            .is_some()
    }
    /// Forget released or revoked authority immediately. An outstanding
    /// copy still requires its exact status and return before source reuse.
    pub fn release_panel_popout(&mut self, id: ContentAllocationId) -> Result<(), Error> {
        let wire = &mut self.wire;
        let pair = wire.panel_mut()?.pair.as_mut().ok_or(INVALID)?;
        if let Some(tag) = pair.dismiss(id)? {
            wire.forgettable.insert(tag);
        }
        Ok(())
    }
}
impl Pair {
    // Dismissal ends allocation authority, but the last Presented picture
    // remains the predecessor of the bar-only retirement commit.
    fn dismiss(&mut self, id: ContentAllocationId) -> Result<Option<Tag>, Error> {
        if self.child.as_ref().map(|a| a.allocation) != Some(id) {
            return Err(INVALID);
        }
        self.child = None;
        self.last = Some(id);
        self.fill = None;
        Ok(self.read.take())
    }
}
#[cfg(test)]
#[path = "../../../tests/support/panel_pair.rs"]
mod tests;
