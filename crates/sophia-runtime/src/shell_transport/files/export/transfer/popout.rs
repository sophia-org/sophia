//! The second allocation can disappear independently of the protected
//! launch. Never mistake a discovery read or a stale commit for a grant.
use super::*;

impl Transfer {
    pub(super) fn discover(&mut self, count: usize) {
        self.discovery = wire::discovery(
            true,
            [
                self.grant.connection_epoch,
                self.grant.content_grant_epoch,
                self.channel,
            ],
            self.topology,
            self.lanes[..count]
                .iter()
                .map(|l| (l.site.allocation, l.site.output, l.site.size)),
        );
    }
}

#[cfg(all(
    feature = "native-pixel-pull",
    target_os = "linux",
    target_arch = "x86_64"
))]
use crate::{ContentAllocationSnapshot, ContentAllocationStore, ContentEpochRegistry};
#[cfg(all(
    feature = "native-pixel-pull",
    target_os = "linux",
    target_arch = "x86_64"
))]
impl ShellFiles {
    pub(in crate::shell_transport) fn panel_popout(&self) -> Option<&ContentAllocationSnapshot> {
        let Pilot::Active(t) = &self.trial else {
            return None;
        };
        t.popout.as_ref()
    }

    pub(in crate::shell_transport) fn paired_request(&self) -> Option<[u64; 2]> {
        let Pilot::Active(t) = &self.trial else {
            return None;
        };
        let p = t.sent.as_ref()?;
        t.paired().then(|| t.lanes[p.index].site.allocation)
    }

    /// Return false before spending an allocation. A replacement must
    /// also fit beside the two pictures that the current scene can hold.
    pub(in crate::shell_transport) fn can_bind_popout(
        &self,
        snapshot: &ContentAllocationSnapshot,
        epochs: &ContentEpochRegistry,
    ) -> bool {
        let Pilot::Active(t) = &self.trial else {
            return false;
        };
        let Some(limits) = &self.content_limits else {
            return false;
        };
        let Some(resources) = epochs.resources(t.grant) else {
            return false;
        };
        if !t.paired()
            || t.popout.is_some()
            || t.sent.is_some()
            || t.lanes.iter().any(|l| l.waiting.is_some())
            || t.grant != limits.grant
        {
            return false;
        }
        let parent = t.lanes[0].site;
        let output = snapshot.output;
        let pixel = snapshot.pixel;
        let usage = resources.usage();
        let bar = parent.size.width as u64 * parent.size.height as u64 * 4;
        if snapshot.role != 2
            || snapshot.edge != 1
            || snapshot.native_opening.is_some()
            || parent.output != [output.id, output.generation]
            || parent.allocation != [snapshot.parent.id, snapshot.parent.generation]
            || parent.scale != [snapshot.scale_numerator, snapshot.scale_denominator]
            || pixel.width == 0
            || pixel.height == 0
            || pixel.width > limits.max_width_px
            || pixel.height > limits.max_height_px
            || pixel.width.max(pixel.height) > limits.max_popout_extent_px.min(1024)
        {
            return false;
        }
        let child = u64::from(pixel.width) * u64::from(pixel.height) * 4;
        child <= limits.max_resource_bytes.min(4 << 20)
            && child <= limits.max_staging_bytes
            && bar.max(child) <= limits.max_retiring_bytes
            && bar + child + bar.max(child) <= limits.max_resident_bytes
            && usage.resident + usage.reserved_resident + child <= limits.max_resident_bytes
            && usage.backing + child <= limits.max_resident_bytes + limits.max_retiring_bytes
            && limits.max_candidate_surfaces >= 2
            && limits.max_candidate_placements >= 2
    }

    /// The allocation store already checked the request against the
    /// presented parent and output. Switch discovery before its reply.
    pub(in crate::shell_transport) fn bind_popout(&mut self, child: ContentAllocationSnapshot) {
        let Pilot::Active(t) = &mut self.trial else {
            unreachable!("checked before grant")
        };
        let lane = &mut t.lanes[1];
        lane.site.allocation = [child.allocation.id, child.allocation.generation];
        lane.site.size = Size {
            width: child.pixel.width as i32,
            height: child.pixel.height as i32,
        };
        lane.rx.skip_panel_offer();
        lane.needs_full = true;
        t.popout = Some(child);
        t.discover(2);
        t.discovery_due = true;
    }

    pub(in crate::shell_transport) fn withdraw_popout(&mut self, store: &ContentAllocationStore) {
        let Pilot::Active(t) = &mut self.trial else {
            return;
        };
        if let Some(child) = &t.popout
            && store.panel_allocation(child.allocation).is_none()
        {
            t.popout = None;
            // Retain the site only to settle an offer racing invalidation.
            // Its numbers, generations and reader obligations never reset.
            if !t.discovery_due {
                t.discover(1);
            }
            if let Some(work) = &t.work {
                work.notify();
            }
        }
    }

    pub(super) fn discard_popout(
        &mut self,
        store: &mut ContentResourceStore,
    ) -> Result<Option<Step>, Errno> {
        let Pilot::Active(t) = &mut self.trial else {
            return Err(Errno::ESTALE);
        };
        t.lanes[1]
            .rx
            .discard_panel_copy(store)
            .map_err(|_| Errno::EIO)?;
        t.deadline = None;
        let p = t.sent.take().ok_or(Errno::ESTALE)?;
        self.terminal(p, ContentReason::Cancelled, Some(store))?;
        Ok(None)
    }
}
