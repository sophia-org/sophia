//! Stable resource namespaces and the allocation of each offered generation.
use super::*;

pub(super) struct Binding {
    pub(super) index: usize,
    pub(super) generation: u64,
    #[cfg(all(
        feature = "experimental-native-frame-transaction",
        feature = "experimental-panel-transfer"
    ))]
    pub(super) allocation: [u64; 2],
}

impl Transfer {
    pub(super) fn paired(&self) -> bool {
        self.pull && self.lanes.len() == 2
    }

    pub(super) fn check_loan(
        &self,
        index: usize,
        resource: ContentResourceId,
    ) -> Result<(), Errno> {
        let site = self.lanes[index].site;
        if site.allocation.contains(&0) {
            return Err(Errno::ESTALE);
        }
        if self
            .sent
            .as_ref()
            .is_some_and(|p| self.pull || p.index == index)
            || self
                .lanes
                .iter()
                .enumerate()
                .any(|(i, lane)| (self.pull || i == index) && lane.waiting.is_some())
        {
            return Err(Errno::EAGAIN);
        }
        match self.generations.get(&resource.id) {
            Some(previous)
                if previous.index != index
                    || resource.generation <= previous.generation
                    || (self.paired()
                        && previous.generation.checked_add(1) != Some(resource.generation)) =>
            {
                Err(Errno::ESTALE)
            }
            None if self.generations.len() >= self.id_limit => Err(Errno::ENOSPC),
            None if self.paired()
                && (resource.generation != 1
                    || self
                        .generations
                        .last_key_value()
                        .is_some_and(|(&k, _)| k >= resource.id)) =>
            {
                Err(Errno::ESTALE)
            }
            _ => Ok(()),
        }
    }
}

#[cfg(all(
    feature = "experimental-native-frame-transaction",
    feature = "experimental-panel-transfer"
))]
impl ShellFiles {
    pub(in crate::shell_transport) fn retained_target_matches(&self, grant: ContentGrant) -> bool {
        let Pilot::Active(t) = &self.trial else {
            return false;
        };
        let Some(ShellFrameRecord::Commit(c)) = self.peek_frame_request() else {
            return false;
        };
        let scene = &c.candidate;
        if !self.disclose_transfer()
            || !self.retained_frames()
            || c.image.is_some()
            || grant != t.grant
            || scene.grant != grant
            || t.topology != scene.facts_generation
        {
            return false;
        }
        if t.paired() {
            // Keep the last child site for a racing commit. The live
            // allocation check gives it an ordinary terminal refusal.
            return matches!(scene.surfaces.len(), 1 | 2)
                && scene.placements.len() == scene.surfaces.len()
                && scene
                    .surfaces
                    .iter()
                    .zip(&scene.placements)
                    .enumerate()
                    .all(|(i, (surface, placement))| {
                        let site = t.lanes[i].site;
                        surface.role == (i + 1) as u16
                            && surface.edge == 1
                            && site.output == [scene.output.id, scene.output.generation]
                            && site.allocation
                                == [surface.allocation.id, surface.allocation.generation]
                            && usize::from(placement.surface_index) == i
                            && t.generations
                                .get(&placement.resource.id)
                                .is_some_and(|binding| {
                                    binding.index == i
                                        && binding.generation == placement.resource.generation
                                        && binding.allocation == site.allocation
                                })
                    });
        }
        let [surface] = scene.surfaces.as_slice() else {
            return false;
        };
        let Some(index) = t.lanes.iter().position(|lane| {
            lane.site.output == [scene.output.id, scene.output.generation]
                && lane.site.allocation == [surface.allocation.id, surface.allocation.generation]
        }) else {
            return false;
        };
        scene
            .placements
            .iter()
            .map(|p| p.resource)
            .chain(c.retire.as_ref().map(|r| r.resource))
            .all(|id| t.generations.get(&id.id).is_some_and(|b| b.index == index))
    }
}
