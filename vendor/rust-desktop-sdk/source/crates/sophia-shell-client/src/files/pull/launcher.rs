//! State specific to the launcher: one source that follows its allocations.
use super::*;
use crate::wire::Inbound;
use sophia_shell_protocol::{ContentLimits, ShellContentRecord};
use std::collections::BTreeMap;

struct Name {
    generation: u64,
    /// Accepted, and not yet given back by ResourceReleased.
    held: bool,
    allocation: ContentAllocationId,
}

pub(in crate::files) struct Launcher {
    limits: Box<ContentLimits>,
    scale: [u64; 3],
    pub(super) read: Option<Tag>,
    names: BTreeMap<u64, Name>,
    offered: Option<ContentResourceId>,
}

fn scale(a: &ContentAllocationResult) -> [u64; 3] {
    [
        a.scale_generation,
        a.scale_numerator.into(),
        a.scale_denominator.into(),
    ]
}

impl Launcher {
    fn available(&self, r: ContentResourceId) -> bool {
        // One connection never has more names than the launcher registry holds.
        let names = self.limits.max_resource_ids.min(16) as usize;
        self.names.values().filter(|name| name.held).count()
            < self.limits.max_live_resources as usize
            && match self.names.get(&r.id) {
                Some(old) => !old.held && old.generation.checked_add(1) == Some(r.generation),
                None => {
                    r.generation == 1
                        && self.names.len() < names
                        && r.id > self.names.last_key_value().map_or(0, |(last, _)| *last)
                }
            }
    }
    pub(super) fn accepted(&mut self) -> Result<(), Error> {
        let r = self.offered.ok_or(INVALID)?;
        self.names.get_mut(&r.id).ok_or(INVALID)?.held = true;
        Ok(())
    }
    pub(super) fn observe(&mut self, item: &Inbound) {
        // The launcher lifecycle decides about it, as at every revision.
        if let Inbound::Content(_, ShellContentRecord::ResourceReleased(v)) = item
            && let Some(name) = self.names.get_mut(&v.resource.id)
            && name.generation == v.resource.generation
        {
            name.held = false;
        }
    }
}

impl FileWire {
    pub(crate) fn launcher_selected(&self) -> bool {
        self.native_launcher && self.capabilities == LAUNCHER
    }
    fn launcher(&self) -> Option<(&Panel, &Launcher)> {
        let panel = self.pull.as_ref()?;
        Some((panel, panel.launcher.as_ref()?))
    }
    pub(crate) fn launcher_bound(&self) -> bool {
        self.pull.is_some()
    }

    /// Any error ends the session: the source may already be in use.
    pub(crate) fn launcher_bind(
        &mut self,
        source: ExclusivePanel,
        a: &ContentAllocationResult,
        topology: u64,
        limits: &ContentLimits,
        deadline: Instant,
    ) -> Result<(), Error> {
        if !pair::fits(limits, a) || scale(a).contains(&0) {
            return Err(INVALID);
        }
        self.open_source(source, a, topology, deadline)?;
        self.pull.as_mut().ok_or(INVALID)?.launcher = Some(Launcher {
            limits: Box::new(limits.clone()),
            scale: scale(a),
            read: None,
            names: BTreeMap::new(),
            offered: None,
        });
        Ok(())
    }

    pub(crate) fn launcher_same_place(&self, a: &ContentAllocationResult, topology: u64) -> bool {
        self.launcher().is_some_and(|(panel, launcher)| {
            panel.topology == topology
                && panel.binding.output == a.output
                && launcher.scale == scale(a)
        })
    }
    pub(crate) fn launcher_allocation(&self) -> Option<ContentAllocationId> {
        self.launcher().map(|(panel, _)| panel.binding.allocation)
    }
    pub(crate) fn launcher_filling(&self) -> bool {
        self.launcher()
            .is_some_and(|(panel, _)| matches!(panel.phase, Phase::Filling))
    }
    /// The source is free and its discovery has been checked.
    pub(crate) fn launcher_free(&self) -> bool {
        self.launcher().is_some_and(|(panel, launcher)| {
            matches!(panel.phase, Phase::Free) && launcher.read.is_none()
        })
    }

