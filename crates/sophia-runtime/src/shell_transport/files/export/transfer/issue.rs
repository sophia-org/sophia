//! Reserve a destination and serialize access to the channel.
use super::*;
impl ShellFiles {
    pub(super) fn start_ready(
        &mut self,
        now: Instant,
        now_msec: u64,
        mut store: Option<&mut ContentResourceStore>,
    ) -> Result<Option<Step>, Errno> {
        let Pilot::Active(t) = &mut self.trial else {
            return Err(Errno::ESTALE);
        };
        debug_assert!(t.sent.is_none());
        if t.paired() {
            for (index, lane) in t.lanes.iter().enumerate() {
                if let Some(w) = &lane.waiting
                    && (now >= w.expires || (index == 1 && t.popout.is_none()))
                {
                    let number = w.pending.number;
                    self.cancel_waiting(index, number, store)?;
                    return Ok(None);
                }
            }
        }
        let order_len = t.lanes.len();
        let order = &mut [0, 1][..order_len];
        order.sort_unstable_by_key(|&i| {
            t.lanes[i]
                .waiting
                .as_ref()
                .map_or(u64::MAX, |w| w.pending.number)
        });
        let mut state = None;
        for &index in order.iter() {
            let lane = &mut t.lanes[index];
            let Some(w) = lane.waiting.as_ref() else {
                continue;
            };
            let offer = Offer {
                layout: w.layout,
                damage: w.damage,
                deadline: now + LIMIT,
            };
            let start = if let Some(store) = store.as_deref_mut() {
                // Scale and geometry are fixed by the live allocation.
                let rows = t
                    .chunk_limit
                    .checked_div(w.layout.stride)
                    .filter(|r| *r != 0)
                    .ok_or(Errno::EINVAL)?;
                let height = w.layout.size.height as u32;
                let description = ContentResourceBegin {
                    grant: t.grant,
                    resource: w.pending.resource,
                    width_px: w.layout.size.width as u32,
                    height_px: height,
                    rendered_scale_numerator: lane.site.scale[0],
                    rendered_scale_denominator: lane.site.scale[1],
                    pixel_format: 1,
                    chunk_count: height.div_ceil(rows),
                    total_bytes: w.pending.extent,
                };
                lane.rx.start(
                    store,
                    PanelUpload {
                        description,
                        transaction: TransactionId::from_raw(w.pending.number),
                        transfer: w.pending.number,
                        offer,
                    },
                    now,
                    now_msec,
                )
            } else {
                display::without_store(&mut lane.rx)?.begin_numbered(
                    lane.scope,
                    offer,
                    w.pending.number,
                    now,
                )
            };
            let request = match start {
                Ok(r) => r,
                Err(Failure::Budget) if t.pull && order_len == 2 => {
                    let number = w.pending.number;
                    self.cancel_waiting(index, number, store)?;
                    return Ok(None);
                }
                Err(Failure::Busy) => {
                    state = Some(Step::Waiting);
                    continue;
                }
                Err(_) => {
                    self.end_transfer();
                    return Err(Errno::ESTALE);
                }
            };
            if let Err(e) = self.journal.append_transfer_event(w.place, |seq| {
                result(t.pull, &w.pending, lane.scope, seq, Ok(request))
            }) {
                self.end_transfer();
                return Err(e);
            }
            #[cfg(all(
                target_os = "linux",
                target_arch = "x86_64",
                feature = "experimental-resident-transfer"
            ))]
            if t.pull && lane.rx.input.dispatch_pull(lane.scope).is_err() {
                self.end_transfer();
                return Err(Errno::EIO);
            }
            t.deadline = Some(offer.deadline);
            t.sent = Some(lane.waiting.take().unwrap().pending);
            return Ok(Some(Step::Progress));
        }
        Ok(state)
    }
}
