//! A menu launch owns the receiver. An opening owns only the right to
//! offer against one allocation. Closing an opening never reopens a fid,
//! resets the offer sequence, or permits a destination with a reader.
use super::*;

impl ShellFiles {
    pub(in crate::shell_transport::files) fn parked(&self) -> bool {
        matches!(&self.trial, Pilot::Active(t) if t.parked)
    }

    pub(in crate::shell_transport::files) fn park_launcher(&mut self) {
        if let Pilot::Active(t) = &mut self.trial {
            t.parked = true;
            if let Some(work) = &t.work {
                work.notify();
            }
        }
    }

    /// Never publish from an opening which closed after SP1Q. Keep polling
    /// the same helper and its original deadline. Only a complete read means
    /// we can both discard the private target and release the source.
    pub(in crate::shell_transport::files) fn drain_launcher(
        &mut self,
        store: &mut ContentResourceStore,
        topology: u64,
        now: Instant,
        ms: u64,
    ) -> Result<Option<Step>, Errno> {
        let Pilot::Active(t) = &self.trial else {
            return Err(Errno::ESTALE);
        };
        if !t.parked || !t.pull || t.topology != topology || t.lanes.len() != 1 {
            return Err(Errno::ESTALE);
        }
        if let Some(w) = &t.lanes[0].waiting {
            self.cancel_waiting(0, w.pending.number, Some(store))?;
            return Ok(None);
        }
        if t.sent.is_none() {
            return Ok(None);
        }
        let step = self.visit_transfer(topology, now, ms, Some(store))?;
        if step != Some(Step::Complete) {
            return Ok(step);
        }
        let Pilot::Active(t) = &mut self.trial else {
            return Err(Errno::ESTALE);
        };
        t.lanes[0]
            .rx
            .discard_panel_copy(store)
            .map_err(|_| Errno::EIO)?;
        t.deadline = None;
        let pending = t.sent.take().ok_or(Errno::ESTALE)?;
        self.terminal(pending, ContentReason::Cancelled, Some(store))?;
        Ok(None)
    }

    pub(in crate::shell_transport::files) fn reopen_launcher(
        &mut self,
        grant: ContentGrant,
        topology: u64,
        site: Site,
    ) -> Result<(), Errno> {
        let limits = self.content_limits.as_ref().ok_or(Errno::ESTALE)?;
        let Pilot::Active(t) = &mut self.trial else {
            return Err(Errno::ESTALE);
        };
        let [lane] = t.lanes.as_mut_slice() else {
            return Err(Errno::ESTALE);
        };
        if self.revoked
            || !self.attached
            || !t.pull
            || !t.parked
            || t.grant != grant
            || limits.grant != grant
            || topology != t.topology
            || lane.site.target != site.target
            || lane.site.output != site.output
            || lane.site.scale != site.scale
            || lane.site.allocation == site.allocation
            || site.allocation.contains(&0)
            || lane.waiting.is_some()
            || t.sent.is_some()
            || t.deadline.is_some()
        {
            return Err(Errno::ESTALE);
        }
        let Size { width, height } = site.size;
        if width <= 0
            || height <= 0
            || width as u32 > limits.max_width_px
            || height as u32 > limits.max_height_px
            || (width as u64) * (height as u64) * 4 > limits.max_resource_bytes
        {
            return Err(Errno::EINVAL);
        }
        let layout = WindowImageLayout {
            frame: lane.frame.checked_add(1).ok_or(Errno::ENOSPC)?,
            size: site.size,
            stride: (width as u32).checked_mul(4).ok_or(Errno::EINVAL)?,
            format: 1,
        };
        lane.rx
            .validate_panel_offer(
                layout,
                Rect {
                    x: 0,
                    y: 0,
                    width,
                    height,
                },
                t.last.checked_add(1).ok_or(Errno::ENOSPC)?,
            )
            .map_err(|_| Errno::EINVAL)?;
        // A read already sent at dismissal could still need the old SP1D.
        // Switch it only here, before the next allocation result is visible.
        t.discovery = wire::discovery(
            true,
            [self.epoch, grant.content_grant_epoch, t.channel],
            topology,
            [(site.allocation, site.output, site.size)].into_iter(),
        );
        lane.rx.skip_panel_offer();
        lane.site = site;
        t.parked = false;
        Ok(())
    }
}