    /// Replace the allocation and ask for its discovery on the same open file.
    pub(crate) fn launcher_rebind(&mut self, a: &ContentAllocationResult) -> Result<(), Error> {
        if !self.launcher_free() {
            return Err(INVALID);
        }
        let panel = self.pull.as_mut().ok_or(INVALID)?;
        let launcher = panel.launcher.as_mut().ok_or(INVALID)?;
        if !valid(a) || !pair::fits(&launcher.limits, a) {
            return Err(INVALID);
        }
        launcher.read = Some(self.pipeline.read(panel.fid, 0, 88)?);
        panel.binding = binding(a);
        Ok(())
    }

    pub(crate) fn launcher_fill(&mut self, bytes: usize) -> Result<OwnedRingSlotFill, Error> {
        if !self.launcher_free() {
            return Err(INVALID);
        }
        let panel = self.pull.as_mut().ok_or(INVALID)?;
        if bytes != extent(panel.binding) {
            return Err(INVALID);
        }
        let fill = panel.loans.lend(bytes).ok_or(INVALID)?;
        panel.phase = Phase::Filling;
        Ok(fill)
    }
    pub(crate) fn launcher_abort(&mut self, fill: &mut OwnedRingSlotFill) -> Result<(), Error> {
        let panel = self.pull.as_mut().ok_or(INVALID)?;
        if !matches!(panel.phase, Phase::Filling) || !panel.loans.reclaim(fill) {
            return Err(INVALID);
        }
        panel.phase = Phase::Free;
        Ok(())
    }
    pub(crate) fn launcher_offer(
        &mut self,
        fill: &mut OwnedRingSlotFill,
        resource: ContentResourceId,
    ) -> Result<(), Error> {
        let panel = self.pull.as_mut().ok_or(INVALID)?;
        if !matches!(panel.phase, Phase::Filling)
            || !panel
                .launcher
                .as_ref()
                .is_some_and(|l| l.available(resource))
            || !panel.loans.reclaim(fill)
        {
            return Err(INVALID);
        }
        self.launcher_send(resource).inspect_err(|_| {
            // Nothing was queued: the drawing goes back to the caller.
            if let Some(panel) = &mut self.pull
                && let Some(back) = panel.loans.lend(extent(panel.binding))
            {
                *fill = back;
            }
        })
    }
    /// The source is back and the name was checked. An error changes nothing.
    fn launcher_send(&mut self, resource: ContentResourceId) -> Result<(), Error> {
        let panel = self.pull.as_mut().ok_or(INVALID)?;
        let launcher = panel.launcher.as_mut().ok_or(INVALID)?;
        let number = panel.number.checked_add(1).ok_or(INVALID)?;
        let frame = panel.binding.frame(number, resource);
        panel.write = Some(
            self.pipeline
                .write(panel.fid, 0, &frame.offer(panel.topology))?,
        );
        panel.number = number;
        launcher.names.insert(
            resource.id,
            Name {
                generation: resource.generation,
                held: false,
                allocation: panel.binding.allocation,
            },
        );
        launcher.offered = Some(resource);
        panel.phase = Phase::Request(frame);
        Ok(())
    }

    /// Free a finished loan. Its picture and offer number, if accepted.
    pub(crate) fn launcher_settle(&mut self) -> Option<(ContentResourceId, u64)> {
        let panel = self.pull.as_mut()?;
        let launcher = panel.launcher.as_mut()?;
        if !matches!(panel.phase, Phase::Released) || panel.write.is_some() {
            return None;
        }
        panel.phase = Phase::Free;
        let resource = launcher.offered.take()?;
        launcher
            .names
            .get(&resource.id)?
            .held
            .then_some((resource, panel.number))
    }
    /// A shared picture may be shown only on the allocation it was drawn for.
    pub(crate) fn launcher_shows(&self, r: ContentResourceId, a: ContentAllocationId) -> bool {
        self.launcher().is_some_and(|(_, launcher)| {
            launcher
                .names
                .get(&r.id)
                .is_some_and(|name| name.generation == r.generation && name.allocation == a)
        })
    }
}
#[cfg(test)]
#[path = "../../../tests/support/panel_launcher.rs"]
mod tests;
